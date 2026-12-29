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

/// The default key that cancels a recording. It is registered only while a recording or
/// its transcription runs, so the key works as usual in other apps the rest of the time.
pub const DEFAULT_CANCEL_HOTKEY: &str = "Esc";

/// A hotkey from the settings file: letters, digits and '+' only, at most 40 characters.
/// The app still checks that global-hotkey can parse it.
fn valid_hotkey(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 40
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+')
        // No empty part: "Esc+", "+B" and "Ctrl++B" are not keys.
        && !value.split('+').any(str::is_empty)
}

/// Builds a hotkey name from Windows virtual-key codes, for the "record a hotkey" menu.
/// Supported keys: A-Z, 0-9, Space and F1-F24. Letters, digits and Space need at least
/// one modifier, so the hotkey does not block normal typing. Returns `None` for any other
/// key, and for a modifier key alone.
pub fn hotkey_from_vk(vk: u16, ctrl: bool, shift: bool, alt: bool, win: bool) -> Option<String> {
    let key = key_name(vk)?;
    let is_f_key = (0x70..=0x87).contains(&vk);
    if !(ctrl || shift || alt || win || is_f_key) {
        return None;
    }
    Some(with_modifiers(ctrl, shift, alt, win, &key))
}

/// Builds the name of the keys pressed after a paste (`press_keys`), from Windows
/// virtual-key codes. Like `hotkey_from_vk`, but Enter and Tab are allowed too, and no
/// key needs a modifier: these keys are pressed once, they are not a global hotkey.
pub fn press_from_vk(vk: u16, ctrl: bool, shift: bool, alt: bool, win: bool) -> Option<String> {
    let key = match vk {
        0x0D => "Enter".to_string(),
        0x09 => "Tab".to_string(),
        _ => key_name(vk)?,
    };
    Some(with_modifiers(ctrl, shift, alt, win, &key))
}

/// Builds the name of the cancel key from Windows virtual-key codes. Like `press_from_vk`
/// (a key alone is allowed: it is registered only while recording), and Esc is allowed too.
pub fn cancel_from_vk(vk: u16, ctrl: bool, shift: bool, alt: bool, win: bool) -> Option<String> {
    match vk {
        0x1B => Some(with_modifiers(ctrl, shift, alt, win, "Esc")),
        _ => press_from_vk(vk, ctrl, shift, alt, win),
    }
}

/// The Windows virtual-key codes of a `press_keys` name: the modifiers first, the key last.
/// "Ctrl+Enter" -> [0x11, 0x0D]. `None` for an unknown name.
pub fn vks_from_keys(name: &str) -> Option<Vec<u16>> {
    let mut parts: Vec<&str> = name.split('+').collect();
    let key = parts.pop()?;
    let mut vks = Vec::new();
    for part in parts {
        let vk = match part {
            "Ctrl" => 0x11,
            "Shift" => 0x10,
            "Alt" => 0x12,
            "Super" => 0x5B,
            _ => return None,
        };
        if vks.contains(&vk) {
            return None;
        }
        vks.push(vk);
    }
    let vk = match key {
        "Enter" => 0x0D,
        "Tab" => 0x09,
        "Space" => 0x20,
        k if k.len() == 1
            && k.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) =>
        {
            k.as_bytes()[0] as u16
        }
        k => match k.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
            Some(n @ 1..=24) if !k.starts_with("F0") => 0x6F + n,
            _ => return None,
        },
    };
    vks.push(vk);
    Some(vks)
}

/// A-Z, 0-9, Space and F1-F24; `None` for any other key.
fn key_name(vk: u16) -> Option<String> {
    Some(match vk {
        0x41..=0x5A | 0x30..=0x39 => char::from(vk as u8).to_string(),
        0x20 => "Space".to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => return None,
    })
}

/// "Ctrl+Shift+" (in this order, only the ones that are on) and then `key`.
fn with_modifiers(ctrl: bool, shift: bool, alt: bool, win: bool, key: &str) -> String {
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
    name.push_str(key);
    name
}

