//! OS layer. Each platform file defines the same free functions:
//!
//! - `run_loop(tick: impl FnMut() -> bool + 'static) -> !`: runs the OS event loop and calls
//!   `tick` about every 15 ms; `tick` returns `false` to quit.
//! - `Mic::start() -> Result<Mic, String>` and `Mic::stop(self) -> Vec<f32>`: 16 kHz mono.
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

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("tinydict runs only on macOS and Windows");
