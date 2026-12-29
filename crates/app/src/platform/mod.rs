//! OS layer. Each platform file defines the same free functions:
//!
//! - `run_loop(tick: impl FnMut() -> bool + 'static) -> !`: runs the OS event loop and calls
//!   `tick` about every 15 ms; `tick` returns `false` to quit.
//! - `Mic::start() -> Result<Mic, String>`, `Mic::stop(self) -> Vec<f32>`,
//!   `Mic::snapshot(&self) -> Vec<f32>` (audio so far), `Mic::since(&self, start)` and
//!   `Mic::len(&self)`: 16 kHz mono.
//! - `Panel`: the small window (an HTML page, `panel.html`) with the status, the text, the
//!   buttons and the settings. `Panel::new(html)`, `show`, `hide`, `toggle`, `render(json)`,
//!   `show_settings`, `commands() -> Vec<String>` (see `tinydict_core::ui::Command`) and
//!   `track_focus`.
//! - `record_hotkey(key)` and `recorded_hotkey()`: record the next key combination for the
//!   setting `key` (`press_keys` and `cancel_hotkey` also take Enter or a key alone).
//! - `paste(text, keep_clipboard, press) -> Result<(), String>`: clipboard, Cmd/Ctrl+V, the keys
//!   `press` (virtual-key codes), then the old text back unless `keep_clipboard`.
//! - `models_dir() -> PathBuf`, `config_file() -> PathBuf`.
//! - `set_autostart(on: bool) -> Result<(), String>`.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(target_os = "macos")]
mod macos_ui;
#[cfg(target_os = "macos")]
pub use macos_ui::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
#[cfg(windows)]
mod windows_ui;
#[cfg(windows)]
pub use windows_ui::*;

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("tinydict runs only on macOS and Windows");
