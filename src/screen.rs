//! Boils the picture on the screen down to one colour per column, for lights that follow it.
//! Nothing else is read from the picture, and nothing of it is kept.

use crate::protocol::Rgb;

pub const COLUMNS: usize = 16;

/// The colours of the screen from left to right.
pub type Screen = [Rgb; COLUMNS];

pub const DARK: Screen = [Rgb(0, 0, 0); COLUMNS];

/// How many lines of the picture are looked at.
pub const LINES: u32 = 18;

/// Where those lines are, evenly spread from top to bottom.
pub fn lines(height: u32) -> [u32; LINES as usize] {
    std::array::from_fn(|i| ((2 * i as u32 + 1) * height / (2 * LINES)).min(height.max(1) - 1))
}

/// A made-up film, for previews.
pub fn pretend(time: f64) -> Screen {
    std::array::from_fn(|i| {
        let x = i as f64 / COLUMNS as f64;
        let wave = |speed: f64, shift: f64| 0.5 + 0.5 * (time * speed + x * 4.0 + shift).sin();
        let level = |v: f64| (v * 255.0) as u8;
        Rgb(
            level(wave(0.35, 0.0)),
            level(0.6 * wave(0.27, 2.0)),
            level(wave(0.22, 4.2)),
        )
    })
}

/// Averages a small picture into columns. Colourful pixels count for more, because a film's
/// grey and black parts would leave every light a dull grey. `pixels` holds rows of blue,
/// green, red and one unused byte, and `row` is the length of one in bytes.
pub fn columns(pixels: &[u8], width: usize, height: usize, row: usize) -> Screen {
    let mut sums = [[0.0f32; 4]; COLUMNS];
    if width == 0 {
        return DARK;
    }
    // Neighbours are alike, so a few hundred pixels per line tell enough.
    let skip = (width / 480).max(1);
    for line in pixels.chunks(row.max(width * 4)).take(height) {
        for (x, pixel) in line
            .as_chunks::<4>()
            .0
            .iter()
            .take(width)
            .enumerate()
            .step_by(skip)
        {
            let [b, g, r] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
            let vivid = r.max(g).max(b) - r.min(g).min(b);
            let weight = 0.15 + vivid / 255.0;
            let sum = &mut sums[x * COLUMNS / width];
            for (total, value) in sum.iter_mut().zip([r, g, b, 1.0]) {
                *total += value * weight;
            }
        }
    }
    let mut last = Rgb(0, 0, 0);
    sums.map(|[r, g, b, weight]| {
        if weight > 0.0 {
            last = Rgb((r / weight) as u8, (g / weight) as u8, (b / weight) as u8);
        }
        last
    })
}

/// The same for a screen that stands on its side or upside down. Its picture arrives as if it
/// was never turned. `turns` counts quarter turns.
pub fn turned_columns(pixels: &[u8], width: usize, height: usize, row: usize, turns: u8) -> Screen {
    if turns == 0 {
        return columns(pixels, width, height, row);
    }
    let sideways = turns % 2 == 1;
    let (across, down) = if sideways {
        (height, width)
    } else {
        (width, height)
    };
    let mut upright = Vec::with_capacity(across * down * 4);
    for y in 0..down {
        for x in 0..across {
            // Where this spot of the screen is in the picture.
            let (px, py) = match turns {
                1 => (y, height - 1 - x),
                2 => (width - 1 - x, height - 1 - y),
                _ => (width - 1 - y, x),
            };
            let at = py * row + px * 4;
            upright.extend(pixels.get(at..at + 4).unwrap_or(&[0; 4]));
        }
    }
    columns(&upright, across, down, across * 4)
}

/// Moves `shown` towards `goal`, so that a cut in a film becomes a quick fade.
pub fn blend(shown: &mut [[f32; 3]; COLUMNS], goal: &Screen, dt: f64) -> Screen {
    let step = 1.0 - (-dt as f32 / 0.16).exp();
    std::array::from_fn(|i| {
        let Rgb(r, g, b) = goal[i];
        for (now, goal) in shown[i].iter_mut().zip([r, g, b]) {
            *now += (f32::from(goal) - *now) * step;
        }
        let [r, g, b] = shown[i].map(|v| v.round() as u8);
        Rgb(r, g, b)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_follow_the_picture_and_prefer_its_colours() {
        // Half grey, half red at the left; blue at the right; with padding after each row.
        let (width, height, row) = (32, 4, 32 * 4 + 12);
        let mut pixels = vec![0; row * height];
        for y in 0..height {
            for x in 0..width {
                let pixel = match (x < 16, y < 2) {
                    (true, true) => [60, 60, 60, 0],
                    (true, false) => [0, 0, 255, 0],
                    _ => [255, 0, 0, 0],
                };
                pixels[y * row + x * 4..][..4].copy_from_slice(&pixel);
            }
        }
        let screen = columns(&pixels, width, height, row);
        assert!(screen[0].0 > 220 && screen[0].2 < 20, "{:?}", screen[0]);
        assert_eq!(screen[15], Rgb(0, 0, 255));
        // Narrow or missing pictures don't leave holes or crash.
        assert_eq!(columns(&[0, 0, 255, 0], 1, 1, 4), [Rgb(255, 0, 0); COLUMNS]);
        assert_eq!(columns(&[], 0, 0, 0), DARK);
        assert_eq!(columns(&[1, 2], 32, 9, 128), DARK);
    }

    #[test]
    fn lines_are_spread_over_any_screen() {
        for height in [1, 5, 18, 1080, 1440, 2160] {
            let lines = lines(height);
            assert!(
                lines.is_sorted() && *lines.last().unwrap() < height,
                "{height}"
            );
        }
        let lines = lines(1080);
        assert_eq!((lines[0], lines[17]), (30, 1050));
    }

    #[test]
    fn turned_screens_keep_their_left_and_right() {
        // A 2 by 32 picture: red at the top, blue at the bottom.
        let (width, height) = (2, 32);
        let pixel = |i: usize| {
            if i / width < 16 {
                [0, 0, 255, 0]
            } else {
                [255, 0, 0, 0]
            }
        };
        let pixels: Vec<u8> = (0..width * height).flat_map(pixel).collect();
        let ends = |turns| {
            let screen = turned_columns(&pixels, width, height, width * 4, turns);
            (screen[0], screen[15])
        };
        let (red, blue) = (Rgb(255, 0, 0), Rgb(0, 0, 255));
        // Turned clockwise, what was at the top is at the right.
        assert_eq!(ends(1), (blue, red));
        assert_eq!(ends(3), (red, blue));
        assert_eq!(ends(2).0, ends(2).1);
    }

    #[test]
    fn a_cut_becomes_a_quick_fade() {
        let mut shown = [[0.0; 3]; COLUMNS];
        let goal = [Rgb(255, 255, 255); COLUMNS];
        let first = blend(&mut shown, &goal, 1.0 / 30.0);
        assert!(first[0].0 < 60);
        let last = (0..30).map(|_| blend(&mut shown, &goal, 1.0 / 30.0)).last();
        assert!(last.unwrap()[0].0 > 250);
    }
}
