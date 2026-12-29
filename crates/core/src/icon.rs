//! The tray icon, drawn in code, so no image file and no image crate are needed.
//! The mark is a short voice wave that settles into a line and ends in a diamond dot.
//! Its colour shows what the app does: idle, listening or working.

/// Width and height of the icon in pixels.
pub const SIZE: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Idle,
    Listening,
    Working,
}

impl Look {
    /// Graphite when idle, green while listening, soft green while the text is made.
    pub fn color(self) -> [u8; 3] {
        match self {
            Look::Idle => [0x8b, 0x8b, 0x96],
            Look::Listening => [0x22, 0xb3, 0x57],
            Look::Working => [0x7f, 0xa8, 0x8e],
        }
    }
}

const MID: f32 = 16.0;
const HALF_STROKE: f32 = 1.6;
const WAVE_START: f32 = 2.5;
const WAVE_END: f32 = 18.0;
const LINE_END: f32 = 20.5;
const DOT_X: f32 = 25.5;
const DOT_HALF: f32 = 5.0;

/// The centre line of the wave and its tail: up, down, up with a falling height, then flat.
fn path() -> Vec<(f32, f32)> {
    let mut points = Vec::new();
    let mut x = WAVE_START;
    while x <= LINE_END {
        let y = if x < WAVE_END {
            let t = (x - WAVE_START) / (WAVE_END - WAVE_START);
            MID - 7.0 * (1.0 - 0.55 * t) * (3.0 * std::f32::consts::PI * t).sin()
        } else {
            MID
        };
        points.push((x, y));
        x += 0.25;
    }
    points
}

fn inside(px: f32, py: f32, path: &[(f32, f32)]) -> bool {
    if (px - DOT_X).abs() + (py - MID).abs() <= DOT_HALF {
        return true;
    }
    path.windows(2).any(|w| {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let (cx, cy) = (ax + t * dx - px, ay + t * dy - py);
        cx * cx + cy * cy <= HALF_STROKE * HALF_STROKE
    })
}

/// RGBA pixels of the icon in the colour of `look`. Edges are smoothed with 4x4 samples.
pub fn rgba(look: Look) -> Vec<u8> {
    let [r, g, b] = look.color();
    let path = path();
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut hits = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    hits += inside(px, py, &path) as u32;
                }
            }
            out.extend_from_slice(&[r, g, b, (hits * 255 / 16) as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(pixels: &[u8], x: u32, y: u32) -> u8 {
        pixels[((y * SIZE + x) * 4 + 3) as usize]
    }

    #[test]
    fn icon_shape() {
        let p = rgba(Look::Idle);
        assert_eq!(p.len(), (SIZE * SIZE * 4) as usize);
        // The diamond is solid and the corners are empty.
        assert_eq!(alpha(&p, 25, 15), 255);
        assert_eq!(alpha(&p, 0, 0), 0);
        assert_eq!(alpha(&p, 31, 31), 0);
        // The tail line joins the wave and the dot.
        assert_eq!(alpha(&p, 19, 15), 255);
        // The wave goes up, down, then up a little, and the centre line stays empty there.
        assert!((8..11).any(|y| alpha(&p, 5, y) == 255));
        assert_eq!(alpha(&p, 5, 16), 0);
        assert!((18..21).any(|y| alpha(&p, 10, y) == 255));
        assert_eq!(alpha(&p, 10, 12), 0);
        assert!((10..13).any(|y| alpha(&p, 14, y) == 255));
        assert_eq!(alpha(&p, 14, 18), 0);
        // Smooth edges: some pixels are partly covered.
        assert!(p.chunks(4).any(|px| px[3] > 0 && px[3] < 255));
    }

    #[test]
    fn icon_colors() {
        let looks = [Look::Idle, Look::Listening, Look::Working];
        for look in looks {
            let p = rgba(look);
            assert_eq!(p[..3], look.color());
            // Only the colour changes between looks, never the shape.
            let alphas: Vec<u8> = p.chunks(4).map(|px| px[3]).collect();
            let idle: Vec<u8> = rgba(Look::Idle).chunks(4).map(|px| px[3]).collect();
            assert_eq!(alphas, idle);
        }
        assert_ne!(Look::Idle.color(), Look::Listening.color());
        assert_ne!(Look::Listening.color(), Look::Working.color());
        assert_ne!(Look::Idle.color(), Look::Working.color());
    }
}
