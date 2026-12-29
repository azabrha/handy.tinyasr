//! Reference transcriber for the acceptance test.
//!
//! It uses only the vendored tinyasr library, with its default (highest quality) settings:
//! the full-context pass (`Transcription`) with `tinyasr::DEFAULT_BEAM`. The app must print
//! exactly the same text for the same WAV file (crates/core/tests/accept.rs).
//!
//! Usage:
//!   tinyasr-ref --model fa.tzf.gz --vad silero_vad.onnx.gz [--para tinypar.tpar.gz]
//!               [--lang fa | --lid tinylid.bin.gz] [--threads N] [--words] [--out DIR] input.wav...
//!
//! With several input files the models are loaded once. Each result is printed, or with
//! `--out DIR` written to `DIR/<file stem>.txt` (a result can hold newlines).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

struct Args {
    model: PathBuf,
    vad: PathBuf,
    para: Option<PathBuf>,
    lid: Option<PathBuf>,
    lang: Option<String>,
    threads: usize,
    words: bool,
    out: Option<PathBuf>,
    wavs: Vec<PathBuf>,
}

const USAGE: &str = "usage: tinyasr-ref --model M.tzf[.gz] --vad silero_vad.onnx[.gz] \
[--para tinypar.tpar[.gz]] [--lang CODE | --lid tinylid.bin[.gz]] [--threads N] [--words] [--out DIR] input.wav...";

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let (mut model, mut vad, mut para, mut lid, mut lang, mut out) =
        (None, None, None, None, None, None);
    let mut wavs = Vec::new();
    let (mut threads, mut words) = (1usize, false);
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("missing value for {a}"));
        match a.as_str() {
            "--model" => model = Some(PathBuf::from(val()?)),
            "--vad" => vad = Some(PathBuf::from(val()?)),
            "--para" => para = Some(PathBuf::from(val()?)),
            "--lid" => lid = Some(PathBuf::from(val()?)),
            "--lang" => lang = Some(val()?),
            "--threads" => {
                threads = val()?
                    .parse()
                    .map_err(|_| "--threads needs a number".to_string())?
            }
            "--words" => words = true,
            "--out" => out = Some(PathBuf::from(val()?)),
            "-h" | "--help" => return Err(USAGE.to_string()),
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n{USAGE}")),
            _ => wavs.push(PathBuf::from(a)),
        }
    }
    Ok(Args {
        model: model.ok_or(USAGE)?,
        vad: vad.ok_or(USAGE)?,
        para,
        lid,
        lang,
        threads: threads.max(1),
        words,
        out,
        wavs: if wavs.is_empty() {
            return Err(USAGE.to_string());
        } else {
            wavs
        },
    })
}

/// Reads a model file; a `.gz` file is unpacked, because the library takes unpacked bytes.
fn read_model(p: &Path) -> Result<Vec<u8>, String> {
    let raw = std::fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
    if p.extension().is_some_and(|e| e == "gz") {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&raw[..])
            .read_to_end(&mut out)
            .map_err(|e| format!("cannot unpack {}: {e}", p.display()))?;
        Ok(out)
    } else {
        Ok(raw)
    }
}

/// 16 kHz mono WAV to f32 in [-1, 1]. 16-bit samples use `v / i16::MAX`, the same conversion
/// as the app (`tinydict_core::audio::i16_to_f32`), so both programs give the library the same numbers.
fn read_wav(p: &Path) -> Result<Vec<f32>, String> {
    let r = hound::WavReader::open(p).map_err(|e| format!("cannot open {}: {e}", p.display()))?;
    let s = r.spec();
    if s.sample_rate != tinyasr::SAMPLE_RATE || s.channels != 1 {
        return Err(format!(
            "expected 16 kHz mono WAV, got {} Hz / {} ch: convert it first (ffmpeg -i in -ar 16000 -ac 1 -c:a pcm_s16le out.wav)",
            s.sample_rate, s.channels
        ));
    }
    match (s.sample_format, s.bits_per_sample) {
        (hound::SampleFormat::Int, 16) => r
            .into_samples::<i16>()
            .map(|v| v.map(|v| v as f32 / i16::MAX as f32))
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string()),
        (hound::SampleFormat::Float, 32) => r
            .into_samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string()),
        (f, b) => Err(format!(
            "unsupported WAV sample format {f:?} {b}-bit: use 16-bit PCM or 32-bit float"
        )),
    }
}

