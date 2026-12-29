//! Shared helpers of the tests that need the real models (CI job `accept`).

use std::path::{Path, PathBuf};

use tinydict_core::engine::Lang;

/// The models folder from `TINYASR_MODELS`, or `None` (with a note) when it is not set.
pub fn models_dir() -> Option<PathBuf> {
    match std::env::var_os("TINYASR_MODELS") {
        Some(d) => Some(PathBuf::from(d)),
        None => {
            eprintln!("skip: TINYASR_MODELS is not set (only CI has the models)");
            None
        }
    }
}

/// A required directory or value from the environment.
pub fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

/// The language from `TINYASR_LANG`.
pub fn lang() -> Lang {
    match env("TINYASR_LANG").as_str() {
        "fa" => Lang::Fa,
        "en" => Lang::En,
        other => panic!("TINYASR_LANG must be fa or en, got {other}"),
    }
}

/// Every `<lang>_*.wav` in `dir`, sorted.
pub fn wavs(dir: &Path, lang: Lang) -> Vec<PathBuf> {
    let prefix = format!("{}_", lang.code());
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|e| e.expect("directory entry").path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with(&prefix) && name.ends_with(".wav")
        })
        .collect();
    v.sort();
    assert!(!v.is_empty(), "no {prefix}*.wav in {}", dir.display());
    v
}

/// 16 kHz mono WAV to f32, the same conversion as `tools/tinyasr-ref`.
pub fn read_wav(p: &Path) -> Vec<f32> {
    let r =
        hound::WavReader::open(p).unwrap_or_else(|e| panic!("cannot open {}: {e}", p.display()));
    let s = r.spec();
    assert_eq!(
        (s.sample_rate, s.channels),
        (tinyasr::SAMPLE_RATE, 1),
        "{}: expected 16 kHz mono",
        p.display()
    );
    match s.sample_format {
        hound::SampleFormat::Int => r
            .into_samples::<i16>()
            .map(|v| v.expect("wav sample") as f32 / i16::MAX as f32)
            .collect(),
        hound::SampleFormat::Float => r
            .into_samples::<f32>()
            .map(|v| v.expect("wav sample"))
            .collect(),
    }
}
