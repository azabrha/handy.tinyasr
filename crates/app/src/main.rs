//! tinydict: press the hotkey, speak, press it again; the text is pasted into the focused app.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod platform;
mod tray;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use platform::{Panel, PanelClick};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tinydict_core::engine::{Engine, LangChoice};
use tinydict_core::flow::{Action, Event, Flow, MIN_SAMPLES};
use tinydict_core::history::History;
use tinydict_core::settings::{AfterStop, DEFAULT_HOTKEY, Settings};
use tinydict_core::silence::Silence;
use tray::{Click, Tray};
use tray_icon::menu::MenuEvent;

/// `partial` is true for the live text while the recording goes on.
struct Job {
    audio: Vec<f32>,
    lang: LangChoice,
    partial: bool,
}
struct Done {
    result: Result<String, String>,
    partial: bool,
}

/// How often the live text is updated while recording.
const LIVE_EVERY: Duration = Duration::from_secs(1);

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
                log(&e);
                false
            }
        },
    })
}

/// Writes a line to stderr and to tinydict.log next to the program.
fn log(msg: &str) {
    eprintln!("tinydict: {msg}");
    let path = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("tinydict.log")));
    let Some(path) = path else { return };
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[unix {time}] {msg}");
    }
}

struct App {
    tray: Tray,
    panel: Panel,
    hotkeys: GlobalHotKeyManager,
    hotkey: HotKey,
    settings: Settings,
    config: PathBuf,
    history: History,
    flow: Flow,
    mic: Option<platform::Mic>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// The text in the panel, for the Copy button.
    text: String,
    live_pending: bool,
    live_at: Instant,
    /// Silence at the end of the recording, for auto stop.
    silence: Silence,
    /// Samples already given to `silence`.
    silence_len: usize,
}

impl App {
    fn new() -> Result<App, String> {
        let config = platform::config_file();
        let mut settings = Settings::load(&config);
        let hotkey = match settings.hotkey.parse::<HotKey>() {
            Ok(h) => h,
            Err(e) => {
                log(&format!(
                    "bad hotkey {:?} ({e}), using {DEFAULT_HOTKEY}",
                    settings.hotkey
                ));
                settings.hotkey = DEFAULT_HOTKEY.to_string();
                DEFAULT_HOTKEY
                    .parse()
                    .map_err(|e| format!("bad default hotkey: {e}"))?
            }
        };
        // Rewrites a missing or broken file with valid values.
        save(&settings, &config);
        let tray = Tray::new(&settings)?;
        let panel = Panel::new()?;
        let hotkeys = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        let (jobs, job_rx) = channel();
        let (done_tx, done) = channel();
        std::thread::spawn(move || worker(job_rx, done_tx));
        let app = App {
            tray,
            panel,
            hotkeys,
            hotkey,
            settings,
            config,
            history: History::default(),
            flow: Flow::default(),
            mic: None,
            jobs,
            done,
            text: String::new(),
            live_pending: false,
            live_at: Instant::now(),
            silence: Silence::default(),
            silence_len: 0,
        };
        // The panel shows at start, so the user sees that the app runs and which key to press.
        match app.hotkeys.register(app.hotkey) {
            Ok(()) => app.status(&format!(
                "Ready. Press {} to start and again to stop.",
                app.settings.hotkey
            )),
            Err(e) => app.error(&format!(
                "cannot register the hotkey {}: {e}. Choose another one in the tray menu.",
                app.settings.hotkey
            )),
        }
        app.panel.show();
        Ok(app)
    }

    fn status(&self, text: &str) {
        self.panel.set_status(text);
    }

    fn error(&self, msg: &str) {
        log(msg);
        self.panel.set_status(&format!("Error: {msg}"));
        self.panel.show();
    }

    fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
        self.panel.set_text(text);
    }

    /// Handles all waiting key, engine, panel and menu events. Returns `false` to quit.
    fn tick(&mut self) -> bool {
        while let Ok(e) = GlobalHotKeyEvent::receiver().try_recv() {
            if e.id == self.hotkey.id() && matches!(e.state, HotKeyState::Pressed) {
                let samples = self.mic.as_ref().map_or(0, platform::Mic::len);
                self.on_flow(Event::Toggle { samples });
            }
        }
        match platform::recorded_hotkey() {
            Some(Some(name)) => self.set_hotkey(name),
            Some(None) => self.status("Hotkey not changed."),
            None => {}
        }
        while let Ok(done) = self.done.try_recv() {
            self.on_done(done);
        }
        self.live_text();
        self.auto_stop();
        for click in self.panel.clicks() {
            match click {
                PanelClick::Stop => {
                    let samples = self.mic.as_ref().map_or(0, platform::Mic::len);
                    self.on_flow(Event::Stop { samples });
                }
                PanelClick::Copy => copy(&self.text),
                PanelClick::Close => self.panel.hide(),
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

    fn on_flow(&mut self, event: Event) {
        match self.flow.on(event) {
            Action::StartRecording => match platform::Mic::start() {
                Ok(mic) => {
                    self.mic = Some(mic);
                    self.live_at = Instant::now();
                    self.silence = Silence::default();
                    self.silence_len = 0;
                    self.set_text("");
                    self.status(&format!(
                        "Recording... Press {} or Stop to finish.",
                        self.settings.hotkey
                    ));
                    self.panel.show();
                }
                Err(e) => {
                    // Back to Idle, so the next press tries again.
                    self.flow.on(Event::Stop { samples: 0 });
                    self.error(&format!("cannot start the microphone: {e}"));
                }
            },
            Action::StopAndTranscribe => {
                let audio = self.mic.take().map(platform::Mic::stop).unwrap_or_default();
                self.status("Transcribing...");
                let job = Job {
                    audio,
                    lang: self.settings.lang,
                    partial: false,
                };
                // The worker lives as long as the app, so the send fails only after a panic.
                if self.jobs.send(job).is_err() {
                    self.flow.on(Event::Done);
                    self.error("the engine thread stopped; restart tinydict");
                }
            }
            Action::DropRecording => {
                drop(self.mic.take().map(platform::Mic::stop));
                self.status("Too short, nothing to transcribe.");
            }
            Action::None => {}
        }
    }

    /// Sends the audio so far to the engine about once a second, one job at a time.
    fn live_text(&mut self) {
        let Some(mic) = self.mic.as_ref() else { return };
        if self.live_pending || self.live_at.elapsed() < LIVE_EVERY || mic.len() < MIN_SAMPLES {
            return;
        }
        // shortcut: each update transcribes the whole recording again, so updates get slower
        // in long recordings; move to tinyasr streaming if dictations get long.
        let job = Job {
            audio: mic.snapshot(),
            lang: self.settings.lang,
            partial: true,
        };
        self.live_pending = self.jobs.send(job).is_ok();
        self.live_at = Instant::now();
    }

    /// Stops the recording after `auto_stop` seconds of silence that follow speech.
    fn auto_stop(&mut self) {
        let Some(mic) = self.mic.as_ref() else { return };
        if self.settings.auto_stop == 0 {
            return;
        }
        let new = mic.since(self.silence_len);
        self.silence_len += new.len();
        self.silence.push(&new);
        if self.silence.quiet_secs() >= self.settings.auto_stop as f32 {
            let samples = self.silence_len;
            self.on_flow(Event::Stop { samples });
        }
    }

    fn on_done(&mut self, done: Done) {
        if done.partial {
            self.live_pending = false;
            // A live result that comes after the stop is old: the final text follows.
            if let (true, Ok(text)) = (self.flow.recording(), done.result) {
                self.set_text(&text);
            }
            return;
        }
        self.flow.on(Event::Done);
        match done.result {
            Ok(text) if !text.is_empty() => {
                self.set_text(&text);
                match self.settings.after_stop {
                    AfterStop::Paste => match platform::paste(&text) {
                        Ok(()) => self.status("Done. The text is pasted."),
                        Err(e) => self.error(&format!("paste failed: {e}. Use Copy.")),
                    },
                    AfterStop::Copy => {
                        copy(&text);
                        self.status("Done. The text is on the clipboard.");
                    }
                    AfterStop::Show => self.status("Done. Use Copy to copy the text."),
                }
                self.history.push(text);
                self.tray.set_recent(self.history.items());
            }
            Ok(_) => {
                self.set_text("");
                self.status("No speech found.");
            }
            Err(e) => self.error(&format!("transcription failed: {e}")),
        }
    }

    fn set_hotkey(&mut self, name: String) {
        let new = match name.parse::<HotKey>() {
            Ok(h) => h,
            Err(e) => return self.error(&format!("cannot use the hotkey {name}: {e}")),
        };
        let _ = self.hotkeys.unregister(self.hotkey);
        match self.hotkeys.register(new) {
            Ok(()) => {
                self.hotkey = new;
                self.settings.hotkey = name;
                self.status(&format!("New hotkey: {}", self.settings.hotkey));
            }
            Err(e) => {
                let _ = self.hotkeys.register(self.hotkey);
                self.error(&format!("cannot register the hotkey {name}: {e}"));
            }
        }
        self.tray.show(&self.settings);
        save(&self.settings, &self.config);
    }

    fn on_click(&mut self, click: Click) {
        match click {
            Click::Lang(lang) => self.settings.lang = lang,
            Click::AutoStop(n) => self.settings.auto_stop = n,
            Click::AfterStop(a) => self.settings.after_stop = a,
            Click::Hotkey(name) => return self.set_hotkey(name),
            Click::RecordHotkey => match platform::record_hotkey() {
                Ok(()) => {
                    self.set_text("");
                    self.status("Press the new hotkey now (Esc cancels).");
                    self.panel.show();
                }
                Err(e) => self.error(&e),
            },
            Click::Autostart => {
                let on = !self.settings.autostart;
                match platform::set_autostart(on) {
                    Ok(()) => self.settings.autostart = on,
                    Err(e) => self.error(&format!("cannot change start at login: {e}")),
                }
            }
            Click::Recent(i) => {
                if let Some(text) = self.history.items().get(i) {
                    copy(text);
                }
            }
            Click::Quit => {}
        }
        self.tray.show(&self.settings);
        save(&self.settings, &self.config);
    }
}

fn copy(text: &str) {
    let copied = arboard::Clipboard::new().and_then(|mut c| c.set_text(text));
    if let Err(e) = copied {
        log(&format!("cannot copy to the clipboard: {e}"));
    }
}

fn save(settings: &Settings, path: &Path) {
    if let Err(e) = settings.save(path) {
        log(&format!("cannot save {}: {e}", path.display()));
    }
}

/// Owns the engine; it loads the models on the first job.
fn worker(jobs: Receiver<Job>, done: Sender<Done>) {
    let models = platform::models_dir();
    let mut engine: Option<Engine> = None;
    for job in jobs {
        let result = match engine.as_mut() {
            Some(e) => e.transcribe(&job.audio, job.lang),
            None => Engine::new(&models)
                .map_err(|e| format!("{e} (models folder: {})", models.display()))
                .and_then(|e| engine.insert(e).transcribe(&job.audio, job.lang)),
        };
        let partial = job.partial;
        if done.send(Done { result, partial }).is_err() {
            return;
        }
    }
}
