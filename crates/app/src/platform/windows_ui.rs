//! The windows UI: the dictation panel (an HTML page in WebView2) and the "record a hotkey"
//! keyboard hook.
//!
//! The panel is a small top-most window that does not take the focus when it appears. A click
//! into the page can activate it, so `track_focus` remembers the app the user works in and
//! `paste` gives that app the focus back before Ctrl+V.

use std::cell::RefCell;
use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, AtomicU8, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, GetForegroundWindow, GetWindowRect, HC_ACTION,
    HTCAPTION, IDC_ARROW, IsWindowVisible, KBDLLHOOKSTRUCT, LoadCursorW, RegisterClassW,
    SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW,
    SetWindowPos, SetWindowsHookExW, ShowWindow, SystemParametersInfoW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_NCLBUTTONDOWN, WM_SYSKEYDOWN, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use wry::raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use wry::{WebContext, WebView, WebViewBuilder};

/// Panel size at 96 DPI; `scale` makes it bigger on high DPI screens.
const WIDTH: i32 = 440;
const HEIGHT: i32 = 300;
/// The size while the page shows the settings: the longest category (Recording, about
/// 545 px) fits without a scroll bar, with room for wider fonts.
const SETTINGS_WIDTH: i32 = 680;
const SETTINGS_HEIGHT: i32 = 580;

/// The app the user works in: the last foreground window that is not the panel.
pub(crate) static TARGET: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Pixels at 96 DPI to pixels at the system DPI (the process is DPI aware, see `run_loop`).
fn scale(px: i32) -> i32 {
    let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
    px * dpi / 96
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Lets wry use our own window as the parent of the webview.
struct Parent(HWND);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let hwnd = NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(hwnd));
        // The window lives as long as the Panel that owns this handle.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

pub struct Panel {
    window: HWND,
    webview: WebView,
    _context: WebContext,
    /// Messages from the page, read by `commands`.
    inbox: Rc<RefCell<Vec<String>>>,
}

impl Panel {
    pub fn new(html: &str) -> Result<Panel, String> {
        let window = unsafe { create_window()? };
        // WebView2 keeps its cache here, not next to the program (that folder can be read-only).
        let data = std::env::var_os("LOCALAPPDATA")
            .map(|dir| PathBuf::from(dir).join("tinydict").join("webview"));
        let mut context = WebContext::new(data);
        let inbox = Rc::new(RefCell::new(Vec::new()));
        let sink = inbox.clone();
        let webview = WebViewBuilder::new_with_web_context(&mut context)
            .with_html(html)
            .with_focused(false)
            .with_ipc_handler(move |request| {
                let message = request.body();
                if message == "drag" {
                    // Must start while the mouse button is still down, so not in the next tick.
                    unsafe {
                        ReleaseCapture();
                        SendMessageW(window, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
                    }
                } else if message == "view:settings" {
                    unsafe { resize(window, SETTINGS_WIDTH, SETTINGS_HEIGHT) };
                } else if message == "view:main" {
                    unsafe { resize(window, WIDTH, HEIGHT) };
                } else {
                    sink.borrow_mut().push(message.clone());
                }
            })
            .build(&Parent(window))
            .map_err(|e| {
                format!(
                    "cannot start the panel (WebView2): {e}. Install the WebView2 Runtime from \
                     https://developer.microsoft.com/microsoft-edge/webview2/"
                )
            })?;
        Ok(Panel {
            window,
            webview,
            _context: context,
            inbox,
        })
    }

    pub fn show(&self) {
        unsafe { ShowWindow(self.window, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(&self) {
        unsafe { ShowWindow(self.window, SW_HIDE) };
    }

    /// Hides the panel when it shows, shows it when it is hidden (the panel hotkey).
    pub fn toggle(&self) {
        if unsafe { IsWindowVisible(self.window) } != 0 {
            self.hide();
        } else {
            self.show();
        }
    }

    /// Sends the state (a JSON object from `tinydict_core::ui::State`) to the page.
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

    /// The messages from the page since the last call.
    pub fn commands(&self) -> Vec<String> {
        std::mem::take(&mut *self.inbox.borrow_mut())
    }

    /// Remembers the foreground window when it is not the panel; call it often.
    pub fn track_focus(&self) {
        let window = unsafe { GetForegroundWindow() };
        if !window.is_null() && window != self.window {
            TARGET.store(window, Ordering::Relaxed);
        }
    }
}

unsafe fn create_window() -> Result<HWND, String> {
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let class = wide("tinydict-panel");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(format!(
                "cannot register the panel window class: {}",
                std::io::Error::last_os_error()
            ));
        }
        // Bottom right of the work area (the screen without the taskbar).
        let mut area: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        let (width, height) = (scale(WIDTH), scale(HEIGHT));
        let (x, y) = (
            area.right - width - scale(20),
            area.bottom - height - scale(20),
        );
        let title = wide("tinydict");
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if window.is_null() {
            return Err(format!(
                "cannot create the panel window: {}",
                std::io::Error::last_os_error()
            ));
        }
        // Rounded corners on Windows 11; Windows 10 ignores it.
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const round).cast(),
            size_of_val(&round) as u32,
        );
        Ok(window)
    }
}

