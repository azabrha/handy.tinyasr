//! The tray icon and its menu (shared by both platforms). Every setting sits in the
//! "Settings" submenu; a settings item's id is its panel command (`set:key=value`), so the
//! panel and the menu go through the same code.

use tinydict_core::settings::{AUTO_STOP_CHOICES, BEAM_CHOICES, HOTKEY_PRESETS, Settings};
use tinydict_core::ui::Command;
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// What a menu click asks for.
pub enum Click {
    /// The same commands the panel sends (settings and "record a hotkey").
    Command(Command),
    ShowPanel,
    OpenSettings,
    ToggleAutostart,
    /// Show or hide one optional panel button ("record", "copy", "paste", "settings").
    ToggleButton(String),
    Recent(usize),
    Quit,
}

const PANEL_BUTTONS: [(&str, &str); 4] = [
    ("record", "Record / Stop"),
    ("copy", "Copy"),
    ("paste", "Paste"),
    ("settings", "Settings"),
];

pub struct Tray {
    icon: TrayIcon,
    /// Radio-like items: checked when the setting `key` has `value`.
    choices: Vec<(CheckMenuItem, &'static str, String)>,
    buttons: Vec<CheckMenuItem>,
    current_hotkey: MenuItem,
    autostart: CheckMenuItem,
    recent: Submenu,
}

impl Tray {
    pub fn new(settings: &Settings) -> Result<Tray, String> {
        let err = |e: tray_icon::menu::Error| e.to_string();
        let mut choices = Vec::new();
        // One submenu of choices for the setting `key`.
        let mut group = |title: &str, key: &'static str, items: Vec<(String, String)>| {
            let checks: Vec<CheckMenuItem> = items
                .iter()
                .map(|(value, text)| check(&format!("set:{key}={value}"), text))
                .collect();
            let menu = submenu(title, &checks);
            for (item, (value, _)) in checks.into_iter().zip(items) {
                choices.push((item, key, value));
            }
            menu
        };
        let pair = |v: &str, t: &str| (v.to_string(), t.to_string());
        let lang_menu = group(
            "Language",
            "lang",
            vec![
                pair("auto", "Auto (fa/en)"),
                pair("fa", "Persian"),
                pair("en", "English"),
            ],
        )
        .map_err(err)?;
        let hotkey_menu = group(
            "Hotkey",
            "hotkey",
            HOTKEY_PRESETS.iter().map(|h| pair(h, h)).collect(),
        )
        .map_err(err)?;
        let auto_stop_menu = group(
            "Auto stop on silence",
            "auto_stop",
            AUTO_STOP_CHOICES
                .iter()
                .map(|n| match n {
                    0 => pair("0", "Off"),
                    n => pair(&n.to_string(), &format!("{n} s")),
                })
                .collect(),
        )
        .map_err(err)?;
        let after_stop_menu = group(
            "After stop",
            "after_stop",
            vec![
                pair("paste", "Paste into the app"),
                pair("copy", "Copy to clipboard"),
                pair("show", "Only show"),
            ],
        )
        .map_err(err)?;
        let beam_menu = group(
            "Accuracy / speed",
            "beam",
            BEAM_CHOICES
                .iter()
                .map(|b| pair(&b.to_string(), &beam_label(*b)))
                .collect(),
        )
        .map_err(err)?;
        let current_hotkey = MenuItem::new("", false, None);
        hotkey_menu
            .append_items(&[
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id("record-hotkey", "Record a new hotkey...", true, None),
                &current_hotkey,
            ])
            .map_err(err)?;
        let buttons: Vec<CheckMenuItem> = PANEL_BUTTONS
            .iter()
            .map(|(name, text)| check(&format!("button:{name}"), text))
            .collect();
        let buttons_menu = submenu("Panel buttons", &buttons).map_err(err)?;
        let autostart = check("autostart", "Start at login");
        let settings_menu = Submenu::with_items(
            "Settings",
            true,
            &[
                &MenuItem::with_id("open-settings", "Open settings window", true, None),
                &PredefinedMenuItem::separator(),
                &lang_menu,
                &hotkey_menu,
                &auto_stop_menu,
                &after_stop_menu,
                &beam_menu,
                &buttons_menu,
                &autostart,
            ],
        )
        .map_err(err)?;
        let recent = Submenu::new("Recent", true);
        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id("show", "Show panel", true, None),
            &settings_menu,
            &recent,
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("quit", "Quit", true, None),
        ])
        .map_err(err)?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(circle_icon()?)
            .with_tooltip("tinydict")
            .build()
            .map_err(|e| e.to_string())?;
        let tray = Tray {
            icon,
            choices,
            buttons,
            current_hotkey,
            autostart,
            recent,
        };
        tray.show(settings);
        tray.set_recent(&[]);
        Ok(tray)
    }

    /// Sets every check mark from `settings` (a click toggles the clicked item by itself).
    pub fn show(&self, settings: &Settings) {
        let pairs = settings.pairs();
        let value = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.as_str())
        };
        for (item, key, v) in &self.choices {
            item.set_checked(value(key) == Some(v.as_str()));
        }
        let shown: Vec<&str> = value("buttons").unwrap_or("").split(',').collect();
        for (item, (name, _)) in self.buttons.iter().zip(PANEL_BUTTONS) {
            item.set_checked(shown.contains(&name));
        }
        self.current_hotkey
            .set_text(format!("Current: {}", settings.hotkey));
        let _ = self.icon.set_tooltip(Some(format!(
            "tinydict - press {} to dictate",
            settings.hotkey
        )));
        self.autostart.set_checked(settings.autostart);
    }

    /// Rebuilds the "Recent" submenu from the history, newest first.
    pub fn set_recent(&self, items: &[String]) {
        while self.recent.remove_at(0).is_some() {}
        let mut result = Ok(());
        if items.is_empty() {
            result = self.recent.append(&MenuItem::new("(empty)", false, None));
        }
        for (i, text) in items.iter().enumerate() {
            let item = MenuItem::with_id(format!("recent-{i}"), label(text), true, None);
            result = result.and(self.recent.append(&item));
        }
        if let Err(e) = result {
            crate::log(&format!("cannot update the Recent menu: {e}"));
        }
    }

    pub fn click(&self, id: &MenuId) -> Option<Click> {
        let id: &str = id.as_ref();
        if let Some(name) = id.strip_prefix("button:") {
            return Some(Click::ToggleButton(name.to_string()));
        }
        if let Some(i) = id.strip_prefix("recent-") {
            return i.parse().ok().map(Click::Recent);
        }
        match id {
            "show" => Some(Click::ShowPanel),
            "open-settings" => Some(Click::OpenSettings),
            "autostart" => Some(Click::ToggleAutostart),
            "quit" => Some(Click::Quit),
            _ => Command::parse(id).map(Click::Command),
        }
    }
}

