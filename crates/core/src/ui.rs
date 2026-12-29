//! The messages between the app and its HTML panel: commands in, state out (JSON).
//! No serde: the state is small, and `json_string` escapes every string.

use crate::settings::{AUTO_STOP_CHOICES, BEAM_CHOICES, Settings};

/// A message from the panel (`window.ipc.postMessage(text)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Start a recording, or stop the one that runs (the Listen / Stop button).
    Record,
    Copy,
    /// Hide the panel (the "-" button, and Esc when nothing runs).
    Close,
    /// Drop the recording or the text being made (the Cancel button, and Esc while it runs).
    Cancel,
    /// Record the next key combination as the setting `hotkey`, `panel_hotkey`,
    /// `cancel_hotkey` or `press_keys`: `record-hotkey:<key>`.
    RecordHotkey(String),
    /// The page has loaded and wants the state.
    Ready,
    /// Move the panel with the mouse (the OS layer handles it at once).
    Drag,
    /// Change one setting: `set:key=value`, checked by `Settings::apply`.
    Set(String, String),
    /// Look for a new version now (the "Check for updates" button).
    UpdateCheck,
    /// Download and install the new version ("Update now").
    UpdateNow,
    /// Stop the download.
    UpdateCancel,
    /// Open the release page in the browser ("What is new", or the full zip).
    UpdatePage,
}

impl Command {
    pub fn parse(text: &str) -> Option<Command> {
        Some(match text {
            "record" => Command::Record,
            "copy" => Command::Copy,
            "close" => Command::Close,
            "cancel" => Command::Cancel,
            "ready" => Command::Ready,
            "drag" => Command::Drag,
            "record-hotkey:hotkey" => Command::RecordHotkey("hotkey".into()),
            "record-hotkey:panel_hotkey" => Command::RecordHotkey("panel_hotkey".into()),
            "record-hotkey:press_keys" => Command::RecordHotkey("press_keys".into()),
            "record-hotkey:cancel_hotkey" => Command::RecordHotkey("cancel_hotkey".into()),
            "update-check" => Command::UpdateCheck,
            "update-now" => Command::UpdateNow,
            "update-cancel" => Command::UpdateCancel,
            "update-page" => Command::UpdatePage,
            _ => {
                let (key, value) = text.strip_prefix("set:")?.split_once('=')?;
                Command::Set(key.to_string(), value.to_string())
            }
        })
    }
}

/// What the panel shows.
pub struct State<'a> {
    pub status: &'a str,
    /// True when the status is an error (shown in red).
    pub error: bool,
    pub text: &'a str,
    pub recording: bool,
    /// The engine works on the final text.
    pub busy: bool,
    /// The setting (`hotkey`, `panel_hotkey`, `cancel_hotkey` or `press_keys`) that waits
    /// for new keys; empty when none.
    pub recording_hotkey: &'a str,
    pub settings: &'a Settings,
    /// `update::Update::to_json`.
    pub update: &'a str,
}

/// `s` as a JSON string literal, with quotes. Control characters, quotes, backslashes and
/// U+2028/U+2029 (line ends for JavaScript) are escaped, so the result is safe inside a script.
pub fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // `<` too, so a "</script>" in the text can never end a script block.
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' || c == '<' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_list<T: AsRef<str>>(items: &[T]) -> String {
    let items: Vec<String> = items.iter().map(|i| json_string(i.as_ref())).collect();
    format!("[{}]", items.join(","))
}

