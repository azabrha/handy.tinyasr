//! The app text must equal the `tools/tinyasr-ref` text exactly, for every test file.

mod common;

use std::path::PathBuf;

use tinydict_core::engine::{Engine, LangChoice};

#[test]
fn app_text_equals_reference_text() {
    let Some(models) = common::models_dir() else {
        return;
    };
    let audio = PathBuf::from(common::env("TINYASR_AUDIO"));
    let expected = PathBuf::from(common::env("TINYASR_EXPECTED"));
    let lang = common::lang();
    let mut engine = Engine::new(&models).expect("engine");

    let mut bad = Vec::new();
    for wav in common::wavs(&audio, lang) {
        let stem = wav.file_stem().expect("file stem");
        let want_path = expected.join(stem).with_extension("txt");
        let want = std::fs::read_to_string(&want_path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", want_path.display()));
        match engine.transcribe(&common::read_wav(&wav), LangChoice::Fixed(lang)) {
            Ok(got) if got == want => {}
            got => bad.push(format!(
                "{}:\n  want: {want:?}\n  got:  {got:?}",
                wav.display()
            )),
        }
    }
    assert!(
        bad.is_empty(),
        "{} file(s) differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
