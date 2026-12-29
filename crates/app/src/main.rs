//! tinydict: press the hotkey, speak, press it again; the text is pasted into the focused app.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod platform;
mod tray;
mod update;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use platform::Panel;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tinydict_core::engine::{Engine, LangChoice};
use tinydict_core::flow::{Action, Event, Flow, MIN_SAMPLES};
use tinydict_core::history::History;
use tinydict_core::icon::Look;
use tinydict_core::settings::{
    AfterStop, DEFAULT_CANCEL_HOTKEY, DEFAULT_HOTKEY, DEFAULT_PANEL_HOTKEY, Settings, vks_from_keys,
};
use tinydict_core::silence::Silence;
use tinydict_core::ui::{Command, State};
use tinydict_core::update::{Update, release_page};
use tray::{Click, Tray};
use tray_icon::menu::MenuEvent;

/// `partial` is true for the live text while the recording goes on.
struct Job {
    audio: Vec<f32>,
    lang: LangChoice,
    beam: usize,
    partial: bool,
}
struct Done {
    result: Result<String, String>,
    partial: bool,
}

/// How often the live text is updated while recording.
const LIVE_EVERY: Duration = Duration::from_secs(1);
/// The first automatic update check comes this long after the start, then once a day.
const FIRST_CHECK: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

fn main() {
    update::finish();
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
    /// Hides or shows the panel.
    panel_hotkey: HotKey,
    /// Cancels; registered only while a recording or its transcription runs.
    cancel_hotkey: HotKey,
    cancel_registered: bool,
    settings: Settings,
    config: PathBuf,
    history: History,
    flow: Flow,
    mic: Option<platform::Mic>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// What the panel shows; `dirty` sends it again at the end of the tick.
    status: String,
    error: bool,
    text: String,
    /// The setting that waits for new keys (see `ui::State::recording_hotkey`); empty when none.
    recording_hotkey: String,
    dirty: bool,
    live_pending: bool,
    /// Final results still to come from cancelled jobs; they are dropped.
    discard: usize,
    live_at: Instant,
    /// Silence at the end of the recording, for auto stop.
    silence: Silence,
    /// Samples already given to `silence`.
    silence_len: usize,
    update: Update,
    /// The last update check, in Unix milliseconds (0: none yet).
    checked_at: u64,
    next_check: Instant,
    check_rx: Option<Receiver<Result<update::Check, String>>>,
    download: Option<update::Download>,
    /// A finished download, installed when nothing runs.
    downloaded: Option<PathBuf>,
}

impl App {
    fn new() -> Result<App, String> {
        let config = platform::config_file();
        let mut settings = Settings::load(&config);
        let hotkey = parse_or_default(&mut settings.hotkey, DEFAULT_HOTKEY)?;
        let panel_hotkey = parse_or_default(&mut settings.panel_hotkey, DEFAULT_PANEL_HOTKEY)?;
        let cancel_hotkey = parse_or_default(&mut settings.cancel_hotkey, DEFAULT_CANCEL_HOTKEY)?;
        // Rewrites a missing or broken file with valid values.
        save(&settings, &config);
        let tray = Tray::new(&settings)?;
        let panel = Panel::new(include_str!("panel.html"))?;
        let hotkeys = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        let (jobs, job_rx) = channel();
        let (done_tx, done) = channel();
        std::thread::spawn(move || worker(job_rx, done_tx));
        let mut app = App {
            tray,
            panel,
            hotkeys,
            hotkey,
            panel_hotkey,
            cancel_hotkey,
            cancel_registered: false,
            settings,
            config,
            history: History::default(),
            flow: Flow::default(),
            mic: None,
            jobs,
            done,
            status: String::new(),
            error: false,
            text: String::new(),
            recording_hotkey: String::new(),
            dirty: true,
            live_pending: false,
            discard: 0,
            live_at: Instant::now(),
            silence: Silence::default(),
            silence_len: 0,
            update: Update::Idle,
            checked_at: 0,
            next_check: Instant::now() + FIRST_CHECK,
            check_rx: None,
            download: None,
            downloaded: None,
        };
        // The panel shows at start, so the user sees that the app runs and which key to press.
        match app.hotkeys.register(app.hotkey) {
            Ok(()) => app.status(&format!("Ready. Press {} to start.", app.settings.hotkey)),
            Err(e) => app.error(&format!(
                "cannot register the hotkey {}: {e}. Choose another one in Settings.",
                app.settings.hotkey
            )),
        }
        if let Err(e) = app.hotkeys.register(app.panel_hotkey) {
            app.error(&format!(
                "cannot register the hotkey {}: {e}. Choose another one in Settings.",
                app.settings.panel_hotkey
            ));
        }
        app.panel.show();
        Ok(app)
    }

