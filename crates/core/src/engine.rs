//! The speech engine: tinyasr models for Persian and English, and tinylid to choose between them.

use std::path::{Path, PathBuf};

/// A language the app can recognize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Fa,
    En,
}

impl Lang {
    /// The tinyasr language code.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Fa => "fa",
            Lang::En => "en",
        }
    }

    /// The uncompressed model file in the models folder.
    pub fn model_file(self) -> &'static str {
        match self {
            Lang::Fa => "fa.tzf",
            Lang::En => "en-ru-uk.tzf",
        }
    }
}

/// Which language to use for a recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LangChoice {
    Auto,
    Fixed(Lang),
}

/// VAD file in the models folder (shared by both models and by tinylid).
pub const VAD_FILE: &str = "silero_vad.onnx";
/// Language ID file in the models folder.
pub const LID_FILE: &str = "tinylid.bin";

/// Loaded models. The language ID model and VAD load at once; each ASR model on first use.
pub struct Engine {
    dir: PathBuf,
    lid: tinyasr::lid::Model,
    fa: Option<tinyasr::Models>,
    en: Option<tinyasr::Models>,
    last_lang: Lang,
    beam: usize,
}

impl Engine {
    pub fn new(models_dir: &Path) -> Result<Engine, String> {
        let read = |name: &str| {
            let p = models_dir.join(name);
            std::fs::read(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))
        };
        let mut lid = tinyasr::lid::Model::from_bytes(&read(LID_FILE)?)
            .map_err(|e| format!("tinylid load failed: {e}"))?;
        lid.set_vad(&read(VAD_FILE)?)
            .map_err(|e| format!("tinylid vad failed: {e}"))?;
        Ok(Engine {
            dir: models_dir.to_path_buf(),
            lid,
            fa: None,
            en: None,
            last_lang: Lang::Fa,
            beam: tinyasr::DEFAULT_BEAM,
        })
    }

    /// tinylid between Persian and English; `None` when it finds no speech.
    pub fn detect(&self, audio16k: &[f32]) -> Option<Lang> {
        match self.lid.detect(audio16k, &["fa", "en"])?.0.as_str() {
            "fa" => Some(Lang::Fa),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// The beam width of the next transcriptions (1: greedy, the fastest; 0 counts as 1).
    pub fn set_beam(&mut self, beam: usize) {
        self.beam = beam.max(1);
    }

    /// Full-context transcription with the beam of `set_beam` (`tinyasr::DEFAULT_BEAM` first). `Auto` uses `detect`, and the
    /// last used language (first: Persian) when it finds no speech.
    pub fn transcribe(&mut self, audio16k: &[f32], choice: LangChoice) -> Result<String, String> {
        if audio16k.is_empty() {
            return Ok(String::new());
        }
        let lang = match choice {
            LangChoice::Fixed(l) => l,
            LangChoice::Auto => self.detect(audio16k).unwrap_or(self.last_lang),
        };
        self.last_lang = lang;
        // Read before `models`, which borrows self until the end.
        let beam = self.beam;
        let models = self.models(lang)?;
        let mut t = tinyasr::Transcription::new(models, lang.code(), beam)?;
        t.push(audio16k);
        t.finish();
        let words: Vec<tinyasr::Word> = t.by_ref().flatten().collect();
        Ok(crate::text::words_to_text(&words))
    }

    /// The ASR model of `lang`, loaded on first use and kept.
    fn models(&mut self, lang: Lang) -> Result<&tinyasr::Models, String> {
        let slot = match lang {
            Lang::Fa => &mut self.fa,
            Lang::En => &mut self.en,
        };
        if slot.is_none() {
            let asr = self.dir.join(lang.model_file());
            let mut m = tinyasr::Models::load_file(&asr, self.dir.join(VAD_FILE))
                .map_err(|e| format!("model load failed ({}): {e}", asr.display()))?;
            m.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get()));
            *slot = Some(m);
        }
        Ok(slot.as_ref().expect("loaded above"))
    }
}
