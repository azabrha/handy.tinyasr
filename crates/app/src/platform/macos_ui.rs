//! The macOS UI: the dictation panel (the same HTML page as on Windows, in WKWebView) and the
//! "record a hotkey" key monitor.
//!
//! The panel is a non-activating NSPanel: it floats above other apps and does not make
//! TinyDict the active app, so the app the user works in keeps the focus for the paste.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Mutex;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSEvent, NSEventMask, NSEventModifierFlags, NSPanel,
    NSScreen, NSWindowButton, NSWindowCollectionBehavior, NSWindowStyleMask,
    NSWindowTitleVisibility,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use wry::raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use wry::{WebView, WebViewBuilder};

/// Panel size in points; the settings view is bigger (see windows_ui.rs).
const WIDTH: f64 = 440.0;
const HEIGHT: f64 = 300.0;
const SETTINGS_WIDTH: f64 = 680.0;
const SETTINGS_HEIGHT: f64 = 580.0;

thread_local! {
    /// The panel, for `paste` (it must give the keyboard back first).
    static PANEL: RefCell<Option<Retained<NSPanel>>> = const { RefCell::new(None) };
}

/// Lets wry put the webview into the content view of our panel.
struct Parent(NonNull<c_void>);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(self.0));
        // The view lives as long as the Panel that owns this handle.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

pub struct Panel {
    panel: Retained<NSPanel>,
    webview: WebView,
    inbox: Rc<RefCell<Vec<String>>>,
}

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("the panel runs on the main thread")
}

impl Panel {
    pub fn new(html: &str) -> Result<Panel, String> {
        let mtm = main_thread();
        let panel = create_panel(mtm)?;
        let view = panel.contentView().ok_or("the panel has no content view")?;
        let view_ptr = NonNull::from(&*view).cast::<c_void>();
        let inbox = Rc::new(RefCell::new(Vec::new()));
        let sink = inbox.clone();
        let target = panel.clone();
        let webview = WebViewBuilder::new()
            .with_html(html)
            .with_focused(false)
            .with_ipc_handler(move |request| {
                let message = request.body();
                if message == "drag" {
                    // shortcut: drags with the current mouse event; if the page message comes
                    // after the button is up, nothing moves.
                    let app = NSApplication::sharedApplication(main_thread());
                    if let Some(event) = app.currentEvent() {
                        target.performWindowDragWithEvent(&event);
                    }
                } else if message == "view:settings" {
                    resize(&target, SETTINGS_WIDTH, SETTINGS_HEIGHT);
                } else if message == "view:main" {
                    resize(&target, WIDTH, HEIGHT);
                } else {
                    sink.borrow_mut().push(message.clone());
                }
            })
            .build(&Parent(view_ptr))
            .map_err(|e| format!("cannot start the panel (WKWebView): {e}"))?;
        PANEL.with(|p| *p.borrow_mut() = Some(panel.clone()));
        Ok(Panel {
            panel,
            webview,
            inbox,
        })
    }

    pub fn show(&self) {
        self.panel.orderFrontRegardless();
    }

    pub fn hide(&self) {
        self.panel.orderOut(None);
    }

    pub fn toggle(&self) {
        if self.panel.isVisible() {
            self.hide();
        } else {
            self.show();
        }
    }

    pub fn render(&self, state_json: &str) {
        let _ = self
            .webview
            .evaluate_script(&format!("window.render&&render({state_json})"));
    }

    pub fn show_settings(&self) {
        let _ = self
            .webview
            .evaluate_script("window.showSettings&&showSettings()");
        self.show();
    }

    pub fn commands(&self) -> Vec<String> {
        std::mem::take(&mut *self.inbox.borrow_mut())
    }

    /// Not needed on macOS: the panel never makes TinyDict the active app.
    pub fn track_focus(&self) {}
}

