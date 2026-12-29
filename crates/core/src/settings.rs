//! User settings, saved as "key=value" lines.

use crate::engine::{Lang, LangChoice};
use std::path::Path;

/// The default hotkey. Left and right Ctrl, Shift and Alt both work.
pub const DEFAULT_HOTKEY: &str = if cfg!(target_os = "macos") {
    "Cmd+Shift+B"
} else {
    "Ctrl+Shift+B"
};

/// The default hotkey that hides the panel or shows it again.
pub const DEFAULT_PANEL_HOTKEY: &str = if cfg!(target_os = "macos") {
    "Cmd+Shift+M"
} else {
    "Ctrl+Shift+M"
};

/// A hotkey from the settings file: letters, digits and '+' only, at most 40 characters.
/// The app still checks that global-hotkey can parse it.
fn valid_hotkey(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 40
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+')
}

/// Builds a hotkey name from Windows virtual-key codes, for the "record a hotkey" menu.
/// Supported keys: A-Z, 0-9, Space and F1-F24. Letters, digits and Space need at least
/// one modifier, so the hotkey does not block normal typing. Returns `None` for any other
/// key, and for a modifier key alone.
pub fn hotkey_from_vk(vk: u16, ctrl: bool, shift: bool, alt: bool, win: bool) -> Option<String> {
    let key = match vk {
        0x41..=0x5A => char::from(vk as u8).to_string(),
        0x30..=0x39 => char::from(vk as u8).to_string(),
        0x20 => "Space".to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => return None,
    };
    let is_f_key = (0x70..=0x87).contains(&vk);
    if !(ctrl || shift || alt || win || is_f_key) {
        return None;
    }
    let mut name = String::new();
    for (on, part) in [
        (ctrl, "Ctrl+"),
        (shift, "Shift+"),
        (alt, "Alt+"),
        (win, "Super+"),
    ] {
        if on {
            name.push_str(part);
        }
    }
    name.push_str(&key);
    Some(name)
}

/// What happens to the text after a recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterStop {
    /// Paste into the focused app (the clipboard gets its old text back).
    Paste,
    /// Put the text on the clipboard only.
    Copy,
    /// Show it in the panel only.
    Show,
}

/// The "accuracy / speed" choices: the beam width of tinyasr (1 is greedy, the fastest).
/// Beam 8 is not offered: in the accuracy test it was no more accurate than 4, and slower.
pub const BEAM_CHOICES: [usize; 3] = [1, 2, 4];

/// The "auto stop on silence" choices in seconds; 0 is off.
pub const AUTO_STOP_CHOICES: [u32; 5] = [0, 1, 2, 3, 5];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub lang: LangChoice,
    pub hotkey: String,
    /// Hides or shows the panel. Never the same as `hotkey`.
    pub panel_hotkey: String,
    pub autostart: bool,
    /// Seconds of silence after speech that stop the recording; 0 is off.
    pub auto_stop: u32,
    pub after_stop: AfterStop,
    pub buttons: Buttons,
    /// tinyasr beam width, one of BEAM_CHOICES.
    pub beam: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: LangChoice::Auto,
            hotkey: DEFAULT_HOTKEY.to_string(),
            panel_hotkey: DEFAULT_PANEL_HOTKEY.to_string(),
            autostart: false,
            auto_stop: 0,
            after_stop: AfterStop::Paste,
            buttons: Buttons::default(),
            beam: tinyasr::DEFAULT_BEAM,
        }
    }
}

