//! User settings, saved as "key=value" lines.

use crate::engine::{Lang, LangChoice};
use std::path::Path;

/// The hotkeys the tray menu offers. On macOS, Ctrl means Cmd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hotkey {
    CtrlShiftSpace,
    CtrlAltSpace,
    F9,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub lang: LangChoice,
    pub hotkey: Hotkey,
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: LangChoice::Auto,
            hotkey: Hotkey::CtrlShiftSpace,
            autostart: false,
        }
    }
}

impl Settings {
    /// Reads `lang=auto|fa|en`, `hotkey=ctrl-shift-space|ctrl-alt-space|f9`,
    /// `autostart=true|false`. A missing file or a bad value gives the default for that value.
    pub fn load(path: &Path) -> Settings {
        let mut s = Settings::default();
        let text = std::fs::read_to_string(path).unwrap_or_default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("lang", "auto") => s.lang = LangChoice::Auto,
                ("lang", "fa") => s.lang = LangChoice::Fixed(Lang::Fa),
                ("lang", "en") => s.lang = LangChoice::Fixed(Lang::En),
                ("hotkey", "ctrl-shift-space") => s.hotkey = Hotkey::CtrlShiftSpace,
                ("hotkey", "ctrl-alt-space") => s.hotkey = Hotkey::CtrlAltSpace,
                ("hotkey", "f9") => s.hotkey = Hotkey::F9,
                ("autostart", "true") => s.autostart = true,
                ("autostart", "false") => s.autostart = false,
                _ => {}
            }
        }
        s
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let lang = match self.lang {
            LangChoice::Auto => "auto",
            LangChoice::Fixed(Lang::Fa) => "fa",
            LangChoice::Fixed(Lang::En) => "en",
        };
        let hotkey = match self.hotkey {
            Hotkey::CtrlShiftSpace => "ctrl-shift-space",
            Hotkey::CtrlAltSpace => "ctrl-alt-space",
            Hotkey::F9 => "f9",
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("cannot create settings folder {}: {e}", dir.display()))?;
        }
        let text = format!(
            "lang={lang}\nhotkey={hotkey}\nautostart={}\n",
            self.autostart
        );
        std::fs::write(path, text)
            .map_err(|e| format!("cannot write settings file {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A fresh folder under the system temp dir, unique per test and per process.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tinydict-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn settings_roundtrip() {
        let dir = temp_dir("roundtrip");
        // The nested folder checks that save creates the parent folder.
        let path = dir.join("sub").join("settings.txt");
        let s = Settings {
            lang: LangChoice::Fixed(Lang::En),
            hotkey: Hotkey::F9,
            autostart: true,
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let s2 = Settings {
            lang: LangChoice::Fixed(Lang::Fa),
            hotkey: Hotkey::CtrlAltSpace,
            autostart: false,
        };
        s2.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s2);
        let s3 = Settings::default();
        s3.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_corrupt_file_gives_defaults() {
        let dir = temp_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.txt");
        std::fs::write(
            &path,
            "lang=de\nhotkey=\ngarbage\nautostart=yes\n\u{0}\u{1}",
        )
        .unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        // One bad value does not reset the good ones.
        std::fs::write(&path, "lang=fa\nhotkey=f10\nautostart=true\n").unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.lang, LangChoice::Fixed(Lang::Fa));
        assert_eq!(s.hotkey, Hotkey::CtrlShiftSpace);
        assert!(s.autostart);
        // Bytes that are not UTF-8 also give the defaults.
        std::fs::write(&path, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_missing_file_gives_defaults() {
        let path = temp_dir("missing").join("settings.txt");
        assert_eq!(Settings::load(&path), Settings::default());
    }
}
