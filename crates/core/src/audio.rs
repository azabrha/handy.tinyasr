//! Audio conversion to what the engine needs: 16 kHz mono f32.

const TARGET_RATE: u32 = 16_000;

/// Averages the channels of interleaved `samples`, then resamples linearly to 16 000 Hz.
/// One channel at 16 000 Hz returns the input unchanged.
pub fn to_mono_16k(samples: &[f32], channels: u16, rate: u32) -> Vec<f32> {
    if samples.is_empty() || rate == 0 {
        return Vec::new();
    }
    let ch = usize::from(channels.max(1));
    if ch == 1 && rate == TARGET_RATE {
        return samples.to_vec();
    }
    let mono: Vec<f32> = if ch == 1 {
        samples.to_vec()
    } else {
        samples
            .chunks_exact(ch)
            .map(|frame| frame.iter().sum::<f32>() / ch as f32)
            .collect()
    };
    if rate == TARGET_RATE || mono.is_empty() {
        return mono;
    }
    let out_len = (mono.len() as u64 * u64::from(TARGET_RATE) / u64::from(rate)) as usize;
    let step = f64::from(rate) / f64::from(TARGET_RATE);
    let last = mono.len() - 1;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * step;
            let idx = (pos as usize).min(last);
            let frac = (pos - idx as f64) as f32;
            let next = mono[(idx + 1).min(last)];
            mono[idx] + (next - mono[idx]) * frac
        })
        .collect()
}

/// 16-bit samples to f32 with `v / i16::MAX`, the same as `tools/tinyasr-ref`.
pub fn i16_to_f32(s: &[i16]) -> Vec<f32> {
    s.iter().map(|&v| v as f32 / i16::MAX as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_16k_passthrough() {
        let input = vec![0.1, -0.2, 0.3, -0.4];
        assert_eq!(to_mono_16k(&input, 1, 16_000), input);
    }

    #[test]
    fn stereo_48k_to_mono_16k_length() {
        let input = vec![0.25f32; 48_000 * 2];
        assert_eq!(to_mono_16k(&input, 2, 48_000).len(), 16_000);
    }

    #[test]
    fn resample_44100_length() {
        let input = vec![0.0f32; 44_100];
        let len = to_mono_16k(&input, 1, 44_100).len() as i64;
        assert!((len - 16_000).abs() <= 1, "len = {len}");
    }

    #[test]
    fn resample_keeps_dc_level() {
        let input = vec![0.5f32; 44_100];
        let out = to_mono_16k(&input, 1, 44_100);
        assert!(out.iter().all(|&v| (v - 0.5).abs() < 1e-6));
    }

    #[test]
    fn i16_scale() {
        assert_eq!(i16_to_f32(&[i16::MAX, 0]), vec![1.0, 0.0]);
    }

    #[test]
    fn empty_input() {
        assert!(to_mono_16k(&[], 2, 48_000).is_empty());
        assert!(to_mono_16k(&[], 1, 16_000).is_empty());
        assert!(i16_to_f32(&[]).is_empty());
    }
}