/// macOS key codes (`kVK_*`, the physical keys of an ANSI keyboard) and the Windows
/// virtual-key codes of the same keys. macOS records and presses keys with these, so the
/// key names and `vks_from_keys` stay the same on both systems.
#[rustfmt::skip]
const MAC_KEYS: [(u16, u16); 64] = [
    (0, 0x41), (11, 0x42), (8, 0x43), (2, 0x44), (14, 0x45), (3, 0x46), (5, 0x47),
    (4, 0x48), (34, 0x49), (38, 0x4A), (40, 0x4B), (37, 0x4C), (46, 0x4D), (45, 0x4E),
    (31, 0x4F), (35, 0x50), (12, 0x51), (15, 0x52), (1, 0x53), (17, 0x54), (32, 0x55),
    (9, 0x56), (13, 0x57), (7, 0x58), (16, 0x59), (6, 0x5A),
    (29, 0x30), (18, 0x31), (19, 0x32), (20, 0x33), (21, 0x34), (23, 0x35), (22, 0x36),
    (26, 0x37), (28, 0x38), (25, 0x39),
    (36, 0x0D), (48, 0x09), (49, 0x20), (53, 0x1B),
    (122, 0x70), (120, 0x71), (99, 0x72), (118, 0x73), (96, 0x74), (97, 0x75), (98, 0x76),
    (100, 0x77), (101, 0x78), (109, 0x79), (103, 0x7A), (111, 0x7B), (105, 0x7C),
    (107, 0x7D), (113, 0x7E), (106, 0x7F), (64, 0x80), (79, 0x81), (80, 0x82), (90, 0x83),
    // Modifiers: Command, Shift, Option, Control.
    (55, 0x5B), (56, 0x10), (58, 0x12), (59, 0x11),
];

/// The Windows virtual-key code of a macOS key code; `None` for a key the app does not use.
pub fn vk_from_mac(code: u16) -> Option<u16> {
    MAC_KEYS.iter().find(|(c, _)| *c == code).map(|(_, vk)| *vk)
}

/// The macOS key code of a Windows virtual-key code.
pub fn mac_from_vk(vk: u16) -> Option<u16> {
    MAC_KEYS.iter().find(|(_, v)| *v == vk).map(|(c, _)| *c)
}

