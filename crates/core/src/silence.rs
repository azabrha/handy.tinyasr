//! Silence detection for "auto stop on silence", by frame energy.
//!
//! shortcut: energy only, relative to the loudest frame so far; use the Silero VAD model of
//! tinyasr if noisy rooms stop too late or too early.

/// 30 ms frames at 16 kHz.
const FRAME: usize = 480;
/// A frame is quiet when its RMS is below this part of the loudest frame so far.
const QUIET_PART: f32 = 0.15;
/// The loudest frame must reach this RMS before any silence counts: no speech yet means no stop.
const SPEECH_RMS: f32 = 0.01;

/// Feed it the new samples of a recording; it tells how long the end has been quiet.
#[derive(Default)]
pub struct Silence {
    partial: Vec<f32>,
    /// RMS of every full frame so far.
    frames: Vec<f32>,
    loudest: f32,
}

impl Silence {
    pub fn push(&mut self, samples: &[f32]) {
        self.partial.extend_from_slice(samples);
        let full = self.partial.len() / FRAME * FRAME;
        for frame in self.partial[..full].as_chunks::<FRAME>().0 {
            let rms = (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt();
            self.loudest = self.loudest.max(rms);
            self.frames.push(rms);
        }
        self.partial.drain(..full);
    }

    /// Seconds of quiet at the end; 0 until speech was heard.
    pub fn quiet_secs(&self) -> f32 {
        if self.loudest < SPEECH_RMS {
            return 0.0;
        }
        let limit = self.loudest * QUIET_PART;
        let quiet = self
            .frames
            .iter()
            .rev()
            .take_while(|&&rms| rms < limit)
            .count();
        quiet as f32 * FRAME as f32 / 16_000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f32, amp: f32) -> Vec<f32> {
        (0..(secs * 16_000.0) as usize)
            .map(|i| amp * (i as f32 * 0.3).sin())
            .collect()
    }

    #[test]
    fn silence_after_speech_counts() {
        let mut s = Silence::default();
        s.push(&tone(1.0, 0.3));
        assert_eq!(s.quiet_secs(), 0.0);
        // Low noise after speech is quiet; small pushes are joined into frames.
        for chunk in tone(2.0, 0.005).chunks(100) {
            s.push(chunk);
        }
        assert!((s.quiet_secs() - 2.0).abs() < 0.05, "{}", s.quiet_secs());
        // New speech resets the count.
        s.push(&tone(0.5, 0.2));
        assert_eq!(s.quiet_secs(), 0.0);
    }

    #[test]
    fn silence_before_speech_does_not_count() {
        let mut s = Silence::default();
        s.push(&tone(3.0, 0.002));
        assert_eq!(s.quiet_secs(), 0.0);
        s.push(&[]);
        assert_eq!(s.quiet_secs(), 0.0);
        // Quiet speech (well above the noise) still counts as speech.
        s.push(&tone(0.5, 0.05));
        s.push(&tone(1.0, 0.002));
        assert!((s.quiet_secs() - 1.0).abs() < 0.05, "{}", s.quiet_secs());
    }
}
