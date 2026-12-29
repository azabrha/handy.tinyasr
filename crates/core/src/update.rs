//! Update logic without the network: versions, the GitHub "latest release" redirect, the
//! asset URLs and the update state the panel shows.

use crate::ui::json_string;

/// The GitHub repository that publishes the releases.
pub const REPO: &str = "azabrha/handy.tinyasr";
/// The page that redirects to the newest release (`.../releases/tag/vX.Y.Z`). It is not the
/// REST API, so the API rate limit (60 requests per hour) does not apply.
pub const LATEST_URL: &str = "https://github.com/azabrha/handy.tinyasr/releases/latest";

/// `X.Y.Z` from `vX.Y.Z` or `X.Y.Z`.
pub fn parse_version(text: &str) -> Option<[u32; 3]> {
    let text = text.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let mut parts = text.split('.').map(|p| p.parse::<u32>().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

/// True when the release `tag` is newer than `current`. A build without a version
/// (a local build) never updates itself.
pub fn is_newer(current: &str, tag: &str) -> bool {
    match (parse_version(current), parse_version(tag)) {
        (Some(current), Some(tag)) => tag > current,
        _ => false,
    }
}

/// The release tag from the HTTP headers of `LATEST_URL` (the `location` header).
pub fn tag_from_headers(headers: &str) -> Option<String> {
    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.trim().eq_ignore_ascii_case("location") {
            return None;
        }
        let tag = value.trim().rsplit_once("/releases/tag/")?.1;
        parse_version(tag).map(|_| tag.to_string())
    })
}

/// The download URL of the file `name` in the release `tag`.
pub fn asset_url(tag: &str, name: &str) -> String {
    format!("https://github.com/{REPO}/releases/download/{tag}/{name}")
}

/// The web page of the release `tag`.
pub fn release_page(tag: &str) -> String {
    format!("https://github.com/{REPO}/releases/tag/{tag}")
}

/// True when two `models.sha256` files list the same models (line ends and spaces may differ).
pub fn same_models(a: &str, b: &str) -> bool {
    let lines = |s: &str| -> Vec<String> {
        s.lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|l| !l.is_empty())
            .collect()
    };
    lines(a) == lines(b)
}

/// Where the update is, for the panel.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Update {
    /// Not checked since the start.
    #[default]
    Idle,
    Checking,
    /// The newest release is the running one.
    Latest,
    /// The release `tag` is newer.
    Available(String),
    /// The new program file comes in; `bytes` so far.
    Downloading {
        tag: String,
        bytes: u64,
    },
    /// The new file is in place; the app starts it and quits.
    Installing(String),
    /// The release `tag` has new models: the full zip is needed.
    NeedsZip(String),
    Failed(String),
}

impl Update {
    /// The release this state is about, if any.
    pub fn tag(&self) -> &str {
        match self {
            Update::Available(t)
            | Update::Downloading { tag: t, .. }
            | Update::Installing(t)
            | Update::NeedsZip(t) => t,
            _ => "",
        }
    }

