//! The windows UI: the small dictation panel and the "record a hotkey" keyboard hook.
//!
//! The panel never takes the focus (WS_EX_NOACTIVATE), so the text is pasted into the app
//! the user works in, and its buttons still work with a click.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, GetSysColor, GetSysColorBrush, HBRUSH, HDC, HFONT, SetBkColor,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, HC_ACTION, IDC_ARROW, KBDLLHOOKSTRUCT,
    LoadCursorW, RegisterClassW, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE, SendMessageW,
    SetWindowTextW, SetWindowsHookExW, ShowWindow, SystemParametersInfoW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC, WM_KEYDOWN, WM_SETFONT, WM_SYSKEYDOWN,
    WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_RTLREADING,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
};

use super::PanelClick;

// Edit and button styles (winuser.h), as plain numbers so their types fit the style mask.
const ES_RIGHT: u32 = 0x0002;
const ES_MULTILINE: u32 = 0x0004;
const ES_READONLY: u32 = 0x0800;
const BS_PUSHBUTTON: u32 = 0x0000;
const COLOR_WINDOW: i32 = 5;

const ID_STOP: usize = 1;
const ID_COPY: usize = 2;
const ID_CLOSE: usize = 3;

/// Panel size at 96 DPI; `scale` makes it bigger on high DPI screens.
const WIDTH: i32 = 480;
const HEIGHT: i32 = 240;

/// Pixels at 96 DPI to pixels at the system DPI (the process is DPI aware, see `run_loop`).
fn scale(px: i32) -> i32 {
    let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
    px * dpi / 96
}

/// Segoe UI (it has Persian letters) at `points`; 5 is CLEARTYPE_QUALITY.
fn font(points: i32) -> HFONT {
    let face = wide("Segoe UI");
    let height = -scale(points * 96 / 72);
    unsafe { CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) }
}

/// Button clicks, written by the window procedure and read by `Panel::clicks`.
static CLICKS: Mutex<Vec<PanelClick>> = Mutex::new(Vec::new());

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub struct Panel {
    window: HWND,
    status: HWND,
    /// Two text boxes: right-to-left for Persian, left-to-right for English. One is shown.
    text_rtl: HWND,
    text_ltr: HWND,
}

impl Panel {
    pub fn new() -> Result<Panel, String> {
        unsafe {
            let instance = GetModuleHandleW(null_mut());
            let class = wide("tinydict-panel");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(panel_proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_WINDOW + 1) as usize as HBRUSH,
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
                area.right - width - scale(24),
                area.bottom - height - scale(24),
            );
            let title = wide("tinydict");
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_CAPTION | WS_SYSMENU,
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
            let child =
                |class: &str, style: u32, ex: u32, id: usize, rect: (i32, i32, i32, i32)| {
                    let class = wide(class);
                    let empty = wide("");
                    CreateWindowExW(
                        ex,
                        class.as_ptr(),
                        empty.as_ptr(),
                        WS_CHILD | style,
                        scale(rect.0),
                        scale(rect.1),
                        scale(rect.2),
                        scale(rect.3),
                        window,
                        id as *mut c_void,
                        instance,
                        null_mut(),
                    )
                };
            let w = WIDTH - 36;
            let status = child("STATIC", WS_VISIBLE, 0, 0, (12, 8, w, 20));
            let text_style = WS_BORDER | WS_VSCROLL | ES_MULTILINE | ES_READONLY;
            let text_rtl = child(
                "EDIT",
                text_style | ES_RIGHT,
                WS_EX_RTLREADING,
                0,
                (12, 32, w, 120),
            );
            let text_ltr = child("EDIT", text_style | WS_VISIBLE, 0, 0, (12, 32, w, 120));
            let buttons = [(ID_STOP, "Stop"), (ID_COPY, "Copy"), (ID_CLOSE, "Close")];
            let ui_font = font(10);
            for (i, (id, label)) in buttons.into_iter().enumerate() {
                let button = child(
                    "BUTTON",
                    WS_VISIBLE | BS_PUSHBUTTON,
                    0,
                    id,
                    (12 + i as i32 * 110, 162, 100, 30),
                );
                SetWindowTextW(button, wide(label).as_ptr());
                SendMessageW(button, WM_SETFONT, ui_font as WPARAM, 0);
            }
            SendMessageW(status, WM_SETFONT, ui_font as WPARAM, 0);
            let text_font = font(13);
            for text in [text_rtl, text_ltr] {
                SendMessageW(text, WM_SETFONT, text_font as WPARAM, 0);
            }
            Ok(Panel {
                window,
                status,
                text_rtl,
                text_ltr,
            })
        }
    }

    pub fn show(&self) {
        unsafe { ShowWindow(self.window, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(&self) {
        unsafe { ShowWindow(self.window, SW_HIDE) };
    }

    pub fn set_status(&self, text: &str) {
        unsafe { SetWindowTextW(self.status, wide(text).as_ptr()) };
    }

    pub fn set_text(&self, text: &str) {
        let persian = text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
        let (shown, hidden) = if persian {
            (self.text_rtl, self.text_ltr)
        } else {
            (self.text_ltr, self.text_rtl)
        };
        // The edit control needs Windows line ends.
        let text = text.replace('\n', "\r\n");
        unsafe {
            SetWindowTextW(shown, wide(&text).as_ptr());
            ShowWindow(shown, SW_SHOWNOACTIVATE);
            ShowWindow(hidden, SW_HIDE);
        }
    }

    /// The button clicks since the last call.
    pub fn clicks(&self) -> Vec<PanelClick> {
        std::mem::take(&mut *CLICKS.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

unsafe extern "system" fn panel_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let click = match msg {
        WM_COMMAND => match wparam & 0xFFFF {
            ID_STOP => Some(PanelClick::Stop),
            ID_COPY => Some(PanelClick::Copy),
            ID_CLOSE => Some(PanelClick::Close),
            _ => None,
        },
        // The title bar X hides the panel; the window lives as long as the app.
        WM_CLOSE => Some(PanelClick::Close),
        // The status line and the read-only text boxes: white, like the panel.
        WM_CTLCOLORSTATIC => unsafe {
            SetBkColor(wparam as HDC, GetSysColor(COLOR_WINDOW));
            return GetSysColorBrush(COLOR_WINDOW) as LRESULT;
        },
        _ => None,
    };
    match click {
        Some(click) => {
            CLICKS.lock().unwrap_or_else(|e| e.into_inner()).push(click);
            0
        }
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The keyboard hook while a new hotkey is recorded; null when none runs.
static HOOK: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// `Some(Some(name))` for a recorded hotkey, `Some(None)` when Esc cancelled.
static RECORDED: Mutex<Option<Option<String>>> = Mutex::new(None);

/// Starts to record the next key combination. The result comes from `recorded_hotkey`.
/// The hook runs on this thread, so the message loop must run (it does in `run_loop`).
pub fn record_hotkey() -> Result<(), String> {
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
        let result = if vk == VK_ESCAPE {
            Some(None)
        } else {
            tinydict_core::settings::hotkey_from_vk(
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
