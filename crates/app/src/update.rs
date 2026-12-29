//! Self-update from the GitHub releases, with the curl that ships with Windows 10 and macOS.
//! The settings live apart from the program (`platform::config_file`), so an update keeps them.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use tinydict_core::update::{LATEST_URL, asset_url, is_newer, same_models, tag_from_headers};

/// The version CI builds in (`TINYDICT_VERSION`). A local build is "dev" and never updates.
pub const VERSION: &str = match option_env!("TINYDICT_VERSION") {
    Some(v) => v,
    None => "dev",
};

/// The models this build ships with. A release with other models needs the full zip.
const MODELS: &str = include_str!("../../../models.sha256");

/// The program file in each release, next to the zip.
#[cfg(windows)]
const ASSET: &str = "tinydict-windows-x64.exe";

/// What a check found.
pub enum Check {
    Latest,
    Available(String),
    /// A newer release that this app cannot install by itself.
    NeedsZip(String),
}

/// The system curl, by full path: a curl.exe next to tinydict must not run instead.
fn curl() -> Command {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut c = Command::new(Path::new(&root).join("System32").join("curl.exe"));
        // No console window; revocation servers are often blocked, so do not fail on them.
        c.creation_flags(0x0800_0000)
            .arg("--ssl-revoke-best-effort");
        c
    };
    #[cfg(not(windows))]
    let mut command = Command::new("/usr/bin/curl");
    // shortcut: curl reads the proxy from HTTPS_PROXY, not from the system proxy settings;
    // read those too if users behind a proxy cannot update.
    command
        .args(["--silent", "--show-error", "--fail"])
        .stdin(Stdio::null());
    command
}

/// Runs curl and returns its output.
fn fetch(args: &[&str]) -> Result<String, String> {
    let out = curl()
        .args(args)
        .output()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("no connection to GitHub ({})", err.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Asks GitHub for the newest release. It blocks for up to about 40 seconds: run it on a thread.
pub fn check() -> Result<Check, String> {
    // --location: after a rename of the repository GitHub first redirects to the new name.
    let headers = fetch(&[
        "--head",
        "--location",
        "--max-redirs",
        "5",
        "--max-time",
        "20",
        LATEST_URL,
    ])?;
    let tag = tag_from_headers(&headers).ok_or("GitHub sent no release version")?;
    if !is_newer(VERSION, &tag) {
        return Ok(Check::Latest);
    }
    if !cfg!(windows) {
        // shortcut: macOS has no self-update yet (the .app bundle must be replaced);
        // it opens the release page instead.
        return Ok(Check::NeedsZip(tag));
    }
    let url = asset_url(&tag, "models.sha256");
    let models = fetch(&["--location", "--max-time", "20", &url]).unwrap_or_default();
    Ok(match same_models(&models, MODELS) {
        true => Check::Available(tag),
        false => Check::NeedsZip(tag),
    })
}

/// A download that runs in the background.
// macOS has no download yet (see `check`), so nothing makes one there.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Download {
    pub child: Child,
    pub path: PathBuf,
    pub tag: String,
}

impl Download {
    /// Bytes on disk so far.
    pub fn bytes(&self) -> u64 {
        std::fs::metadata(&self.path).map_or(0, |m| m.len())
    }

    /// Stops the download and removes the part file.
    pub fn cancel(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `tinydict.exe` gives `tinydict.exe.<ext>` in the same folder.
fn beside_exe(ext: &str) -> Result<(PathBuf, PathBuf), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find the program file: {e}"))?;
    let mut other = exe.clone().into_os_string();
    other.push(ext);
    Ok((exe, other.into()))
}

/// Starts the download of the program file of the release `tag`, next to the running one.
#[cfg(windows)]
pub fn download(tag: &str) -> Result<Download, String> {
    let (_, path) = beside_exe(".new")?;
    let _ = std::fs::remove_file(&path);
    let child = curl()
        .args(["--location", "--max-time", "900", "--output"])
        .arg(&path)
        .arg(asset_url(tag, ASSET))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    Ok(Download {
        child,
        path,
        tag: tag.to_string(),
    })
}

#[cfg(not(windows))]
pub fn download(_tag: &str) -> Result<Download, String> {
    Err("updates on macOS: download the new version from the release page".into())
}

/// Puts the downloaded file in place of the running program and starts it. The caller
/// quits at once after `Ok`. On an error the old program stays as it was.
pub fn install(new: &Path) -> Result<(), String> {
    let data = std::fs::read(new).map_err(|e| format!("cannot read the download: {e}"))?;
    // A program file starts with "MZ"; an error page or a cut download does not, or is tiny.
    if !data.starts_with(b"MZ") || data.len() < 100_000 {
        let _ = std::fs::remove_file(new);
        return Err("the download is not a program file; try again later".into());
    }
    let (exe, old) = beside_exe(".old")?;
    let _ = std::fs::remove_file(&old);
    // Windows cannot delete or overwrite a running program, but it can rename it.
    let folder = || {
        exe.parent()
            .map_or(String::new(), |d| d.display().to_string())
    };
    std::fs::rename(&exe, &old).map_err(|e| {
        format!(
            "cannot change files in {}: {e}. Move tinydict to a folder you own.",
            folder()
        )
    })?;
    if let Err(e) = std::fs::rename(new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("cannot put the new version in place: {e}"));
    }
    if let Err(e) = Command::new(&exe).spawn() {
        let _ = std::fs::rename(&exe, new);
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("cannot start the new version: {e}"));
    }
    Ok(())
}

/// Called first at start: after an update, waits until the old program has quit (its file
/// stays locked until then), so its hotkeys are free, and removes it. At most 10 seconds.
pub fn finish() {
    let Ok((_, old)) = beside_exe(".old") else {
        return;
    };
    for _ in 0..50 {
        if !old.exists() || std::fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Opens `url` in the default browser.
pub fn open_page(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    let mut command = {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        Command::new(Path::new(&root).join("explorer.exe"))
    };
    #[cfg(not(windows))]
    let mut command = Command::new("/usr/bin/open");
    command
        .arg(url)
        .spawn()
        .map(drop)
        .map_err(|e| format!("cannot open {url}: {e}"))
}
