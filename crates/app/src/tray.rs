//! The tray icon and its menu (shared by both platforms). Every setting is in the panel's
//! settings view; the menu only opens the panel, the settings and the recent texts.

use tinydict_core::settings::Settings;
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// What a menu click asks for.
pub enum Click {
    ShowPanel,
    OpenSettings,
    Recent(usize),
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    recent: Submenu,
}

impl Tray {
    pub fn new(settings: &Settings) -> Result<Tray, String> {
        let recent = Submenu::new("Recent", true);
        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id("show", "Show panel", true, None),
            &MenuItem::with_id("open-settings", "Settings", true, None),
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
        let tray = Tray { icon, recent };
        tray.show(settings);
        tray.set_recent(&[]);
        Ok(tray)
    }

    /// Shows the current hotkey in the tooltip.
    pub fn show(&self, settings: &Settings) {
        let _ = self.icon.set_tooltip(Some(format!(
            "tinydict - press {} to dictate",
            settings.hotkey
        )));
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
        if let Some(i) = id.strip_prefix("recent-") {
            return i.parse().ok().map(Click::Recent);
        }
        match id {
            "show" => Some(Click::ShowPanel),
            "open-settings" => Some(Click::OpenSettings),
            "quit" => Some(Click::Quit),
            _ => None,
        }
    }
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
