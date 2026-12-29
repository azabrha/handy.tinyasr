//! The tray icon and its menu (shared by both platforms).

use tinydict_core::engine::{Lang, LangChoice};
use tinydict_core::settings::{HOTKEY_PRESETS, Settings};
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// What a menu click asks for.
pub enum Click {
    Lang(LangChoice),
    Hotkey(String),
    RecordHotkey,
    Autostart,
    Recent(usize),
    Quit,
}

const LANGS: [(&str, &str, LangChoice); 3] = [
    ("lang-auto", "Auto (fa/en)", LangChoice::Auto),
    ("lang-fa", "Persian", LangChoice::Fixed(Lang::Fa)),
    ("lang-en", "English", LangChoice::Fixed(Lang::En)),
];

pub struct Tray {
    icon: TrayIcon,
    langs: Vec<CheckMenuItem>,
    hotkeys: Vec<CheckMenuItem>,
    current_hotkey: MenuItem,
    autostart: CheckMenuItem,
    recent: Submenu,
}

impl Tray {
    pub fn new(settings: &Settings) -> Result<Tray, String> {
        let langs: Vec<CheckMenuItem> = LANGS.iter().map(|l| check(l.0, l.1)).collect();
        let hotkeys: Vec<CheckMenuItem> = HOTKEY_PRESETS
            .iter()
            .enumerate()
            .map(|(i, h)| check(&format!("hotkey-{i}"), h))
            .collect();
        let current_hotkey = MenuItem::new("", false, None);
        let autostart = check("autostart", "Start at login");
        let recent = Submenu::new("Recent", true);

        let lang_menu = submenu("Language", &langs).map_err(|e| e.to_string())?;
        let hotkey_menu = submenu("Hotkey", &hotkeys).map_err(|e| e.to_string())?;
        hotkey_menu
            .append_items(&[
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id("hotkey-record", "Record a new hotkey...", true, None),
                &current_hotkey,
            ])
            .map_err(|e| e.to_string())?;
        let menu = Menu::new();
        menu.append_items(&[
            &lang_menu,
            &hotkey_menu,
            &autostart,
            &recent,
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("quit", "Quit", true, None),
        ])
        .map_err(|e| e.to_string())?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(circle_icon()?)
            .with_tooltip("tinydict")
            .build()
            .map_err(|e| e.to_string())?;
        let tray = Tray {
            icon,
            langs,
            hotkeys,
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
        for (item, (_, _, lang)) in self.langs.iter().zip(LANGS) {
            item.set_checked(lang == settings.lang);
        }
        for (item, hotkey) in self.hotkeys.iter().zip(HOTKEY_PRESETS) {
            item.set_checked(hotkey == settings.hotkey);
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
        if let Some((_, _, lang)) = LANGS.iter().find(|l| l.0 == id) {
            return Some(Click::Lang(*lang));
        }
        if let Some(i) = id
            .strip_prefix("hotkey-")
            .and_then(|i| i.parse::<usize>().ok())
        {
            return HOTKEY_PRESETS.get(i).map(|h| Click::Hotkey(h.to_string()));
        }
        match id {
            "hotkey-record" => Some(Click::RecordHotkey),
            "autostart" => Some(Click::Autostart),
            "quit" => Some(Click::Quit),
            _ => id.strip_prefix("recent-")?.parse().ok().map(Click::Recent),
        }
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
