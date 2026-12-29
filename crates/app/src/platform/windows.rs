//! The windows layer: message loop, waveIn capture, clipboard paste, paths and autostart.
#![allow(dead_code)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE,
    waveInAddBuffer, waveInClose, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart,
    waveInUnprepareHeader,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_SYSTEM_AWARE, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_KEYBOARD, KEYEVENTF_KEYUP, SendInput, VK_CONTROL, VK_LWIN,
    VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SetTimer, TranslateMessage, WM_TIMER,
    WaitMessage,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

pub fn run_loop(mut tick: impl FnMut() -> bool + 'static) -> ! {
    unsafe {
        // Sharp text on high DPI screens: the panel scales its own sizes (`windows_ui::scale`).
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        // A thread timer (no window): its WM_TIMER comes with a null hwnd.
        SetTimer(null_mut(), 0, 15, None);
        let mut msg = MSG::default();
        loop {
            WaitMessage();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_TIMER && msg.hwnd.is_null() {
                    if !tick() {
                        std::process::exit(0);
                    }
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

const RATE: u32 = 16_000;
const BUFFERS: usize = 4;
/// 100 ms per buffer.
const BUFFER_SAMPLES: usize = 1_600;

pub struct Mic {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
    samples: Arc<Mutex<Vec<i16>>>,
}

impl Mic {
    pub fn start() -> Result<Mic, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let flag = stop.clone();
        let samples = Arc::new(Mutex::new(Vec::new()));
        let out = samples.clone();
        let thread = thread::spawn(move || capture(&flag, &tx, &out));
        match rx.recv() {
            Ok(Ok(())) => Ok(Mic {
                stop,
                thread,
                samples,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the microphone thread stopped before it started".into()),
        }
    }

    pub fn stop(self) -> Vec<f32> {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
        tinydict_core::audio::i16_to_f32(&lock(&self.samples))
    }

    /// The audio recorded so far, for the live text. The recording goes on.
    pub fn snapshot(&self) -> Vec<f32> {
        self.since(0)
    }

    /// The audio from sample `start` on (16 kHz).
    pub fn since(&self, start: usize) -> Vec<f32> {
        let samples = lock(&self.samples);
        tinydict_core::audio::i16_to_f32(samples.get(start..).unwrap_or_default())
    }

    /// The number of samples recorded so far (16 kHz).
    pub fn len(&self) -> usize {
        lock(&self.samples).len()
    }
}

fn lock(samples: &Mutex<Vec<i16>>) -> MutexGuard<'_, Vec<i16>> {
    samples.lock().unwrap_or_else(|e| e.into_inner())
}

/// Opens the default input as 16 kHz mono 16-bit (Windows converts the rate) and polls the
/// buffers for `WHDR_DONE` until `stop` is set. The handle never leaves this thread.
fn capture(stop: &AtomicBool, started: &mpsc::Sender<Result<(), String>>, out: &Mutex<Vec<i16>>) {
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let header_size = size_of::<WAVEHDR>() as u32;
    unsafe {
        let mut wave: HWAVEIN = null_mut();
        let r = waveInOpen(&mut wave, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL);
        if r != 0 {
            let _ = started.send(Err(format!("cannot open the microphone (error {r})")));
            return;
        }
        // Heap memory, so the pointers the driver holds stay valid until the close.
        let mut data = vec![0i16; BUFFERS * BUFFER_SAMPLES];
        let mut headers: Box<[WAVEHDR]> = (0..BUFFERS).map(|_| WAVEHDR::default()).collect();
        let base = data.as_mut_ptr();
        let hdr = headers.as_mut_ptr();
        for i in 0..BUFFERS {
            let h = hdr.add(i);
            (*h).lpData = base.add(i * BUFFER_SAMPLES).cast();
            (*h).dwBufferLength = (BUFFER_SAMPLES * 2) as u32;
            waveInPrepareHeader(wave, h, header_size);
            waveInAddBuffer(wave, h, header_size);
        }
        let r = waveInStart(wave);
        if r != 0 {
            waveInReset(wave);
            for i in 0..BUFFERS {
                waveInUnprepareHeader(wave, hdr.add(i), header_size);
            }
            waveInClose(wave);
            let _ = started.send(Err(format!("cannot start the microphone (error {r})")));
            return;
        }
        let _ = started.send(Ok(()));

        // The driver fills the buffers in queue order, so read them in the same order.
        let mut next = 0;
        let take = |i: usize, requeue: bool| -> bool {
            let h = hdr.add(i);
            // WAVEHDR is packed, so no reference to its fields; the driver sets the flag.
            if (&raw const (*h).dwFlags).read_unaligned() & WHDR_DONE == 0 {
                return false;
            }
            let n = (*h).dwBytesRecorded as usize / 2;
            lock(out).extend_from_slice(std::slice::from_raw_parts((*h).lpData as *const i16, n));
            if requeue {
                (*h).dwFlags &= !WHDR_DONE;
                (*h).dwBytesRecorded = 0;
                waveInAddBuffer(wave, h, header_size);
            }
            true
        };
        while !stop.load(Ordering::Relaxed) {
            while take(next, true) {
                next = (next + 1) % BUFFERS;
            }
            thread::sleep(Duration::from_millis(10));
        }
        // Reset marks every queued buffer as done, with the part that was recorded.
        waveInReset(wave);
        for k in 0..BUFFERS {
            take((next + k) % BUFFERS, false);
        }
        for i in 0..BUFFERS {
            waveInUnprepareHeader(wave, hdr.add(i), header_size);
        }
        waveInClose(wave);
    }
}

fn clipboard_error(e: arboard::Error) -> String {
    format!("clipboard: {e}")
}

/// Pastes `text` into the app the user works in, then presses `press` (virtual-key codes:
/// modifiers first, the key last; empty for none). The clipboard gets its old text back
/// unless `keep_clipboard` is true.
pub fn paste(text: &str, keep_clipboard: bool, press: &[u16]) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(clipboard_error)?;
    // shortcut: only text is restored; an image on the clipboard is lost.
    let old = clipboard.get_text().ok();
    clipboard.set_text(text).map_err(clipboard_error)?;
    // A modifier that is still held (for example Shift from the hotkey) would turn Ctrl+V
    // into another shortcut, so wait until all are up (at most 2 s).
    let held = || {
        [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
            .iter()
            .any(|&vk| unsafe { GetAsyncKeyState(vk as i32) } < 0)
    };
    for _ in 0..200 {
        if !held() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    // A click on the panel can take the focus; give it back to the app the user works in.
    let target = super::windows_ui::TARGET.load(Ordering::Relaxed);
    if !target.is_null() && unsafe { GetForegroundWindow() } != target {
        unsafe { SetForegroundWindow(target) };
        thread::sleep(Duration::from_millis(100));
    }
    let key = |vk, flags| {
        let mut input = INPUT {
            r#type: INPUT_KEYBOARD,
            ..Default::default()
        };
        input.Anonymous.ki.wVk = vk;
        input.Anonymous.ki.dwFlags = flags;
        input
    };
    let send = |inputs: &[INPUT]| {
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
        sent as usize == inputs.len()
    };
    let pasted = send(&[
        key(VK_CONTROL, 0),
        key(VK_V, 0),
        key(VK_V, KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ]);
    let mut pressed = true;
    if pasted && !press.is_empty() {
        // Some apps paste a moment after Ctrl+V; a key that comes first (Enter) would send
        // an empty message.
        thread::sleep(Duration::from_millis(100));
        // All keys down in order, then up in the reverse order.
        let inputs: Vec<INPUT> = press
            .iter()
            .map(|&vk| key(vk, 0))
            .chain(press.iter().rev().map(|&vk| key(vk, KEYEVENTF_KEYUP)))
            .collect();
        pressed = send(&inputs);
    }
    // The target app reads the clipboard after it gets the keys, so wait before the restore.
    thread::sleep(Duration::from_millis(200));
    if let (Some(old), false) = (old, keep_clipboard) {
        let _ = clipboard.set_text(old);
    }
    if !pasted {
        return Err("cannot send Ctrl+V (SendInput was blocked); the text is not pasted".into());
    }
    if !pressed {
        return Err("the text is pasted, but the keys after it could not be sent".into());
    }
    Ok(())
}

pub fn models_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("models")))
        .unwrap_or_else(|| PathBuf::from("models"))
}

pub fn config_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("tinydict")
        .join("settings.txt")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide("tinydict");
    let r = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let quote = b'"' as u16;
        let mut cmd = vec![quote];
        cmd.extend(exe.as_os_str().encode_wide());
        cmd.extend([quote, 0]);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                cmd.as_ptr() as *const c_void,
                (cmd.len() * 2) as u32,
            )
        }
    } else {
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        if r == ERROR_FILE_NOT_FOUND { 0 } else { r }
    };
    if r != 0 {
        return Err(format!(
            "cannot change the autostart registry value (error {r})"
        ));
    }
    Ok(())
}