    fn status(&mut self, text: &str) {
        self.status = text.to_string();
        self.error = false;
        self.dirty = true;
    }

    fn error(&mut self, msg: &str) {
        log(msg);
        self.status = format!("Error: {msg}");
        self.error = true;
        self.dirty = true;
        self.panel.show();
    }

    fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
        self.dirty = true;
    }

    fn samples(&self) -> usize {
        self.mic.as_ref().map_or(0, platform::Mic::len)
    }

    /// Handles all waiting key, engine, panel and menu events. Returns `false` to quit.
    fn tick(&mut self) -> bool {
        self.panel.track_focus();
        while let Ok(e) = GlobalHotKeyEvent::receiver().try_recv() {
            if !matches!(e.state, HotKeyState::Pressed) {
                continue;
            }
            if e.id == self.hotkey.id() {
                let samples = self.samples();
                self.on_flow(Event::Toggle { samples });
            } else if e.id == self.panel_hotkey.id() {
                self.panel.toggle();
            } else if e.id == self.cancel_hotkey.id() {
                self.on_flow(Event::Cancel);
            }
        }
        match platform::recorded_hotkey() {
            Some(Some(name)) => {
                let key = std::mem::take(&mut self.recording_hotkey);
                self.set(&key, &name);
                if key == "press_keys" {
                    self.status(&format!("After the paste: {name}"));
                }
            }
            Some(None) => {
                self.recording_hotkey.clear();
                self.status("Hotkey not changed.");
            }
            None => {}
        }
        while let Ok(done) = self.done.try_recv() {
            self.on_done(done);
        }
        self.live_text();
        self.auto_stop();
        for message in self.panel.commands() {
            match Command::parse(&message) {
                Some(command) => self.on_command(command),
                None => log(&format!("unknown panel message: {message:?}")),
            }
        }
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            match self.tray.click(&e.id) {
                Some(Click::Quit) => return false,
                Some(click) => self.on_click(click),
                None => {}
            }
        }
        self.sync_cancel_hotkey();
        self.tray.set_look(if self.flow.recording() {
            Look::Listening
        } else if self.flow.busy() {
            Look::Working
        } else {
            Look::Idle
        });
        if !self.update_tick() {
            return false;
        }
        if self.dirty {
            self.dirty = false;
            let update = self.update.to_json(update::VERSION, self.checked_at);
            let state = State {
                status: &self.status,
                error: self.error,
                text: &self.text,
                recording: self.flow.recording(),
                busy: self.flow.busy(),
                recording_hotkey: &self.recording_hotkey,
                settings: &self.settings,
                update: &update,
            };
            self.panel.render(&state.to_json());
        }
        true
    }

    fn on_command(&mut self, command: Command) {
        match command {
            Command::Record => {
                let samples = self.samples();
                self.on_flow(Event::Toggle { samples });
            }
            Command::Copy => copy(&self.text),
            Command::Close => self.panel.hide(),
            Command::Cancel => self.on_flow(Event::Cancel),
            Command::RecordHotkey(key) => match platform::record_hotkey(&key) {
                Ok(()) => {
                    self.recording_hotkey = key;
                    self.status("Press the new keys now (Esc cancels).");
                }
                Err(e) => self.error(&e),
            },
            Command::Set(key, value) => self.set(&key, &value),
            Command::Ready => self.dirty = true,
            Command::Drag => {}
            Command::UpdateCheck => self.start_check(),
            Command::UpdateNow => self.start_download(),
            Command::UpdateCancel => {
                if let Some(download) = self.download.take() {
                    download.cancel();
                }
                self.set_update(Update::Idle);
            }
            Command::UpdatePage => {
                let tag = self.update.tag();
                let url = match tag.is_empty() {
                    true => format!(
                        "https://github.com/{}/releases",
                        tinydict_core::update::REPO
                    ),
                    false => release_page(tag),
                };
                if let Err(e) = update::open_page(&url) {
                    self.error(&e);
                }
            }
        }
    }

    fn set_update(&mut self, update: Update) {
        self.update = update;
        self.dirty = true;
    }

    /// Asks GitHub for the newest version on a thread; `update_tick` gets the answer.
    fn start_check(&mut self) {
        if self.check_rx.is_some() || self.download.is_some() || self.downloaded.is_some() {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
        });
        self.check_rx = Some(rx);
        self.set_update(Update::Checking);
    }

    fn start_download(&mut self) {
        let Update::Available(tag) = &self.update else {
            return;
        };
        if self.download.is_some() || self.downloaded.is_some() {
            return;
        }
        let tag = tag.clone();
        match update::download(&tag) {
            Ok(download) => {
                self.download = Some(download);
                self.set_update(Update::Downloading { tag, bytes: 0 });
            }
            Err(e) => self.set_update(Update::Failed(e)),
        }
    }

    /// Runs the update steps that are due. Returns `false` when the new version runs and
    /// this one must quit.
    fn update_tick(&mut self) -> bool {
        let idle = !self.flow.recording() && !self.flow.busy();
        if self.settings.auto_update && Instant::now() >= self.next_check {
            self.next_check = Instant::now() + CHECK_EVERY;
            self.start_check();
        }
        let answer = self.check_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(result) = answer {
            self.check_rx = None;
            self.checked_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            self.set_update(match result {
                Ok(update::Check::Latest) => Update::Latest,
                Ok(update::Check::Available(tag)) => Update::Available(tag),
                Ok(update::Check::NeedsZip(tag)) => Update::NeedsZip(tag),
                Err(e) => {
                    log(&format!("update check failed: {e}"));
                    Update::Failed(e)
                }
            });
        }
        // Automatic updates download and install only while nothing runs.
        if self.settings.auto_update && idle && matches!(self.update, Update::Available(_)) {
            self.start_download();
        }
        if let Some(download) = self.download.as_mut() {
            match download.child.try_wait() {
                Ok(None) => {
                    let bytes = download.bytes();
                    let tag = download.tag.clone();
                    if self.update
                        != (Update::Downloading {
                            tag: tag.clone(),
                            bytes,
                        })
                    {
                        self.set_update(Update::Downloading { tag, bytes });
                    }
                }
                Ok(Some(status)) if status.success() => {
                    if let Some(download) = self.download.take() {
                        self.downloaded = Some(download.path);
                        self.set_update(Update::Installing(download.tag));
                    }
                }
                done => {
                    if let Some(download) = self.download.take() {
                        let _ = std::fs::remove_file(&download.path);
                    }
                    let e = format!("the download failed ({done:?}); try again later");
                    log(&e);
                    self.set_update(Update::Failed(e));
                }
            }
        }
        if idle && let Some(new) = self.downloaded.take() {
            match update::install(&new) {
                Ok(()) => {
                    log(&format!("updated to {}", self.update.tag()));
                    return false;
                }
                Err(e) => {
                    log(&format!("update failed: {e}"));
                    self.set_update(Update::Failed(e));
                }
            }
        }
        true
    }

    /// Changes one setting from the panel or the menu, then saves.
    fn set(&mut self, key: &str, value: &str) {
        match key {
            // These need the OS too, so they are applied only when the OS call works.
            "hotkey" | "panel_hotkey" | "cancel_hotkey" => {
                return self.set_hotkey(key, value.to_string());
            }
            "autostart" => {
                let on = value == "true";
                if let Err(e) = platform::set_autostart(on) {
                    self.error(&format!("cannot change start at login: {e}"));
                } else {
                    self.settings.autostart = on;
                }
            }
            _ => {
                if !self.settings.apply(key, value) {
                    log(&format!("bad setting {key}={value}"));
                }
            }
        }
        self.saved();
    }

    fn saved(&mut self) {
        self.tray.show(&self.settings);
        save(&self.settings, &self.config);
        self.dirty = true;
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
                    self.status("Listening...");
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
                    beam: self.settings.beam,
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
            Action::CancelRecording => {
                drop(self.mic.take().map(platform::Mic::stop));
                self.set_text("");
                self.status("Cancelled.");
            }
            Action::CancelTranscription => {
                // The engine cannot stop a job; its result is dropped when it comes.
                self.discard += 1;
                self.status("Cancelled.");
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
        // The live text is greedy (beam 1): it is redone every second and the final text
        // uses the chosen beam anyway.
        let job = Job {
            audio: mic.snapshot(),
            lang: self.settings.lang,
            beam: 1,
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
        if self.discard > 0 {
            self.discard -= 1;
            return;
        }
        self.flow.on(Event::Done);
        match done.result {
            Ok(text) if !text.is_empty() => {
                self.set_text(&text);
                let s = &self.settings;
                let out = match s.after_stop {
                    AfterStop::Paste => {
                        let press = match s.press_after_paste {
                            true => vks_from_keys(&s.press_keys).unwrap_or_default(),
                            false => Vec::new(),
                        };
                        platform::paste(&text, s.keep_clipboard, &press)
                            .map(|()| "Pasted.")
                            .map_err(|e| format!("paste failed: {e}. Use Copy."))
                    }
                    AfterStop::Copy => {
                        copy(&text);
                        Ok("Copied to the clipboard.")
                    }
                    AfterStop::Show => Ok("Done."),
                };
                let hide = s.hide_panel && s.after_stop != AfterStop::Show;
                match out {
                    Ok(status) => {
                        self.status(status);
                        if hide {
                            self.panel.hide();
                        }
                    }
                    Err(e) => self.error(&e),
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

    /// Registers the cancel key while a recording or its transcription runs, and frees it
    /// at all other times, so the key (Esc by default) works as usual in other apps.
    fn sync_cancel_hotkey(&mut self) {
        let want = self.flow.recording() || self.flow.busy();
        if want == self.cancel_registered {
            return;
        }
        self.cancel_registered = want;
        if !want {
            let _ = self.hotkeys.unregister(self.cancel_hotkey);
        } else if let Err(e) = self.hotkeys.register(self.cancel_hotkey) {
            // Not an error dialog: the Cancel button still works.
            log(&format!(
                "cannot register the cancel key {}: {e}",
                self.settings.cancel_hotkey
            ));
        }
    }

    /// Changes `key` (`hotkey`, `panel_hotkey` or `cancel_hotkey`) to `name`, only if the OS
    /// accepts it.
    fn set_hotkey(&mut self, key: &str, name: String) {
        let new = match name.parse::<HotKey>() {
            Ok(h) => h,
            Err(e) => return self.error(&format!("cannot use the hotkey {name}: {e}")),
        };
        // apply() also refuses the key of the other action.
        if !self.settings.clone().apply(key, &name) {
            return self.error(&format!(
                "cannot use {name}: it is already in use or not valid"
            ));
        }
        let old = match key {
            "hotkey" => self.hotkey,
            "panel_hotkey" => self.panel_hotkey,
            _ => self.cancel_hotkey,
        };
        // The cancel key is not registered while nothing runs: then only check the name.
        let live = key != "cancel_hotkey" || self.cancel_registered;
        if live {
            let _ = self.hotkeys.unregister(old);
            if let Err(e) = self.hotkeys.register(new) {
                let _ = self.hotkeys.register(old);
                self.error(&format!("cannot register the hotkey {name}: {e}"));
                return self.saved();
            }
        }
        self.settings.apply(key, &name);
        match key {
            "hotkey" => self.hotkey = new,
            "panel_hotkey" => self.panel_hotkey = new,
            _ => self.cancel_hotkey = new,
        }
        self.status(&format!("New hotkey: {name}"));
        self.saved();
    }

    fn on_click(&mut self, click: Click) {
        match click {
            Click::ShowPanel => self.panel.show(),
            Click::OpenSettings => self.panel.show_settings(),
            Click::Recent(i) => {
                if let Some(text) = self.history.items().get(i) {
                    copy(text);
                }
            }
            Click::Quit => {}
        }
    }
}

/// Parses a hotkey from the settings; a name global-hotkey cannot parse becomes `default`.
fn parse_or_default(name: &mut String, default: &str) -> Result<HotKey, String> {
    if let Ok(h) = name.parse::<HotKey>() {
        return Ok(h);
    }
    log(&format!("bad hotkey {name:?}, using {default}"));
    *name = default.to_string();
    default
        .parse()
        .map_err(|e| format!("bad default hotkey {default}: {e}"))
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
        if let Some(e) = engine.as_mut() {
            e.set_beam(job.beam);
        }
        let result = match engine.as_mut() {
            Some(e) => e.transcribe(&job.audio, job.lang),
            None => Engine::new(&models)
                .map_err(|e| format!("{e} (models folder: {})", models.display()))
                .and_then(|e| {
                    let e = engine.insert(e);
                    e.set_beam(job.beam);
                    e.transcribe(&job.audio, job.lang)
                }),
        };
        let partial = job.partial;
        if done.send(Done { result, partial }).is_err() {
            return;
        }
    }
}