impl Settings {
    /// Reads "key=value" lines; see `apply` for the keys. A missing file or a bad value gives
    /// the default for that value. Old hotkey names such as `ctrl-shift-space` are bad values.
    pub fn load(path: &Path) -> Settings {
        let mut s = Settings::default();
        let text = std::fs::read_to_string(path).unwrap_or_default();
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                s.apply(key.trim(), value.trim());
            }
        }
        s
    }

    /// Sets one value from its text form, as in the settings file and the panel:
    /// `lang=auto|fa|en`, `hotkey=<Mod+Key>` (for example `Ctrl+Shift+B`),
    /// `panel_hotkey=<Mod+Key>` (not the same as `hotkey`),
    /// `autostart=true|false`, `auto_stop=<one of AUTO_STOP_CHOICES>`,
    /// `after_stop=paste|copy|show`, `buttons=<comma list of record,copy,paste,settings>`,
    /// `beam=<one of BEAM_CHOICES>`.
    /// Returns false (and changes nothing) for an unknown key or a bad value.
    pub fn apply(&mut self, key: &str, value: &str) -> bool {
        match (key, value) {
            ("lang", "auto") => self.lang = LangChoice::Auto,
            ("lang", "fa") => self.lang = LangChoice::Fixed(Lang::Fa),
            ("lang", "en") => self.lang = LangChoice::Fixed(Lang::En),
            // Two actions on one key cannot both be registered.
            ("hotkey", v) if valid_hotkey(v) && v != self.panel_hotkey => {
                self.hotkey = v.to_string()
            }
            ("panel_hotkey", v) if valid_hotkey(v) && v != self.hotkey => {
                self.panel_hotkey = v.to_string()
            }
            ("autostart", "true") => self.autostart = true,
            ("autostart", "false") => self.autostart = false,
            ("auto_stop", v) => match AUTO_STOP_CHOICES.iter().find(|n| n.to_string() == v) {
                Some(&n) => self.auto_stop = n,
                None => return false,
            },
            ("after_stop", "paste") => self.after_stop = AfterStop::Paste,
            ("after_stop", "copy") => self.after_stop = AfterStop::Copy,
            ("after_stop", "show") => self.after_stop = AfterStop::Show,
            ("beam", v) => match BEAM_CHOICES.iter().find(|n| n.to_string() == v) {
                Some(&n) => self.beam = n,
                None => return false,
            },
            ("buttons", v) => match Buttons::parse(v) {
                Some(b) => self.buttons = b,
                None => return false,
            },
            _ => return false,
        }
        true
    }

    /// Every value in its text form, in file order.
    pub fn pairs(&self) -> Vec<(&'static str, String)> {
        let lang = match self.lang {
            LangChoice::Auto => "auto",
            LangChoice::Fixed(Lang::Fa) => "fa",
            LangChoice::Fixed(Lang::En) => "en",
        };
        let after_stop = match self.after_stop {
            AfterStop::Paste => "paste",
            AfterStop::Copy => "copy",
            AfterStop::Show => "show",
        };
        vec![
            ("lang", lang.to_string()),
            ("hotkey", self.hotkey.clone()),
            ("panel_hotkey", self.panel_hotkey.clone()),
            ("autostart", self.autostart.to_string()),
            ("auto_stop", self.auto_stop.to_string()),
            ("after_stop", after_stop.to_string()),
            ("buttons", self.buttons.to_text()),
            ("beam", self.beam.to_string()),
        ]
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("cannot create settings folder {}: {e}", dir.display()))?;
        }
        let text: String = self
            .pairs()
            .into_iter()
            .map(|(key, value)| format!("{key}={value}\n"))
            .collect();
        std::fs::write(path, text)
            .map_err(|e| format!("cannot write settings file {}: {e}", path.display()))
    }
}

/// Which optional buttons the panel shows (Close is always there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons {
    pub record: bool,
    pub copy: bool,
    pub paste: bool,
    pub settings: bool,
}

impl Default for Buttons {
    fn default() -> Self {
        Buttons {
            record: true,
            copy: true,
            paste: true,
            settings: true,
        }
    }
}

impl Buttons {
    const NAMES: [&str; 4] = ["record", "copy", "paste", "settings"];

    fn flags(&self) -> [bool; 4] {
        [self.record, self.copy, self.paste, self.settings]
    }

