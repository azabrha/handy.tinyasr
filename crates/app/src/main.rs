//! tinydict: hold the hotkey, speak, release; the text is pasted into the focused app.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod platform;
mod tray;

use global_hotkey::hotkey::{CMD_OR_CTRL, Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use tinydict_core::engine::{Engine, LangChoice};
use tinydict_core::flow::{Action, Event, Flow};
use tinydict_core::history::History;
use tinydict_core::settings::{Hotkey, Settings};
use tray::{Click, Tray};
use tray_icon::menu::MenuEvent;

type Job = (Vec<f32>, LangChoice);
type Done = Result<String, String>;

fn main() {
    let mut app: Option<App> = None;
    // The tray and hotkeys are made on the first tick, when the OS event loop already runs.
    platform::run_loop(move || match app.as_mut() {
        Some(app) => app.tick(),
        None => match App::new() {
            Ok(new) => {
                app = Some(new);
                true
            }
            Err(e) => {
                eprintln!("tinydict: {e}");
                false
            }
        },
    })
}

struct App {
    tray: Tray,
    hotkeys: GlobalHotKeyManager,
    hotkey: HotKey,
    settings: Settings,
    config: PathBuf,
    history: History,
    flow: Flow,
    mic: Option<platform::Mic>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl App {
    fn new() -> Result<App, String> {
        let config = platform::config_file();
        let settings = Settings::load(&config);
        // Rewrites a missing or broken file with valid values.
        save(&settings, &config);
        let tray = Tray::new(&settings)?;
        let hotkeys = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        let hotkey = to_hotkey(settings.hotkey);
        if let Err(e) = hotkeys.register(hotkey) {
            eprintln!("tinydict: cannot register the hotkey: {e}");
        }
        let (jobs, job_rx) = channel();
        let (done_tx, done) = channel();
        std::thread::spawn(move || worker(job_rx, done_tx));
        Ok(App {
            tray,
            hotkeys,
            hotkey,
            settings,
            config,
            history: History::default(),
            flow: Flow::default(),
            mic: None,
            jobs,
            done,
        })
    }

    /// Handles all waiting key, engine and menu events. Returns `false` to quit.
    fn tick(&mut self) -> bool {
        while let Ok(e) = GlobalHotKeyEvent::receiver().try_recv() {
            if e.id == self.hotkey.id() {
                self.on_key(e.state);
            }
        }
        while let Ok(result) = self.done.try_recv() {
            self.flow.on(Event::Done);
            match result {
                Ok(text) if !text.is_empty() => {
                    if let Err(e) = platform::paste(&text) {
                        eprintln!("tinydict: paste failed: {e}");
                    }
                    self.history.push(text);
                    self.tray.set_recent(self.history.items());
                }
                Ok(_) => {}
                Err(e) => eprintln!("tinydict: transcription failed: {e}"),
            }
        }
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            match self.tray.click(&e.id) {
                Some(Click::Quit) => return false,
                Some(click) => self.on_click(click),
                None => {}
            }
        }
        true
    }

    fn on_key(&mut self, state: HotKeyState) {
        match state {
            HotKeyState::Pressed => {
                if self.flow.on(Event::KeyDown) == Action::StartRecording {
                    match platform::Mic::start() {
                        Ok(mic) => self.mic = Some(mic),
                        Err(e) => eprintln!("tinydict: cannot start the microphone: {e}"),
                    }
                }
            }
            HotKeyState::Released => {
                let audio = self.mic.take().map(platform::Mic::stop).unwrap_or_default();
                let samples = audio.len();
                if self.flow.on(Event::KeyUp { samples }) == Action::StopAndTranscribe {
                    // The worker lives as long as the app, so the send fails only after a panic.
                    if self.jobs.send((audio, self.settings.lang)).is_err() {
                        eprintln!("tinydict: the engine thread stopped");
                        self.flow.on(Event::Done);
                    }
                }
            }
        }
    }

    fn on_click(&mut self, click: Click) {
        match click {
            Click::Lang(lang) => self.settings.lang = lang,
            Click::Hotkey(choice) => {
                let new = to_hotkey(choice);
                let _ = self.hotkeys.unregister(self.hotkey);
                match self.hotkeys.register(new) {
                    Ok(()) => {
                        self.hotkey = new;
                        self.settings.hotkey = choice;
                    }
                    Err(e) => {
                        eprintln!("tinydict: cannot register the hotkey: {e}");
                        let _ = self.hotkeys.register(self.hotkey);
                    }
                }
            }
            Click::Autostart => {
                let on = !self.settings.autostart;
                match platform::set_autostart(on) {
                    Ok(()) => self.settings.autostart = on,
                    Err(e) => eprintln!("tinydict: cannot change start at login: {e}"),
                }
            }
            Click::Recent(i) => {
                if let Some(text) = self.history.items().get(i) {
                    let copied = arboard::Clipboard::new().and_then(|mut c| c.set_text(text));
                    if let Err(e) = copied {
                        eprintln!("tinydict: cannot copy to the clipboard: {e}");
                    }
                }
            }
            Click::Quit => {}
        }
        self.tray.show(&self.settings);
        save(&self.settings, &self.config);
    }
}

fn save(settings: &Settings, path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = settings.save(path) {
        eprintln!("tinydict: cannot save {}: {e}", path.display());
    }
}

/// On macOS, `CMD_OR_CTRL` is Cmd.
fn to_hotkey(h: Hotkey) -> HotKey {
    match h {
        Hotkey::CtrlShiftSpace => HotKey::new(Some(CMD_OR_CTRL | Modifiers::SHIFT), Code::Space),
        Hotkey::CtrlAltSpace => HotKey::new(Some(CMD_OR_CTRL | Modifiers::ALT), Code::Space),
        Hotkey::F9 => HotKey::new(None, Code::F9),
    }
}

/// Owns the engine; it loads the models on the first recording.
fn worker(jobs: Receiver<Job>, done: Sender<Done>) {
    let models = platform::models_dir();
    let mut engine: Option<Engine> = None;
    for (audio, lang) in jobs {
        let result = match engine.as_mut() {
            Some(e) => e.transcribe(&audio, lang),
            None => Engine::new(&models).and_then(|e| engine.insert(e).transcribe(&audio, lang)),
        };
        if done.send(result).is_err() {
            return;
        }
    }
}