/// The menu text of a beam width (the same words as in panel.html).
fn beam_label(beam: usize) -> String {
    match beam {
        // Measured: beam 1 is less accurate and not faster than beam 2 or 4.
        1 => "Less accurate (beam 1)".to_string(),
        4 => "Default (beam 4)".to_string(),
        b => format!("Beam {b}"),
    }
}

fn check(id: &str, text: &str) -> CheckMenuItem {
    CheckMenuItem::with_id(id, text, true, false, None)
}

fn submenu(text: &str, items: &[CheckMenuItem]) -> tray_icon::menu::Result<Submenu> {
    let items: Vec<&dyn IsMenuItem> = items.iter().map(|i| i as &dyn IsMenuItem).collect();
    Submenu::with_items(text, true, &items)
}

/// One line, at most 40 characters, for a menu label.
fn label(text: &str) -> String {
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(40) {
        Some((end, _)) => format!("{}...", &line[..end]),
        None => line,
    }
}

/// A filled 32x32 circle, so no image file or image crate is needed.
fn circle_icon() -> Result<Icon, String> {
    const SIZE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let alpha = if dx * dx + dy * dy <= 14.0 * 14.0 {
                255
            } else {
                0
            };
            rgba.extend_from_slice(&[220, 50, 50, alpha]);
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| e.to_string())
}
