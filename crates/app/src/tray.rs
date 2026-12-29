//! The tray icon and its menu (shared by both platforms). Every setting is in the panel's
//! settings view; the menu only opens the panel, the settings and the recent texts.

use tinydict_core::icon::{self, Look};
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
    look: Look,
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

        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("tinydict");
        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(mark(Look::Idle)?);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(mark(Look::Idle)?);
        let icon = builder.build().map_err(|e| e.to_string())?;
        let tray = Tray {
            icon,
            recent,
            look: Look::Idle,
        };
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

    /// Colours the icon by what the app does. On macOS the idle icon is a template, so the
    /// menu bar draws it in its own colour; the other looks keep their colour.
    pub fn set_look(&mut self, look: Look) {
        if look == self.look {
            return;
        }
        self.look = look;
        let result = mark(look).and_then(|i| {
            #[cfg(target_os = "macos")]
            let set = if look == Look::Idle {
                self.icon.set_icon_templated(Some(i))
            } else {
                self.icon.set_icon(Some(i))
            };
            #[cfg(not(target_os = "macos"))]
            let set = self.icon.set_icon(Some(i));
            set.map_err(|e| e.to_string())
        });
        if let Err(e) = result {
            crate::log(&format!("cannot change the tray icon: {e}"));
        }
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

/// The tinydict mark in the colour of `look` (drawn in `tinydict_core::icon`).
fn mark(look: Look) -> Result<Icon, String> {
    Icon::from_rgba(icon::rgba(look), icon::SIZE, icon::SIZE).map_err(|e| e.to_string())
}
