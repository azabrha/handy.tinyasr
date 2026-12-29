//! OS layer. Each platform file defines the same free functions:
//!
//! - `run_loop(tick: impl FnMut() -> bool + 'static) -> !`: runs the OS event loop and calls
//!   `tick` about every 15 ms; `tick` returns `false` to quit.
//! - `Mic::start() -> Result<Mic, String>`, `Mic::stop(self) -> Vec<f32>`,
//!   `Mic::snapshot(&self) -> Vec<f32>` (audio so far), `Mic::since(&self, start)` and
//!   `Mic::len(&self)`: 16 kHz mono.
//! - `Panel`: the small window with the status, the text and the Stop, Copy, Close buttons.
//! - `record_hotkey()` and `recorded_hotkey()`: record the next key combination.
//! - `paste(text: &str) -> Result<(), String>`: clipboard, Cmd/Ctrl+V, then the old text back.
//! - `models_dir() -> PathBuf`, `config_file() -> PathBuf`.
//! - `set_autostart(on: bool) -> Result<(), String>`.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
#[cfg(windows)]
mod windows_ui;
#[cfg(windows)]
pub use windows_ui::*;

/// A click on a panel button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelClick {
    Stop,
    Copy,
    Close,
}

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("tinydict runs only on macOS and Windows");