    /// "record,paste" -> those two on. An empty text turns all off. An unknown name is an error.
    fn parse(text: &str) -> Option<Buttons> {
        let mut on = [false; 4];
        for name in text.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            let i = Self::NAMES.iter().position(|n| *n == name)?;
            on[i] = true;
        }
        Some(Buttons {
            record: on[0],
            copy: on[1],
            paste: on[2],
            settings: on[3],
        })
    }

    fn to_text(self) -> String {
        let on: Vec<&str> = Self::NAMES
            .iter()
            .zip(self.flags())
            .filter(|(_, on)| *on)
            .map(|(n, _)| *n)
            .collect();
        on.join(",")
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
            hotkey: "F9".to_string(),
            panel_hotkey: "F10".to_string(),
            autostart: true,
            auto_stop: 5,
            beam: 2,
            after_stop: AfterStop::Copy,
            buttons: Buttons {
                record: true,
                copy: false,
                paste: true,
                settings: false,
            },
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let s2 = Settings {
            lang: LangChoice::Fixed(Lang::Fa),
            hotkey: "Ctrl+Alt+K".to_string(),
            panel_hotkey: "Ctrl+Alt+Super+H".to_string(),
            autostart: false,
            auto_stop: 1,
            beam: 1,
            after_stop: AfterStop::Show,
            buttons: Buttons {
                record: false,
                copy: false,
                paste: false,
                settings: false,
            },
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
        std::fs::write(&path, "lang=fa\nhotkey=ctrl shift;x\nautostart=true\n").unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.lang, LangChoice::Fixed(Lang::Fa));
        assert_eq!(s.hotkey, DEFAULT_HOTKEY);
        assert!(s.autostart);
        // Old hotkey names, too long names and empty names give the default.
        for bad in ["ctrl-shift-space", "f 9", &"A+".repeat(21), ""] {
            std::fs::write(&path, format!("hotkey={bad}\n")).unwrap();
            assert_eq!(Settings::load(&path).hotkey, DEFAULT_HOTKEY, "{bad:?}");
        }
        // Auto stop must be one of the choices; after_stop must be a known word.
        for bad in [
            "auto_stop=4",
            "auto_stop=-1",
            "auto_stop=x",
            "after_stop=PASTE",
            "after_stop=",
        ] {
            std::fs::write(&path, format!("{bad}\n")).unwrap();
            assert_eq!(Settings::load(&path), Settings::default(), "{bad:?}");
        }
        std::fs::write(&path, "auto_stop=3\nafter_stop=show\n").unwrap();
        let s = Settings::load(&path);
        assert_eq!((s.auto_stop, s.after_stop), (3, AfterStop::Show));
        // A valid custom hotkey is kept as written.
        std::fs::write(&path, "hotkey=Ctrl+Shift+F12\n").unwrap();
        assert_eq!(Settings::load(&path).hotkey, "Ctrl+Shift+F12");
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

    #[test]
    fn hotkey_from_vk_names() {
        // B with both modifiers, as the tray recorder sees Ctrl+Shift+B.
        assert_eq!(
            hotkey_from_vk(0x42, true, true, false, false).as_deref(),
            Some("Ctrl+Shift+B")
        );
        assert_eq!(
            hotkey_from_vk(0x31, false, false, true, true).as_deref(),
            Some("Alt+Super+1")
        );
        assert_eq!(
            hotkey_from_vk(0x20, true, false, true, false).as_deref(),
            Some("Ctrl+Alt+Space")
        );
        // F-keys may be used alone; F1 is 0x70 and F24 is 0x87.
        assert_eq!(
            hotkey_from_vk(0x70, false, false, false, false).as_deref(),
            Some("F1")
        );
        assert_eq!(
            hotkey_from_vk(0x78, false, false, false, false).as_deref(),
            Some("F9")
        );
        assert_eq!(
            hotkey_from_vk(0x87, true, false, false, false).as_deref(),
            Some("Ctrl+F24")
        );
        // A letter, digit or Space alone would block typing.
        for vk in [0x42, 0x30, 0x20] {
            assert_eq!(hotkey_from_vk(vk, false, false, false, false), None);
        }
        // Modifier keys (Shift 0x10, Ctrl 0x11, Alt 0x12, LWin 0x5B) and other keys are not
        // supported as the main key.
        for vk in [0x10, 0x11, 0x12, 0x5B, 0x0D, 0x1B, 0x88] {
            assert_eq!(
                hotkey_from_vk(vk, true, false, false, false),
                None,
                "{vk:#x}"
            );
        }
    }

    #[test]
    fn default_hotkeys_are_valid() {
        for h in [DEFAULT_HOTKEY, DEFAULT_PANEL_HOTKEY] {
            assert!(valid_hotkey(h), "{h}");
        }
        assert_ne!(DEFAULT_HOTKEY, DEFAULT_PANEL_HOTKEY);
        // Every name the recorder makes is also valid in the settings file.
        let name = hotkey_from_vk(0x87, true, true, true, true).unwrap();
        assert!(valid_hotkey(&name), "{name}");
    }

    #[test]
    fn settings_apply_checks_every_value() {
        let mut s = Settings::default();
        assert!(s.apply("lang", "fa"));
        assert!(s.apply("auto_stop", "2"));
        assert!(s.apply("after_stop", "copy"));
        assert!(s.apply("buttons", "paste, record"));
        assert!(s.apply("autostart", "true"));
        assert!(s.apply("hotkey", "Ctrl+Alt+K"));
        assert!(s.apply("panel_hotkey", "F10"));
        assert!(s.apply("beam", "2"));
        let good = s.clone();
        assert_eq!(s.buttons.to_text(), "record,paste");
        // Bad values and unknown keys change nothing.
        for (key, value) in [
            ("lang", "de"),
            ("auto_stop", "7"),
            ("after_stop", "type"),
            ("buttons", "record,delete"),
            ("autostart", "yes"),
            ("hotkey", "Ctrl+Shift+<"),
            ("panel_hotkey", ""),
            // One key cannot have both actions.
            ("panel_hotkey", "Ctrl+Alt+K"),
            ("hotkey", "F10"),
            ("beam", "3"),
            ("beam", "0"),
            ("beam", "8"),
            ("volume", "3"),
        ] {
            assert!(!s.apply(key, value), "{key}={value}");
            assert_eq!(s, good, "{key}={value}");
        }
        // An empty button list is valid: all optional buttons are hidden.
        assert!(s.apply("buttons", ""));
        assert_eq!(s.buttons.flags(), [false; 4]);
        // Every value written by pairs() is read back by apply().
        for (key, value) in good.pairs() {
            assert!(s.apply(key, &value), "{key}={value}");
        }
        assert_eq!(s, good);
    }
}
