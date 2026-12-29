//! The macOS layer: AppKit event loop, cpal microphone, Cmd+V paste, LaunchAgent autostart.
//! The panel and the hotkey recorder are in macos_ui.rs.

use block2::RcBlock;
use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSTimer};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tinydict_core::audio::{i16_to_f32, to_mono_16k};

const LAUNCH_AGENT: &str = "Library/LaunchAgents/com.azabrha.tinydict.plist";
/// `kVK_ANSI_V`: the physical V key, so the paste works with any keyboard layout.
const KEY_V: u16 = 9;
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    /// True when the user allowed this app in Privacy & Security > Accessibility (posting
    /// keys to other apps needs it). With the prompt option, macOS also adds the app to that
    /// list (switched off) and shows its own dialog with a button to the settings page.
    fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
}

/// Asks macOS for the Accessibility permission if it is missing; true when the app has it.
fn accessibility_allowed() -> bool {
    // `kAXTrustedCheckOptionPrompt`; an NSDictionary is a CFDictionary (toll-free bridged).
    let key = NSString::from_str("AXTrustedCheckOptionPrompt");
    let yes = NSNumber::new_bool(true);
    let options = NSDictionary::from_slices(&[&*key], &[&*yes]);
    unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) }
}

pub fn run_loop(tick: impl FnMut() -> bool + 'static) -> ! {
    let mtm = MainThreadMarker::new().expect("run_loop must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    // A menu bar app: no Dock icon and no main menu.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let tick = RefCell::new(tick);
    let block = RcBlock::new(move |_: NonNull<NSTimer>| {
        if !(tick.borrow_mut())() {
            std::process::exit(0);
        }
    });
    // shortcut: the timer runs in the default run loop mode only, so it pauses while the
    // tray menu is open; key events wait in their channel until the menu closes.
    let _timer =
        unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.015, true, &block) };
    app.run();
    std::process::exit(0)
}

pub struct Mic {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    channels: u16,
    rate: u32,
}

impl Mic {
    pub fn start() -> Result<Mic, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("no microphone found")?;
        let config = device.default_input_config().map_err(|e| e.to_string())?;
        let (channels, rate) = (config.channels(), config.sample_rate());
        let samples = Arc::new(Mutex::new(Vec::new()));
        let buf = samples.clone();
        let on_error = |e: cpal::Error| eprintln!("tinydict: microphone: {e}");
        let stream = match config.sample_format() {
            SampleFormat::F32 => device.build_input_stream(
                config.into(),
                move |data: &[f32], _: &_| lock(&buf).extend_from_slice(data),
                on_error,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                config.into(),
                move |data: &[i16], _: &_| lock(&buf).extend(i16_to_f32(data)),
                on_error,
                None,
            ),
            other => return Err(format!("unsupported microphone sample format: {other:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Mic {
            stream,
            samples,
            channels,
            rate,
        })
    }

    pub fn stop(self) -> Vec<f32> {
        drop(self.stream);
        let samples = std::mem::take(&mut *lock(&self.samples));
        to_mono_16k(&samples, self.channels, self.rate)
    }

    pub fn snapshot(&self) -> Vec<f32> {
        let samples = lock(&self.samples).clone();
        to_mono_16k(&samples, self.channels, self.rate)
    }

    // shortcut: resamples the whole recording for each call; fine while macOS is paused.
    pub fn since(&self, start: usize) -> Vec<f32> {
        self.snapshot().get(start..).unwrap_or_default().to_vec()
    }

    pub fn len(&self) -> usize {
        let frames = lock(&self.samples).len() / self.channels.max(1) as usize;
        frames * 16_000 / self.rate.max(1) as usize
    }
}

fn lock(samples: &Mutex<Vec<f32>>) -> std::sync::MutexGuard<'_, Vec<f32>> {
    samples.lock().unwrap_or_else(|e| e.into_inner())
}

/// Presses and releases the key `code` (a macOS key code) with the modifiers `flags`.
fn post_key(code: u16, flags: CGEventFlags) -> Result<(), String> {
    for down in [true, false] {
        let event =
            CGEvent::new_keyboard_event(None, code, down).ok_or("cannot create a key event")?;
        CGEvent::set_flags(Some(&*event), flags);
        // The session tap: macOS 27.3 drops synthetic keys posted to the HID tap.
        CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&*event));
    }
    Ok(())
}

/// The keys of `vks_from_keys` (Windows codes: the modifiers, then the key) as a macOS key
/// code and its modifier flags.
fn mac_keys(press: &[u16]) -> Result<(u16, CGEventFlags), String> {
    let (key, modifiers) = press.split_last().ok_or("no keys to press")?;
    let mut flags = CGEventFlags::empty();
    for vk in modifiers {
        flags |= match vk {
            0x11 => CGEventFlags::MaskControl,
            0x10 => CGEventFlags::MaskShift,
            0x12 => CGEventFlags::MaskAlternate,
            _ => CGEventFlags::MaskCommand,
        };
    }
    let code = tinydict_core::settings::mac_from_vk(*key)
        .ok_or_else(|| format!("no Mac key for the key code {key:#x}"))?;
    Ok((code, flags))
}

/// See the Windows `paste`.
pub fn paste(text: &str, keep_clipboard: bool, press: &[u16]) -> Result<(), String> {
    if !accessibility_allowed() {
        return Err(
            "turn on TinyDict in System Settings > Privacy & Security > \
                    Accessibility (add it with + if it is not in the list), then try again"
                .into(),
        );
    }
    super::macos_ui::release_keyboard();
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let old = clipboard.get_text().ok();
    clipboard.set_text(text).map_err(|e| e.to_string())?;
    post_key(KEY_V, CGEventFlags::MaskCommand).map_err(|e| format!("Cmd+V: {e}"))?;
    if !press.is_empty() {
        // The app needs a moment to insert the text before the next key (Enter sends it).
        std::thread::sleep(Duration::from_millis(100));
        let (code, flags) = mac_keys(press)?;
        post_key(code, flags).map_err(|e| format!("the paste worked, the keys did not: {e}"))?;
    }
    // The target app reads the clipboard after it gets the key; give it time first.
    std::thread::sleep(Duration::from_millis(200));
    // Restore only if the clipboard still holds our text, so a newer copy is kept.
    if let Some(old) = old
        && !keep_clipboard
        && clipboard.get_text().ok().as_deref() == Some(text)
    {
        let _ = clipboard.set_text(old);
    }
    Ok(())
}

/// `TinyDict.app/Contents/Resources/models`, found from `Contents/MacOS/tinydict`.
pub fn models_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let contents = exe.parent().and_then(Path::parent).unwrap_or(Path::new(""));
    contents.join("Resources/models")
}

pub fn config_file() -> PathBuf {
    home().join("Library/Application Support/tinydict/settings.txt")
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let path = home().join(LAUNCH_AGENT);
    if !on {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.azabrha.tinydict</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, plist).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}