fn create_panel(mtm: MainThreadMarker) -> Result<Retained<NSPanel>, String> {
    let screen = NSScreen::mainScreen(mtm).ok_or("no screen found")?;
    let area = screen.visibleFrame();
    // Bottom right of the screen, above the Dock (macOS counts y from the bottom).
    let rect = NSRect::new(
        NSPoint::new(
            area.origin.x + area.size.width - WIDTH - 20.0,
            area.origin.y + 20.0,
        ),
        NSSize::new(WIDTH, HEIGHT),
    );
    // Titled (so it can take keys for the shortcut recorder and Esc), with the title bar
    // hidden under the page; non-activating, so the other app stays active.
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::FullSizeContentView
        | NSWindowStyleMask::NonactivatingPanel;
    let panel = unsafe {
        NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect,
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setFloatingPanel(true);
    panel.setHidesOnDeactivate(false);
    panel.setTitlebarAppearsTransparent(true);
    panel.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    for button in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(b) = panel.standardWindowButton(button) {
            b.setHidden(true);
        }
    }
    // On every desktop, also over full-screen apps.
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    Ok(panel)
}

/// New size in points; the bottom right corner stays, and the panel stays on the screen.
fn resize(panel: &NSPanel, width: f64, height: f64) {
    let now = panel.frame();
    let Some(area) = panel.screen().map(|s| s.visibleFrame()) else {
        return;
    };
    let width = width.min(area.size.width);
    let height = height.min(area.size.height);
    let x = (now.origin.x + now.size.width - width).max(area.origin.x);
    // The bottom edge stays; the top must stay below the menu bar.
    let y = now
        .origin
        .y
        .min(area.origin.y + area.size.height - height)
        .max(area.origin.y);
    panel.setFrame_display(
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)),
        true,
    );
}

/// Gives the keyboard back to the app the user works in, before a paste: a click into the
/// panel makes it the key window, and then Cmd+V would go to the panel.
pub(crate) fn release_keyboard() {
    PANEL.with(|p| {
        if let Some(panel) = p.borrow().as_ref()
            && panel.isKeyWindow()
        {
            panel.orderOut(None);
            panel.orderFrontRegardless();
        }
    });
}

/// What the recorder records: 0 a global hotkey, 1 the keys pressed after a paste,
/// 2 the cancel key (see windows_ui.rs).
static MODE: Mutex<u8> = Mutex::new(0);
static RECORDED: Mutex<Option<Option<String>>> = Mutex::new(None);

thread_local! {
    /// The key monitor while a new hotkey is recorded.
    static MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// Starts to record the next key combination; the result comes from `recorded_hotkey`.
/// The panel has the keyboard then (the user just clicked its key button), so a local
/// monitor sees the keys; no Input Monitoring permission is needed.
pub fn record_hotkey(key: &str) -> Result<(), String> {
    *MODE.lock().unwrap_or_else(|e| e.into_inner()) = match key {
        "press_keys" => 1,
        "cancel_hotkey" => 2,
        _ => 0,
    };
    if MONITOR.with(|m| m.borrow().is_some()) {
        return Ok(());
    }
    let block = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        let event_ref = unsafe { event.as_ref() };
        match key_name(event_ref) {
            Some(result) => {
                *RECORDED.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                stop_monitor();
                // Swallow the key, so the page does not see it.
                std::ptr::null_mut()
            }
            None => event.as_ptr(),
        }
    });
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block)
    }
    .ok_or("cannot start the hotkey recorder")?;
    MONITOR.with(|m| *m.borrow_mut() = Some(monitor));
    Ok(())
}

/// `Some(Some(name))` for a key, `Some(None)` for Esc (cancel), `None` for a key the
/// recorder does not take (it waits for the next one).
fn key_name(event: &NSEvent) -> Option<Option<String>> {
    let vk = tinydict_core::settings::vk_from_mac(event.keyCode())?;
    let mode = *MODE.lock().unwrap_or_else(|e| e.into_inner());
    if vk == 0x1B && mode != 2 {
        return Some(None);
    }
    let flags = event.modifierFlags();
    let name = match mode {
        1 => tinydict_core::settings::press_from_vk,
        2 => tinydict_core::settings::cancel_from_vk,
        _ => tinydict_core::settings::hotkey_from_vk,
    };
    name(
        vk,
        flags.contains(NSEventModifierFlags::Control),
        flags.contains(NSEventModifierFlags::Shift),
        flags.contains(NSEventModifierFlags::Option),
        flags.contains(NSEventModifierFlags::Command),
    )
    .map(Some)
}

fn stop_monitor() {
    MONITOR.with(|m| {
        if let Some(monitor) = m.borrow_mut().take() {
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
    });
}

pub fn recorded_hotkey() -> Option<Option<String>> {
    RECORDED.lock().unwrap_or_else(|e| e.into_inner()).take()
}