/// Words to text, the same way the tinyasr web demo shows them: a space before each word
/// unless it is joined to the one before; paragraph breaks ("\n", "\n\n") are written as they are.
fn words_to_text(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if w.text == "\n" || w.text == "\n\n" {
            out.push_str(&w.text);
            continue;
        }
        if i > 0 && !w.join {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out
}

fn run(a: Args) -> Result<(), String> {
    let asr = read_model(&a.model)?;
    let vad = read_model(&a.vad)?;
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(|e| format!("model load failed: {e}"))?;
    drop(asr);
    if let Some(p) = &a.para {
        models
            .set_para(Some(&read_model(p)?))
            .map_err(|e| format!("tinypar load failed: {e}"))?;
    }
    models.set_threads(a.threads);

    let lid = match (&a.lang, &a.lid) {
        (None, Some(p)) => {
            let mut lid = tinyasr::lid::Model::from_bytes(&read_model(p)?)
                .map_err(|e| format!("tinylid load failed: {e}"))?;
            lid.set_vad(&vad)
                .map_err(|e| format!("tinylid vad failed: {e}"))?;
            Some(lid)
        }
        _ => None,
    };
    if let Some(dir) = &a.out {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }

    for wav in &a.wavs {
        let audio = read_wav(wav)?;
        let lang = match (&a.lang, &lid) {
            (Some(l), _) => l.clone(),
            (None, Some(lid)) => {
                let (l, prob) = lid
                    .detect(&audio, &models.langs())
                    .ok_or("tinylid found no speech: pass --lang")?;
                eprintln!("tinylid: {l} ({prob:.3}) {}", wav.display());
                l
            }
            (None, None) => match models.langs().as_slice() {
                [one] => one.to_string(),
                many => {
                    return Err(format!(
                        "the model has several languages ({}): pass --lang or --lid",
                        many.join(", ")
                    ));
                }
            },
        };

        let mut t = tinyasr::Transcription::new(&models, &lang, tinyasr::DEFAULT_BEAM)?;
        t.push(&audio);
        t.finish();
        let words: Vec<tinyasr::Word> = t.by_ref().flatten().collect();

        let text = if a.words {
            words
                .iter()
                .map(|w| {
                    format!(
                        "{:.2}\t{:.2}\t{}\t{:?}\n",
                        w.start, w.end, w.join as u8, w.text
                    )
                })
                .collect()
        } else {
            words_to_text(&words)
        };
        match &a.out {
            Some(dir) => {
                let stem = wav
                    .file_stem()
                    .ok_or_else(|| format!("no file name: {}", wav.display()))?;
                let p = dir.join(stem).with_extension("txt");
                std::fs::write(&p, &text)
                    .map_err(|e| format!("cannot write {}: {e}", p.display()))?;
            }
            None if a.words => print!("{text}"),
            None => println!("{text}"),
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match parse_args().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::words_to_text;
    use tinyasr::Word;

    fn w(text: &str, join: bool) -> Word {
        Word {
            text: text.into(),
            start: 0.0,
            end: 0.0,
            join,
        }
    }

    #[test]
    fn spaces_joins_and_paragraphs() {
        let ws = [
            w("Hello,", false),
            w("world.", false),
            w("\n\n", true),
            w("Next", true),
            w("ក", false),
            w("ា", true),
        ];
        assert_eq!(words_to_text(&ws), "Hello, world.\n\nNext កា");
        assert_eq!(words_to_text(&[]), "");
    }
}
