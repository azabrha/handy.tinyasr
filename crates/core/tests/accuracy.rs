//! Accuracy and speed of every "accuracy / speed" choice (tinyasr beam), against human
//! transcripts (`tests/tinyasr/truth`). Prints a table to the log and to the GitHub step
//! summary, and fails if the default beam gets clearly worse.

mod common;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use tinydict_core::engine::{Engine, Lang, LangChoice};
use tinydict_core::settings::BEAM_CHOICES;
use tinydict_core::wer::word_errors;

/// The default beam must stay at or below this WER. Measured in CI (2026-12-29): en 9.0%
/// (18 of 200 words), fa 4.0% (4 of 100), the same on x86 and ARM.
fn max_wer(lang: Lang) -> f64 {
    match lang {
        Lang::En => 0.10,
        Lang::Fa => 0.06,
    }
}

#[test]
fn accuracy_by_beam() {
    let Some(models) = common::models_dir() else {
        return;
    };
    let audio = PathBuf::from(common::env("TINYASR_AUDIO"));
    let truth = PathBuf::from(common::env("TINYASR_TRUTH"));
    let lang = common::lang();
    // Only the files with a transcript (the joined *_long.wav files have none).
    let files: Vec<(Vec<f32>, String)> = common::wavs(&audio, lang)
        .into_iter()
        .filter_map(|wav| {
            let stem = wav.file_stem()?.to_owned();
            let text = std::fs::read_to_string(truth.join(stem).with_extension("txt")).ok()?;
            Some((common::read_wav(&wav), text))
        })
        .collect();
    assert!(!files.is_empty(), "no transcripts in {}", truth.display());
    let audio_secs: f64 = files.iter().map(|(a, _)| a.len() as f64 / 16_000.0).sum();

    let mut engine = Engine::new(&models).expect("engine");
    // One full pass that is not timed: it loads the model and warms up the CPU and the
    // threads, so the first beam in the loop does not pay for that.
    for (wav, _) in &files {
        engine
            .transcribe(wav, LangChoice::Fixed(lang))
            .expect("warm-up transcription");
    }

    let mut table = format!(
        "### Accuracy: {} ({} files, {audio_secs:.0} s of audio)\n\n\
         | beam | WER | word errors | time | RTF |\n|---|---|---|---|---|\n",
        lang.code(),
        files.len()
    );
    let mut default_wer = None;
    for beam in BEAM_CHOICES {
        engine.set_beam(beam);
        let start = Instant::now();
        let (mut errors, mut words) = (0, 0);
        for (wav, want) in &files {
            let got = engine
                .transcribe(wav, LangChoice::Fixed(lang))
                .expect("transcription");
            let (e, n) = word_errors(want, &got);
            errors += e;
            words += n;
        }
        let secs = start.elapsed().as_secs_f64();
        let wer = errors as f64 / words as f64;
        if beam == tinyasr::DEFAULT_BEAM {
            default_wer = Some(wer);
        }
        let _ = writeln!(
            table,
            "| {beam} | {:.1}% | {errors}/{words} | {secs:.2} s | {:.3} |",
            wer * 100.0,
            secs / audio_secs
        );
    }
    eprintln!("{table}");
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path);
        if let Ok(mut file) = file {
            let _ = std::io::Write::write_all(&mut file, format!("{table}\n").as_bytes());
        }
    }
    let wer = default_wer.expect("DEFAULT_BEAM is one of BEAM_CHOICES");
    assert!(
        wer <= max_wer(lang),
        "WER {:.1}% at the default beam is above {:.0}%",
        wer * 100.0,
        max_wer(lang) * 100.0
    );
}