/// Gives the window a new size (at 96 DPI) and keeps its bottom right corner where it is,
/// but never above or left of the work area, and never bigger than it (a small screen gets
/// a scroll bar instead). The webview follows the window size.
unsafe fn resize(window: HWND, width: i32, height: i32) {
    unsafe {
        let mut now: RECT = std::mem::zeroed();
        let mut area: RECT = std::mem::zeroed();
        GetWindowRect(window, &mut now);
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        let width = scale(width).min(area.right - area.left);
        let height = scale(height).min(area.bottom - area.top);
        let x = (now.right - width).max(area.left);
        let y = (now.bottom - height).max(area.top);
        SetWindowPos(
            window,
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// The keyboard hook while a new hotkey is recorded; null when none runs.
static HOOK: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// What the recorder records: 0 a global hotkey, 1 the keys pressed after a paste,
/// 2 the cancel key (Esc is then a key, not "stop recording").
static MODE: AtomicU8 = AtomicU8::new(0);
/// `Some(Some(name))` for a recorded hotkey, `Some(None)` when Esc cancelled.
static RECORDED: Mutex<Option<Option<String>>> = Mutex::new(None);

/// Starts to record the next key combination. The result comes from `recorded_hotkey`.
/// The hook runs on this thread, so the message loop must run (it does in `run_loop`).
/// `key` is the setting that gets the keys: `hotkey`, `panel_hotkey`, `cancel_hotkey` or
/// `press_keys`.
pub fn record_hotkey(key: &str) -> Result<(), String> {
    let mode = match key {
        "press_keys" => 1,
        "cancel_hotkey" => 2,
        _ => 0,
    };
    MODE.store(mode, Ordering::Relaxed);
    if !HOOK.load(Ordering::Relaxed).is_null() {
        return Ok(());
    }
    let hook = unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(record_proc),
            GetModuleHandleW(null_mut()),
            0,
        )
    };
    if hook.is_null() {
        return Err(format!(
            "cannot start the hotkey recorder: {}",
            std::io::Error::last_os_error()
        ));
    }
    HOOK.store(hook, Ordering::Relaxed);
    Ok(())
}

/// The result of `record_hotkey`, once.
pub fn recorded_hotkey() -> Option<Option<String>> {
    RECORDED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

unsafe extern "system" fn record_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key_down = wparam == WM_KEYDOWN as WPARAM || wparam == WM_SYSKEYDOWN as WPARAM;
    if code == HC_ACTION as i32 && key_down {
        let vk = unsafe { (*(lparam as *const KBDLLHOOKSTRUCT)).vkCode } as u16;
        let down = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } < 0;
        let mode = MODE.load(Ordering::Relaxed);
        let result = if vk == VK_ESCAPE && mode != 2 {
            Some(None)
        } else {
            let name = match mode {
                1 => tinydict_core::settings::press_from_vk,
                2 => tinydict_core::settings::cancel_from_vk,
                _ => tinydict_core::settings::hotkey_from_vk,
            };
            name(
                vk,
                down(VK_CONTROL),
                down(VK_SHIFT),
                down(VK_MENU),
                down(VK_LWIN) || down(VK_RWIN),
            )
            .map(Some)
        };
        if let Some(result) = result {
            *RECORDED.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
            unsafe { UnhookWindowsHookEx(HOOK.swap(null_mut(), Ordering::Relaxed)) };
            // Swallow the key, so it is not typed into the focused app.
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}
