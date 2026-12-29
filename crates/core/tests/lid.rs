//! Auto language: tinylid picks Persian or English, and falls back when it hears no speech.

mod common;

use std::path::PathBuf;

use tinydict_core::engine::{Engine, Lang, LangChoice};

#[test]
fn detect_finds_the_language_of_every_file() {
    let Some(models) = common::models_dir() else {
        return;
    };
    let audio = PathBuf::from(common::env("TINYASR_AUDIO"));
    let engine = Engine::new(&models).expect("engine");

    // tinylid needs no ASR model, so every job checks the files of both languages.
    let mut bad = Vec::new();
    for lang in [Lang::Fa, Lang::En] {
        for wav in common::wavs(&audio, lang) {
            let got = engine.detect(&common::read_wav(&wav));
            if got != Some(lang) {
                bad.push(format!("{}: want {lang:?}, got {got:?}", wav.display()));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} file(s) wrong:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn auto_falls_back_when_lid_finds_no_speech() {
    let Some(models) = common::models_dir() else {
        return;
    };
    // The fallback is Persian, and only the fa job has the Persian model.
    if common::lang() != Lang::Fa {
        eprintln!("skip: the fallback needs the fa model (TINYASR_LANG=fa)");
        return;
    }
    let mut engine = Engine::new(&models).expect("engine");
    let silence = vec![0.0f32; tinyasr::SAMPLE_RATE as usize];
    assert_eq!(engine.detect(&silence), None);
    assert_eq!(
        engine.transcribe(&silence, LangChoice::Auto),
        Ok(String::new())
    );
}