    /// `checked_at` is the time of the last check in Unix milliseconds (0: never); the page
    /// shows it in local time.
    pub fn to_json(&self, version: &str, checked_at: u64) -> String {
        let (state, detail) = match self {
            Update::Idle => ("idle", String::new()),
            Update::Checking => ("checking", String::new()),
            Update::Latest => ("latest", String::new()),
            Update::Available(_) => ("available", String::new()),
            Update::Downloading { bytes, .. } => {
                ("downloading", format!("{:.1}", *bytes as f64 / 1e6))
            }
            Update::Installing(_) => ("installing", String::new()),
            Update::NeedsZip(_) => ("needs-zip", String::new()),
            Update::Failed(e) => ("failed", e.clone()),
        };
        format!(
            "{{\"version\":{},\"state\":{},\"tag\":{},\"detail\":{},\"checkedAt\":{checked_at}}}",
            json_string(version),
            json_string(state),
            json_string(self.tag()),
            json_string(&detail),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_versions() {
        assert_eq!(parse_version("v1.0.12"), Some([1, 0, 12]));
        assert_eq!(parse_version("2.3.4\n"), Some([2, 3, 4]));
        for bad in ["", "v", "1.0", "1.0.1.2", "v1.x.3", "1..2", "dev", "-1.0.0"] {
            assert_eq!(parse_version(bad), None, "{bad:?}");
        }
        assert!(is_newer("1.0.12", "v1.0.13"));
        assert!(is_newer("1.0.9", "v1.0.10"), "numbers, not text");
        assert!(is_newer("1.9.9", "v2.0.0"));
        assert!(!is_newer("1.0.12", "v1.0.12"));
        assert!(!is_newer("1.0.13", "v1.0.12"));
        assert!(!is_newer("dev", "v9.9.9"), "a local build never updates");
        assert!(!is_newer("1.0.12", "nightly"));
    }

    #[test]
    fn update_tag_from_headers() {
        let headers = "HTTP/1.1 302 Found\r\nServer: GitHub.com\r\n\
            Location: https://github.com/azabrha/handy.tinyasr/releases/tag/v1.0.13\r\n\r\n";
        assert_eq!(tag_from_headers(headers), Some("v1.0.13".into()));
        let lower = "HTTP/2 302\nlocation: https://github.com/a/b/releases/tag/v2.0.1\n";
        assert_eq!(tag_from_headers(lower), Some("v2.0.1".into()));
        // A renamed repository: curl --location prints every redirect, the tag comes second.
        let renamed = "HTTP/2 301\nlocation: https://github.com/a/new/releases/latest\n\n\
            HTTP/2 302\nlocation: https://github.com/a/new/releases/tag/v1.0.18\n\n\
            HTTP/2 200\ncontent-type: text/html\n";
        assert_eq!(tag_from_headers(renamed), Some("v1.0.18".into()));
        // No release yet: GitHub sends the releases list instead.
        assert_eq!(
            tag_from_headers("HTTP/2 302\nlocation: https://github.com/a/b/releases\n"),
            None
        );
        assert_eq!(
            tag_from_headers("HTTP/2 302\nlocation: https://github.com/a/b/releases/tag/beta\n"),
            None
        );
        assert_eq!(
            tag_from_headers("HTTP/2 200\ncontent-type: text/html\n"),
            None
        );
        assert_eq!(tag_from_headers(""), None);
    }

    #[test]
    fn update_urls_and_models() {
        assert_eq!(
            asset_url("v1.0.13", "models.sha256"),
            "https://github.com/azabrha/handy.tinyasr/releases/download/v1.0.13/models.sha256"
        );
        assert!(release_page("v1.0.13").ends_with("/releases/tag/v1.0.13"));
        assert!(LATEST_URL.contains(REPO));
        let a = "aa  fa.tzf.gz\nbb  vad.gz\n";
        assert!(same_models(a, "aa  fa.tzf.gz\r\nbb  vad.gz\r\n\r\n"));
        assert!(same_models(a, "aa fa.tzf.gz\nbb   vad.gz"));
        assert!(!same_models(a, "aa  fa.tzf.gz\ncc  vad.gz\n"));
        assert!(!same_models(a, "aa  fa.tzf.gz\n"));
        assert!(!same_models(a, "<html>Not Found</html>"));
    }

    #[test]
    fn update_state_json() {
        let json = Update::Downloading {
            tag: "v1.0.13".into(),
            bytes: 3_450_000,
        }
        .to_json("1.0.12", 5);
        assert_eq!(
            json,
            "{\"version\":\"1.0.12\",\"state\":\"downloading\",\"tag\":\"v1.0.13\",\
             \"detail\":\"3.5\",\"checkedAt\":5}"
        );
        assert!(
            Update::Idle
                .to_json("dev", 0)
                .contains("\"state\":\"idle\"")
        );
        assert!(
            Update::Failed("no \"net\"".into())
                .to_json("1.0.0", 0)
                .contains("\"detail\":\"no \\\"net\\\"\"")
        );
        assert_eq!(Update::NeedsZip("v2.0.0".into()).tag(), "v2.0.0");
        assert_eq!(Update::Latest.tag(), "");
    }
}