/// What happens to the text after a recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterStop {
    /// Paste into the focused app. The clipboard gets its old text back, unless
    /// `keep_clipboard` is on.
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
    /// Cancels the recording or its transcription. Never the same as the other two.
    pub cancel_hotkey: String,
    pub autostart: bool,
    /// Seconds of silence after speech that stop the recording; 0 is off.
    pub auto_stop: u32,
    pub after_stop: AfterStop,
    /// Paste: leave the text on the clipboard after the paste.
    pub keep_clipboard: bool,
    /// Paste: press `press_keys` after the paste (for example Enter to send a message).
    pub press_after_paste: bool,
    /// Keys in the `press_from_vk` form, for example "Enter" or "Ctrl+Enter".
    pub press_keys: String,
    /// Paste or Copy: hide the panel when the text is out.
    pub hide_panel: bool,
    pub buttons: Buttons,
    /// tinyasr beam width, one of BEAM_CHOICES.
    pub beam: usize,
    /// Check for a new version once a day and install it when nothing runs.
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: LangChoice::Auto,
            hotkey: DEFAULT_HOTKEY.to_string(),
            panel_hotkey: DEFAULT_PANEL_HOTKEY.to_string(),
            cancel_hotkey: DEFAULT_CANCEL_HOTKEY.to_string(),
            autostart: false,
            auto_stop: 0,
            after_stop: AfterStop::Paste,
            keep_clipboard: false,
            press_after_paste: false,
            press_keys: "Enter".to_string(),
            hide_panel: false,
            buttons: Buttons::default(),
            beam: tinyasr::DEFAULT_BEAM,
            auto_update: true,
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
    /// `panel_hotkey=<Mod+Key>`, `cancel_hotkey=<keys>` (the three hotkeys all differ),
    /// `autostart=true|false`, `auto_stop=<one of AUTO_STOP_CHOICES>`,
    /// `after_stop=paste|copy|show`, `keep_clipboard=true|false`,
    /// `press_after_paste=true|false`, `press_keys=<keys>` (see `vks_from_keys`),
    /// `hide_panel=true|false`, `buttons=<comma list of record,copy,paste,settings>`,
    /// `beam=<one of BEAM_CHOICES>`, `auto_update=true|false`.
    /// Returns false (and changes nothing) for an unknown key or a bad value.
    pub fn apply(&mut self, key: &str, value: &str) -> bool {
        self.try_apply(key, value).is_some()
    }

    fn try_apply(&mut self, key: &str, value: &str) -> Option<()> {
        match (key, value) {
            ("lang", "auto") => self.lang = LangChoice::Auto,
            ("lang", "fa") => self.lang = LangChoice::Fixed(Lang::Fa),
            ("lang", "en") => self.lang = LangChoice::Fixed(Lang::En),
            // Two actions on one key cannot both be registered.
            ("hotkey" | "panel_hotkey" | "cancel_hotkey", v)
                if valid_hotkey(v) && !self.other_hotkeys(key).contains(&v) =>
            {
                *self.hotkey_mut(key)? = v.to_string()
            }
            ("autostart", "true") => self.autostart = true,
            ("autostart", "false") => self.autostart = false,
            ("auto_stop", v) => {
                self.auto_stop = *AUTO_STOP_CHOICES.iter().find(|n| n.to_string() == v)?
            }
            ("after_stop", "paste") => self.after_stop = AfterStop::Paste,
            ("after_stop", "copy") => self.after_stop = AfterStop::Copy,
            ("after_stop", "show") => self.after_stop = AfterStop::Show,
            ("keep_clipboard", v) => self.keep_clipboard = bool_value(v)?,
            ("press_after_paste", v) => self.press_after_paste = bool_value(v)?,
            ("hide_panel", v) => self.hide_panel = bool_value(v)?,
            ("auto_update", v) => self.auto_update = bool_value(v)?,
            ("press_keys", v) if valid_hotkey(v) && vks_from_keys(v).is_some() => {
                self.press_keys = v.to_string()
            }
            ("beam", v) => self.beam = *BEAM_CHOICES.iter().find(|n| n.to_string() == v)?,
            ("buttons", v) => self.buttons = Buttons::parse(v)?,
            _ => return None,
        }
        Some(())
    }

    /// The two hotkeys that are not `key`.
    fn other_hotkeys(&self, key: &str) -> Vec<&str> {
        [
            ("hotkey", &self.hotkey),
            ("panel_hotkey", &self.panel_hotkey),
            ("cancel_hotkey", &self.cancel_hotkey),
        ]
        .into_iter()
        .filter(|(k, _)| *k != key)
        .map(|(_, v)| v.as_str())
        .collect()
    }

    fn hotkey_mut(&mut self, key: &str) -> Option<&mut String> {
        match key {
            "hotkey" => Some(&mut self.hotkey),
            "panel_hotkey" => Some(&mut self.panel_hotkey),
            "cancel_hotkey" => Some(&mut self.cancel_hotkey),
            _ => None,
        }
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
            ("cancel_hotkey", self.cancel_hotkey.clone()),
            ("autostart", self.autostart.to_string()),
            ("auto_stop", self.auto_stop.to_string()),
            ("after_stop", after_stop.to_string()),
            ("keep_clipboard", self.keep_clipboard.to_string()),
            ("press_after_paste", self.press_after_paste.to_string()),
            ("press_keys", self.press_keys.clone()),
            ("hide_panel", self.hide_panel.to_string()),
            ("buttons", self.buttons.to_text()),
            ("beam", self.beam.to_string()),
            ("auto_update", self.auto_update.to_string()),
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

/// "true" or "false" only.
fn bool_value(v: &str) -> Option<bool> {
    match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Which optional buttons the panel shows (Close is always there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons {
    pub record: bool,
    pub copy: bool,
    pub settings: bool,
}

impl Default for Buttons {
    fn default() -> Self {
        Buttons {
            record: true,
            copy: true,
            settings: true,
        }
    }
}

impl Buttons {
    const NAMES: [&str; 3] = ["record", "copy", "settings"];

    fn flags(&self) -> [bool; 3] {
        [self.record, self.copy, self.settings]
    }

    /// "record,copy" -> those two on. An empty text turns all off. An unknown name is an error.
    fn parse(text: &str) -> Option<Buttons> {
        let mut on = [false; 3];
        // "paste" was a button in older versions; files that still have it stay valid.
        for name in text
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty() && *n != "paste")
        {
            let i = Self::NAMES.iter().position(|n| *n == name)?;
            on[i] = true;
        }
        Some(Buttons {
            record: on[0],
            copy: on[1],
            settings: on[2],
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
            cancel_hotkey: "Ctrl+Q".to_string(),
            autostart: true,
            auto_stop: 5,
            beam: 2,
            after_stop: AfterStop::Copy,
            keep_clipboard: true,
            press_after_paste: true,
            press_keys: "Ctrl+Shift+Enter".to_string(),
            hide_panel: true,
            auto_update: false,
            buttons: Buttons {
                record: true,
                copy: false,
                settings: false,
            },
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let s2 = Settings {
            lang: LangChoice::Fixed(Lang::Fa),
            hotkey: "Ctrl+Alt+K".to_string(),
            panel_hotkey: "Ctrl+Alt+Super+H".to_string(),
            cancel_hotkey: "Esc".to_string(),
            autostart: false,
            auto_stop: 1,
            beam: 1,
            after_stop: AfterStop::Show,
            keep_clipboard: false,
            press_after_paste: false,
            press_keys: "Tab".to_string(),
            hide_panel: false,
            auto_update: true,
            buttons: Buttons {
                record: false,
                copy: false,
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
    fn press_keys_from_vk_and_back() {
        // Enter and Tab alone are allowed here, unlike for a global hotkey.
        for (vk, ctrl, shift, name) in [
            (0x0D, false, false, "Enter"),
            (0x0D, true, false, "Ctrl+Enter"),
            (0x0D, false, true, "Shift+Enter"),
            (0x09, false, false, "Tab"),
            (0x41, false, false, "A"),
            (0x31, true, true, "Ctrl+Shift+1"),
            (0x20, false, false, "Space"),
            (0x7B, false, false, "F12"),
        ] {
            let got = press_from_vk(vk, ctrl, shift, false, false);
            assert_eq!(got.as_deref(), Some(name), "{vk:#x}");
            // The name maps back to the same key, after its modifiers.
            let vks = vks_from_keys(name).unwrap();
            assert_eq!(vks.last(), Some(&vk), "{name}");
            assert_eq!(vks.len(), 1 + ctrl as usize + shift as usize, "{name}");
        }
        assert_eq!(
            vks_from_keys("Ctrl+Shift+Alt+Super+F24"),
            Some(vec![0x11, 0x10, 0x12, 0x5B, 0x87])
        );
        assert_eq!(hotkey_from_vk(0x0D, true, false, false, false), None);
        for bad in [
            "",
            "+",
            "Ctrl+",
            "Hyper+A",
            "Ctrl+Ctrl+A",
            "F0",
            "F01",
            "F25",
            "Esc",
            "ab",
        ] {
            assert_eq!(vks_from_keys(bad), None, "{bad:?}");
        }
        // Modifier keys alone and unknown keys give no name.
        for vk in [0x10, 0x11, 0x12, 0x5B, 0x1B, 0x88] {
            assert_eq!(
                press_from_vk(vk, true, false, false, false),
                None,
                "{vk:#x}"
            );
        }
    }

    #[test]
    fn default_hotkeys_are_valid() {
        let all = [DEFAULT_HOTKEY, DEFAULT_PANEL_HOTKEY, DEFAULT_CANCEL_HOTKEY];
        for h in all {
            assert!(valid_hotkey(h), "{h}");
        }
        assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
        // Esc is allowed only as the cancel key; the other keys as for press_keys.
        assert_eq!(
            cancel_from_vk(0x1B, false, false, false, false).as_deref(),
            Some("Esc")
        );
        assert_eq!(
            cancel_from_vk(0x1B, true, false, false, false).as_deref(),
            Some("Ctrl+Esc")
        );
        assert_eq!(
            cancel_from_vk(0x0D, false, false, false, false).as_deref(),
            Some("Enter")
        );
        assert_eq!(cancel_from_vk(0x11, true, false, false, false), None);
        assert_eq!(press_from_vk(0x1B, false, false, false, false), None);
        assert_eq!(hotkey_from_vk(0x1B, true, false, false, false), None);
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
        assert!(s.apply("buttons", "copy, record"));
        assert!(s.apply("autostart", "true"));
        assert!(s.apply("hotkey", "Ctrl+Alt+K"));
        assert!(s.apply("panel_hotkey", "F10"));
        assert!(s.apply("cancel_hotkey", "F11"));
        assert!(s.apply("keep_clipboard", "true"));
        assert!(s.apply("press_after_paste", "true"));
        assert!(s.apply("press_keys", "Ctrl+Enter"));
        assert!(s.apply("hide_panel", "true"));
        assert!(s.apply("beam", "2"));
        assert!(s.apply("auto_update", "false"));
        let good = s.clone();
        assert_eq!(s.buttons.to_text(), "record,copy");
        // An old file with the removed Paste button still loads.
        let mut old = s.clone();
        assert!(old.apply("buttons", "record,copy,paste,settings"));
        assert_eq!(old.buttons.to_text(), "record,copy,settings");
        // Bad values and unknown keys change nothing.
        for (key, value) in [
            ("lang", "de"),
            ("auto_stop", "7"),
            ("after_stop", "type"),
            ("buttons", "record,delete"),
            ("autostart", "yes"),
            ("hotkey", "Ctrl+Shift+<"),
            ("hotkey", "Ctrl+"),
            ("panel_hotkey", "+M"),
            ("hotkey", "Ctrl++B"),
            ("panel_hotkey", ""),
            // One key cannot have both actions.
            ("panel_hotkey", "Ctrl+Alt+K"),
            ("hotkey", "F10"),
            ("cancel_hotkey", "F10"),
            ("cancel_hotkey", "Ctrl+Alt+K"),
            ("hotkey", "F11"),
            ("panel_hotkey", "F11"),
            ("cancel_hotkey", "Esc+"),
            ("beam", "3"),
            ("beam", "0"),
            ("beam", "8"),
            ("keep_clipboard", "yes"),
            ("press_after_paste", "1"),
            ("hide_panel", ""),
            ("auto_update", "no"),
            ("auto_update", "TRUE"),
            ("press_keys", ""),
            ("press_keys", "Enter+Ctrl"),
            ("press_keys", "Ctrl+Ctrl+A"),
            ("press_keys", "Esc"),
            ("press_keys", "F25"),
            ("press_keys", "a"),
            ("volume", "3"),
        ] {
            assert!(!s.apply(key, value), "{key}={value}");
            assert_eq!(s, good, "{key}={value}");
        }
        // An empty button list is valid: all optional buttons are hidden.
        assert!(s.apply("buttons", ""));
        assert_eq!(s.buttons.flags(), [false; 3]);
        // Every value written by pairs() is read back by apply().
        for (key, value) in good.pairs() {
            assert!(s.apply(key, &value), "{key}={value}");
        }
        assert_eq!(s, good);
    }

    #[test]
    fn mac_key_codes_match_windows_keys() {
        assert_eq!(vk_from_mac(11), Some(0x42), "B");
        assert_eq!(vk_from_mac(36), Some(0x0D), "Return");
        assert_eq!(vk_from_mac(122), Some(0x70), "F1");
        assert_eq!(vk_from_mac(55), Some(0x5B), "Command");
        assert_eq!(vk_from_mac(10), None, "a key the app does not use");
        assert_eq!(mac_from_vk(0x11), Some(59), "Control");
        assert_eq!(mac_from_vk(0x56), Some(9), "V");
        assert_eq!(mac_from_vk(0x84), None, "F21 has no Mac key");
        // One entry per key both ways, and every A-Z, 0-9 and F1-F20 key is there.
        for (code, vk) in MAC_KEYS {
            assert_eq!(vk_from_mac(code), Some(vk), "{code}");
            assert_eq!(mac_from_vk(vk), Some(code), "{vk:#x}");
        }
        for vk in (0x41..=0x5A).chain(0x30..=0x39).chain(0x70..=0x83) {
            assert!(mac_from_vk(vk).is_some(), "{vk:#x}");
        }
        // A recorded Mac key gives the same name as on Windows, and back to the same keys.
        let name = hotkey_from_vk(vk_from_mac(11).unwrap(), false, true, false, true).unwrap();
        assert_eq!(name, "Shift+Super+B");
        let codes: Vec<u16> = vks_from_keys("Ctrl+Enter")
            .unwrap()
            .into_iter()
            .map(|vk| mac_from_vk(vk).unwrap())
            .collect();
        assert_eq!(codes, [59, 36]);
    }
}