impl State<'_> {
    pub fn to_json(&self) -> String {
        let settings: Vec<String> = self
            .settings
            .pairs()
            .into_iter()
            .map(|(key, value)| format!("{}:{}", json_string(key), json_string(&value)))
            .collect();
        let auto_stop: Vec<String> = AUTO_STOP_CHOICES.iter().map(u32::to_string).collect();
        let beams: Vec<String> = BEAM_CHOICES.iter().map(usize::to_string).collect();
        format!(
            "{{\"status\":{},\"error\":{},\"text\":{},\"recording\":{},\"busy\":{},\
             \"recordingHotkey\":{},\"settings\":{{{}}},\"autoStopChoices\":{},\"beamChoices\":{},\
             \"update\":{}}}",
            json_string(self.status),
            self.error,
            json_string(self.text),
            self.recording,
            self.busy,
            json_string(self.recording_hotkey),
            settings.join(","),
            json_list(&auto_stop),
            json_list(&beams),
            self.update,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_command_parse() {
        assert_eq!(Command::parse("record"), Some(Command::Record));
        assert_eq!(Command::parse("copy"), Some(Command::Copy));
        assert_eq!(Command::parse("close"), Some(Command::Close));
        assert_eq!(Command::parse("cancel"), Some(Command::Cancel));
        assert_eq!(
            Command::parse("record-hotkey:cancel_hotkey"),
            Some(Command::RecordHotkey("cancel_hotkey".into()))
        );
        assert_eq!(
            Command::parse("record-hotkey:press_keys"),
            Some(Command::RecordHotkey("press_keys".into()))
        );
        assert_eq!(
            Command::parse("record-hotkey:hotkey"),
            Some(Command::RecordHotkey("hotkey".into()))
        );
        assert_eq!(
            Command::parse("record-hotkey:panel_hotkey"),
            Some(Command::RecordHotkey("panel_hotkey".into()))
        );
        assert_eq!(Command::parse("ready"), Some(Command::Ready));
        assert_eq!(Command::parse("drag"), Some(Command::Drag));
        assert_eq!(Command::parse("update-check"), Some(Command::UpdateCheck));
        assert_eq!(Command::parse("update-now"), Some(Command::UpdateNow));
        assert_eq!(Command::parse("update-cancel"), Some(Command::UpdateCancel));
        assert_eq!(Command::parse("update-page"), Some(Command::UpdatePage));
        assert_eq!(
            Command::parse("set:hotkey=Ctrl+Shift+B"),
            Some(Command::Set("hotkey".into(), "Ctrl+Shift+B".into()))
        );
        // The value may contain '='; only the first one splits.
        assert_eq!(
            Command::parse("set:buttons=a=b"),
            Some(Command::Set("buttons".into(), "a=b".into()))
        );
        for bad in [
            "",
            "Record",
            "set:",
            "set:lang",
            "quit",
            "record ",
            "record-hotkey",
            "record-hotkey:lang",
            "Cancel",
            "update",
            "update-now ",
            // The Paste button is gone.
            "paste",
        ] {
            assert_eq!(Command::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ui_json_string_escapes() {
        assert_eq!(json_string("سلام"), "\"سلام\"");
        assert_eq!(json_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(json_string("1\n2\r3\t"), "\"1\\n2\\r3\\t\"");
        assert_eq!(json_string("\u{1}\u{2028}"), "\"\\u0001\\u2028\"");
        assert_eq!(json_string("</script>"), "\"\\u003c/script>\"");
    }

    #[test]
    fn ui_state_json_has_every_field() {
        let settings = Settings::default();
        let json = State {
            status: "Ready",
            error: false,
            text: "متن \"x\"",
            recording: true,
            busy: false,
            recording_hotkey: "panel_hotkey",
            settings: &settings,
            update: "{\"state\":\"idle\"}",
        }
        .to_json();
        for part in [
            "\"status\":\"Ready\"",
            "\"error\":false",
            "\"text\":\"متن \\\"x\\\"\"",
            "\"recording\":true",
            "\"busy\":false",
            "\"recordingHotkey\":\"panel_hotkey\"",
            "\"panel_hotkey\":\"Ctrl+Shift+M\"",
            "\"keep_clipboard\":\"false\"",
            "\"press_after_paste\":\"false\"",
            "\"press_keys\":\"Enter\"",
            "\"hide_panel\":\"false\"",
            "\"lang\":\"auto\"",
            "\"after_stop\":\"paste\"",
            "\"buttons\":\"record,copy,settings\"",
            "\"cancel_hotkey\":\"Esc\"",
            "\"autoStopChoices\":[\"0\",\"1\",\"2\",\"3\",\"5\"]",
            "\"beamChoices\":[\"1\",\"2\",\"4\"]",
            "\"beam\":\"4\"",
            "\"auto_update\":\"true\"",
            "\"update\":{\"state\":\"idle\"}",
        ] {
            assert!(json.contains(part), "{part} not in {json}");
        }
        assert!(json.starts_with('{') && json.ends_with('}'));
    }
}
