//! The pixel-art desk at the top of the window. The PC's LEDs light the room, so the
//! scene always shows what the real lights are doing.
//!
//! Everything that stays still is painted once. Each LED also gets a map of how strongly
//! it lights every pixel, so drawing a frame is only a weighted sum.

use std::f32::consts::TAU;

use aura::protocol::Rgb;
use eframe::egui::{Color32, ColorImage};

pub const WIDTH: usize = 300;
pub const HEIGHT: usize = 132;
/// Everything important stays inside this width, so narrow windows can crop the sides.
pub const SAFE_WIDTH: usize = 240;
/// Where the PC is, for clicks: left, top, right, bottom.
pub const FANS: [f32; 4] = [172.0, 26.0, 258.0, 70.0];
pub const BOARD: [f32; 4] = [172.0, 70.0, 258.0, 98.0];

/// The PC and a little wall beside it
pub const PC_RIGHT: f32 = 272.0;

pub const BOARD_LEDS: usize = 3;
pub const RING_LEDS: usize = 12;
const LIGHTS: usize = BOARD_LEDS + RING_LEDS;

const DESK: i32 = 101;
const FAN_CENTERS: [(f32, f32); 2] = [(194.0, 49.0), (237.0, 49.0)];
const RING: std::ops::Range<f32> = 14.0..17.2;
const STARS: usize = 34;
/// The bloom is this many times coarser than the scene, which also softens it.
const COARSE: usize = 3;
const BLOOM: [usize; 2] = [WIDTH / COARSE, HEIGHT / COARSE];

type Color = [f32; 3];

fn hex(value: u32) -> Color {
    [16, 8, 0].map(|shift| ((value >> shift) & 0xFF) as f32 / 255.0)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// A repeatable number from 0 to 1.
fn noise(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// The still picture: what each pixel looks like in full light, and what glows by itself.
struct Paint {
    surface: Vec<Color>,
    glow: Vec<Color>,
}

impl Paint {
    fn rect(&mut self, color: u32, x: i32, y: i32, w: i32, h: i32) {
        for py in y..y + h {
            for px in x..x + w {
                self.dot(hex(color), px, py);
            }
        }
    }

    fn dot(&mut self, color: Color, x: i32, y: i32) {
        if let Some(i) = index(x, y) {
            self.surface[i] = color;
            self.glow[i] = [0.0; 3];
        }
    }

    fn lit(&mut self, color: Color, x: i32, y: i32) {
        if let Some(i) = index(x, y) {
            self.surface[i] = [0.0; 3];
            self.glow[i] = color;
        }
    }
}

fn index(x: i32, y: i32) -> Option<usize> {
    let inside = (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y);
    inside.then(|| y as usize * WIDTH + x as usize)
}

pub struct Scene {
    /// The room without any LED light
    dark: Vec<Color>,
    surface: Vec<Color>,
    /// How strongly each LED lights each pixel
    reach: Vec<[f32; LIGHTS]>,
    stars: Vec<(i32, i32, f32)>,
}

impl Scene {
    pub fn new() -> Self {
        let mut paint = Paint {
            surface: vec![[0.0; 3]; WIDTH * HEIGHT],
            glow: vec![[0.0; 3]; WIDTH * HEIGHT],
        };
        room(&mut paint);
        let stars = window(&mut paint);
        desk(&mut paint);
        pc(&mut paint);

        let mut dark = Vec::with_capacity(WIDTH * HEIGHT);
        let mut reach = Vec::with_capacity(WIDTH * HEIGHT);
        for i in 0..WIDTH * HEIGHT {
            let (x, y) = ((i % WIDTH) as f32, (i / WIDTH) as f32);
            // Moonlight falls in from the window onto the desk.
            let moon = (-((x - 92.0) / 62.0).powi(2) - ((y - 88.0) / 46.0).powi(2)).exp();
            let ambient = mix(hex(0x232A44), hex(0x5A6C9C), moon * 0.75);
            dark.push(std::array::from_fn(|c| {
                paint.surface[i][c] * ambient[c] + paint.glow[i][c]
            }));
            reach.push(std::array::from_fn(|light| light_reach(light, x, y)));
        }
        Self {
            dark,
            surface: paint.surface,
            reach,
            stars,
        }
    }

    /// `time` moves the fans, stars and steam.
    pub fn draw(
        &self,
        board: &[Rgb; BOARD_LEDS],
        ring: &[Rgb; RING_LEDS],
        time: f64,
    ) -> ColorImage {
        let lights: [Color; LIGHTS] = std::array::from_fn(|i| {
            let c = if i < BOARD_LEDS {
                board[i]
            } else {
                ring[i - BOARD_LEDS]
            };
            [c.0, c.1, c.2].map(|v| f32::from(v) / 255.0)
        });
        let mut frame: Vec<Color> = self
            .dark
            .iter()
            .zip(&self.surface)
            .zip(&self.reach)
            .map(|((dark, surface), reach)| {
                let mut light = [0.0; 3];
                for (color, strength) in lights.iter().zip(reach) {
                    for c in 0..3 {
                        light[c] += color[c] * strength;
                    }
                }
                std::array::from_fn(|c| dark[c] + surface[c] * light[c])
            })
            .collect();

        self.twinkle(&mut frame, time);
        steam(&mut frame, time);
        for center in FAN_CENTERS {
            fan(&mut frame, center, &lights[BOARD_LEDS..], time);
        }
        for (x, y, color, strength) in board_bar(&lights[..BOARD_LEDS]) {
            emit(&mut frame, x, y, color, strength);
        }

        let pixels = frame
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let [r, g, b] = c.map(|v| dither(v, i % WIDTH, i / WIDTH));
                Color32::from_rgb(r, g, b)
            })
            .collect();
        ColorImage::new([WIDTH, HEIGHT], pixels)
    }

    /// The haze around the LEDs, like light spreading in film. Meant to be added on top of
    /// the scene, smoothly scaled.
    pub fn bloom(board: &[Rgb; BOARD_LEDS], ring: &[Rgb; RING_LEDS]) -> ColorImage {
        let color = |c: &Rgb| [c.0, c.1, c.2].map(|v| f32::from(v) / 255.0);
        let board = board.each_ref().map(color);
        let ring = ring.each_ref().map(color);
        let [width, height] = BLOOM;
        let mut light = vec![[0.0f32; 3]; width * height];
        let rings = FAN_CENTERS.iter().flat_map(|&c| ring_pixels(c, &ring));
        for (x, y, color, strength) in rings.chain(board_bar(&board)) {
            let (x, y) = (x as usize / COARSE, y as usize / COARSE);
            for c in 0..3 {
                light[y * width + x][c] += color[c] * strength / (COARSE * COARSE) as f32;
            }
        }
        // Red spreads furthest in film, which gives bright light a slightly warm edge.
        let spread = [2.5f32, 1.9, 1.7];
        let blurred = blur(&blur(&light, spread, 1, width), spread, width, height);
        let pixels = blurred
            .iter()
            .map(|c| {
                let [r, g, b] = c.map(|v| (v * 150.0).min(255.0) as u8);
                Color32::from_rgba_premultiplied(r, g, b, 0)
            })
            .collect();
        ColorImage::new(BLOOM, pixels)
    }

    fn twinkle(&self, frame: &mut [Color], time: f64) {
        for &(x, y, offset) in &self.stars {
            if let Some(i) = index(x, y) {
                let speed = 0.12 + 0.2 * offset;
                let wave = (TAU * (time as f32 * speed + offset * 7.0)).sin();
                let level = 0.45 + 0.35 * wave * offset;
                frame[i] = mix(frame[i], hex(0xDCEBFF), level);
            }
        }
    }
}

/// Rounds to a few levels in a checked pattern, which gives light a pixel-art edge.
fn dither(value: f32, x: usize, y: usize) -> u8 {
    const BAYER: [[f32; 4]; 4] = [
        [0.0, 8.0, 2.0, 10.0],
        [12.0, 4.0, 14.0, 6.0],
        [3.0, 11.0, 1.0, 9.0],
        [15.0, 7.0, 13.0, 5.0],
    ];
    const LEVELS: f32 = 40.0;
    let level = (value.clamp(0.0, 1.0) * LEVELS + BAYER[y % 4][x % 4] / 16.0).floor();
    (level / LEVELS * 255.0).min(255.0) as u8
}

fn light_reach(light: usize, x: f32, y: f32) -> f32 {
    let spot = |cx: f32, cy: f32, radius: f32| {
        (-((x - cx).powi(2) + (y - cy).powi(2)) / (radius * radius)).exp()
    };
    // The desk mirrors the case, stretched towards the viewer.
    let mirror = |cx: f32, width: f32| {
        let below = y - DESK as f32;
        if below < 0.0 {
            return 0.0;
        }
        (-((x - cx) / width).powi(2) - below / 17.0).exp()
    };
    if light < BOARD_LEDS {
        let cx = 196.0 + light as f32 * 18.0;
        0.95 * spot(cx, 88.0, 13.0) + 0.20 * spot(cx, 92.0, 58.0) + 0.55 * mirror(cx, 15.0)
    } else {
        let angle = ring_angle(light - BOARD_LEDS);
        FAN_CENTERS
            .iter()
            .map(|(cx, cy)| {
                let (lx, ly) = (cx + 15.5 * angle.cos(), cy + 15.5 * angle.sin());
                0.33 * spot(lx, ly, 9.0) + 0.055 * spot(lx, ly, 64.0) + 0.042 * mirror(lx, 24.0)
            })
            .sum()
    }
}

/// The first LED is at the top; the rest follow clockwise.
fn ring_angle(led: usize) -> f32 {
    TAU * (led as f32 / RING_LEDS as f32 - 0.25)
}

fn emit(frame: &mut [Color], x: i32, y: i32, color: Color, strength: f32) {
    if let Some(i) = index(x, y) {
        // A lit LED looks almost white at its centre, but keeps its hue.
        let bright = color.iter().fold(0.0f32, |a, &b| a.max(b));
        let lit = std::array::from_fn(|c| 0.09 + color[c] * 0.82 + 0.16 * bright);
        frame[i] = mix(frame[i], lit, strength);
    }
}

/// The colour between LEDs, where the light of neighbours mixes. `at` counts in LEDs.
fn between(leds: &[Color], at: f32, wraps: bool) -> Color {
    let first = at.floor();
    let t = at - first;
    let last = leds.len() as i32 - 1;
    let led = |i: i32| {
        let i = if wraps {
            i.rem_euclid(last + 1)
        } else {
            i.clamp(0, last)
        };
        leds[i as usize]
    };
    mix(
        led(first as i32),
        led(first as i32 + 1),
        t * t * (3.0 - 2.0 * t),
    )
}

/// Pixels of a fan's light ring, with softened edges: x, y, colour and strength.
fn ring_pixels(
    (cx, cy): (f32, f32),
    ring: &[Color],
) -> impl Iterator<Item = (i32, i32, Color, f32)> {
    let reach = RING.end.ceil() as i32;
    let square = (-reach..=reach).flat_map(move |dy| (-reach..=reach).map(move |dx| (dx, dy)));
    square.filter_map(move |(dx, dy)| {
        let distance = ((dx * dx + dy * dy) as f32).sqrt();
        let turn = (dy as f32).atan2(dx as f32) / TAU + 0.25;
        RING.contains(&distance).then(|| {
            let middle = (RING.start + RING.end) / 2.0;
            let edge = (distance - middle).abs() / (RING.end - middle);
            let color = between(ring, turn * RING_LEDS as f32, true);
            (
                cx as i32 + dx,
                cy as i32 + dy,
                color,
                1.0 - 0.45 * edge * edge,
            )
        })
    })
}

/// Pixels of the board's light bar, which fades out at both ends.
fn board_bar(board: &[Color]) -> impl Iterator<Item = (i32, i32, Color, f32)> {
    const BAR: std::ops::Range<i32> = 187..242;
    let pixels = BAR.flat_map(|x| (88..90).map(move |y| (x, y)));
    pixels.map(move |(x, y)| {
        let color = between(board, (x as f32 - 196.0) / 18.0, false);
        let end = (x - BAR.start + 1).min(BAR.end - x) as f32;
        (x, y, color, (end / 7.0).min(1.0))
    })
}

/// Softens an image along one direction, with its own spread for each colour channel.
/// `step` is the distance between neighbours and `line` how many there are.
fn blur(image: &[Color], spread: Color, step: usize, line: usize) -> Vec<Color> {
    const REACH: i32 = 6;
    let weight = |offset: i32, c: usize| (-((offset as f32) / spread[c]).powi(2) / 2.0).exp();
    let weights: [Color; REACH as usize * 2 + 1] =
        std::array::from_fn(|i| std::array::from_fn(|c| weight(i as i32 - REACH, c)));
    let total: Color = std::array::from_fn(|c| weights.iter().map(|w| w[c]).sum());
    (0..image.len())
        .map(|i| {
            let place = (i / step % line) as i32;
            let mut sum = [0.0; 3];
            for (k, weight) in weights.iter().enumerate() {
                let offset = k as i32 - REACH;
                if (0..line as i32).contains(&(place + offset)) {
                    let near = image[(i as i32 + offset * step as i32) as usize];
                    for c in 0..3 {
                        sum[c] += near[c] * weight[c] / total[c];
                    }
                }
            }
            sum
        })
        .collect()
}

fn fan(frame: &mut [Color], (cx, cy): (f32, f32), ring: &[Color], time: f64) {
    for (x, y, color, strength) in ring_pixels((cx, cy), ring) {
        emit(frame, x, y, color, strength);
    }
    let spin = (time * 0.9).fract() as f32;
    let reach = RING.end.ceil() as i32;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (x, y) = (cx as i32 + dx, cy as i32 + dy);
            let distance = ((dx * dx + dy * dy) as f32).sqrt();
            let turn = (dy as f32).atan2(dx as f32) / TAU + 0.25;
            if distance < RING.start
                && distance > 4.0
                && let Some(i) = index(x, y)
            {
                // Seven curved blades.
                let blade = ((turn + distance * 0.011 - spin) * 7.0).rem_euclid(1.0);
                let shade = if blade < 0.62 {
                    1.12 - blade * 0.7
                } else {
                    0.34
                };
                frame[i] = frame[i].map(|v| v * shade);
            }
        }
    }
}

fn steam(frame: &mut [Color], time: f64) {
    for i in 0..13 {
        let rise = ((time * 0.16) as f32 + i as f32 / 13.0).fract();
        let sway = (TAU * (rise * 1.3 + i as f32 * 0.21)).sin() * (1.0 + 3.0 * rise);
        let (x, y) = (145 + sway.round() as i32, 90 - (rise * 21.0) as i32);
        if let Some(i) = index(x, y) {
            let fade = (rise * 6.0).min(1.0) * (1.0 - rise) * 0.3;
            frame[i] = mix(frame[i], hex(0xC9D4EA), fade);
        }
    }
}

fn room(p: &mut Paint) {
    for y in 0..HEIGHT as i32 {
        for x in 0..WIDTH as i32 {
            // Wide wall boards with a little grain.
            let seam = x % 25 == 0;
            let grain = 0.045 * (noise(x / 2, y / 9) - 0.5) + 0.03 * noise(x / 25, 3);
            let base = if seam { hex(0x55505F) } else { hex(0x8A8494) };
            p.dot(base.map(|v| v + grain), x, y);
        }
    }
    // A shelf with books and a small plant above the PC.
    p.rect(0x7A5A48, 176, 15, 80, 3);
    p.rect(0x4A3530, 176, 18, 80, 1);
    let books = [
        (0xB0584E, 4, 11),
        (0xD9A25F, 3, 9),
        (0x5F8D8A, 5, 12),
        (0x7F6BA8, 3, 10),
        (0xC7C0B0, 4, 11),
        (0x466A94, 4, 8),
    ];
    let mut x = 182;
    for (color, w, h) in books {
        p.rect(color, x, 15 - h, w, h);
        p.rect(0xE8D9B8, x, 15 - h + 2, w, 1);
        x += w + 1;
    }
    p.rect(0xB46A4A, 236, 9, 9, 6);
    p.rect(0xD08660, 235, 8, 11, 2);
    for (dx, h) in [(-5, 3), (-3, 6), (-1, 8), (1, 7), (3, 5), (5, 2)] {
        for k in 0..h {
            let lean = dx * (k + 2) / 7;
            p.rect(
                if k % 3 == 0 { 0x7FB47A } else { 0x4F8A5B },
                240 + lean,
                7 - k,
                2,
                1,
            );
        }
    }
}

/// Returns the stars, which twinkle.
fn window(p: &mut Paint) -> Vec<(i32, i32, f32)> {
    let (left, top, right, bottom) = (38, 8, 130, 84);
    let ridge = |x: i32, height: f32, seed: f32| {
        let x = x as f32;
        height
            + 5.0 * (x * 0.071 + seed).sin()
            + 3.0 * (x * 0.17 + seed * 2.0).sin()
            + 1.4 * (x * 0.41 + seed).sin()
    };
    for y in top..bottom {
        for x in left..right {
            let t = (y - top) as f32 / (bottom - top) as f32;
            let sky = if t < 0.55 {
                mix(hex(0x0D1433), hex(0x2A2F66), t / 0.55)
            } else {
                mix(hex(0x2A2F66), hex(0xA0607E), ((t - 0.55) / 0.35).min(1.0))
            };
            let moon = (((x - 108) * (x - 108) + (y - 26) * (y - 26)) as f32).sqrt();
            let mut color = mix(sky, hex(0x93A9E6), 0.42 * (-moon / 15.0).exp());
            if moon < 7.4 {
                let crater = noise(x / 2, y / 2) > 0.72;
                color = hex(if crater { 0xC9D3EA } else { 0xF1F0E4 });
            }
            let y = y as f32;
            if y > ridge(x, 57.0, 1.0) {
                color = mix(hex(0x4A4777), hex(0x6B5480), (y - 57.0) / 20.0);
            }
            if y > ridge(x, 66.0, 4.2) {
                color = hex(0x292C55);
            }
            p.lit(color, x, y as i32);
        }
    }
    // Pines along the bottom.
    for i in 0..15 {
        let cx = left + 2 + i * 6 + (noise(i, 1) * 4.0) as i32;
        let height = 11 + (noise(i, 2) * 15.0) as i32;
        for k in 0..height {
            let half = (k * 5 / height) - (k % 3 == 0) as i32;
            for x in (cx - half).max(left)..=(cx + half).min(right - 1) {
                let edge = x == cx - half;
                p.lit(
                    hex(if edge { 0x1C2B4C } else { 0x101A33 }),
                    x,
                    bottom - height + k,
                );
            }
        }
    }
    // The frame, with a cross bar and a sill.
    for (x, y, w, h) in [
        (left - 4, top - 4, right - left + 8, 4),
        (left - 4, top, 4, bottom - top),
        (right, top, 4, bottom - top),
        (83, top, 3, bottom - top),
        (left, 40, right - left, 2),
    ] {
        p.rect(0x8C6654, x, y, w, h);
        p.rect(0xB08468, x, y, w, 1);
    }
    p.rect(0xA87C62, left - 7, bottom, right - left + 14, 4);
    p.rect(0x5C4238, left - 7, bottom + 4, right - left + 14, 1);

    (0..STARS as i32)
        .map(|i| {
            let x = left + 1 + (noise(i, 11) * (right - left - 2) as f32) as i32;
            let y = top + 1 + (noise(i, 12) * 38.0) as i32;
            (x, y, noise(i, 13))
        })
        .filter(|&(x, y, _)| {
            let bar = (82..=86).contains(&x) || (39..=42).contains(&y);
            !bar && (x - 108).pow(2) + (y - 26).pow(2) > 110
        })
        .collect()
}

fn desk(p: &mut Paint) {
    for y in DESK..HEIGHT as i32 {
        for x in 0..WIDTH as i32 {
            let plank = (y - DESK) / 9;
            let grain = noise(x / 7 + plank * 31, y) * 0.1 + noise(x / 23, y / 2) * 0.05;
            let seam = (y - DESK) % 9 == 8;
            let base = if seam { hex(0x5B3D34) } else { hex(0x96684F) };
            p.dot(base.map(|v| v - 0.07 + grain), x, y);
        }
    }
    p.rect(0xC08C68, 0, DESK, WIDTH as i32, 1);
    // A stack of books, an open notebook and a mug.
    for (i, (color, x, w)) in [(0x54789C, 42, 32), (0xB65F50, 45, 28), (0xD6A766, 43, 26)]
        .into_iter()
        .enumerate()
    {
        let y = 100 - i as i32 * 4;
        p.rect(color, x, y, w, 4);
        p.rect(0xE9DCC0, x + w - 3, y + 1, 3, 2);
        p.rect(0x3A2C30, x, y + 3, w, 1);
    }
    for row in 0..9 {
        let x = 88 - row / 2;
        p.rect(0xE6D6B4, x, 107 + row, 18, 1);
        p.rect(0xF3E7CB, x + 19, 107 + row, 18, 1);
        p.rect(0x8E6E54, x + 18, 107 + row, 1, 1);
        if row % 2 == 1 && row < 8 {
            p.rect(0xA89678, x + 2, 107 + row, 12, 1);
            p.rect(0xA89678, x + 21, 107 + row, 9 + row % 3, 1);
        }
    }
    p.rect(0xD9775A, 139, 93, 13, 12);
    p.rect(0xF09A78, 139, 93, 13, 1);
    p.rect(0xA9543F, 149, 95, 3, 10);
    p.rect(0x3B2320, 141, 94, 9, 1);
    p.rect(0xD9775A, 152, 96, 3, 1);
    p.rect(0xD9775A, 154, 97, 1, 4);
    p.rect(0xA9543F, 152, 101, 3, 1);
}

fn pc(p: &mut Paint) {
    // Case, feet and the inside behind the glass.
    p.rect(0x3A3D49, 166, 24, 98, 77);
    p.rect(0x6B7081, 166, 24, 98, 1);
    p.rect(0x565A69, 166, 25, 1, 75);
    p.rect(0x23252E, 170, 101, 10, 3);
    p.rect(0x23252E, 250, 101, 10, 3);
    p.rect(0x70757F, 170, 28, 90, 70);
    // Motherboard with traces, heatsinks and memory.
    p.rect(0x4B5560, 174, 30, 82, 60);
    for y in 31..89 {
        for x in 175..255 {
            if noise(x / 5, y) > 0.86 || noise(x, y / 5) > 0.9 {
                p.dot(hex(0x68747E), x, y);
            }
        }
    }
    p.rect(0x8C939F, 176, 31, 40, 3);
    for x in (177..215).step_by(3) {
        p.rect(0x5A606C, x, 31, 1, 3);
    }
    for x in [213, 217] {
        p.rect(0xA7ADB9, x, 35, 3, 28);
        p.rect(0x5A606C, x, 37, 3, 1);
        p.rect(0x5A606C, x, 60, 3, 1);
    }
    for (cx, cy) in FAN_CENTERS {
        for dy in -20..=20 {
            for dx in -20i32..=20 {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                let color = match d {
                    d if d < 4.0 => 0xA2A8B4,
                    d if d < RING.end => 0x7E8592,
                    d if d < 19.0 => 0x2E313B,
                    _ => continue,
                };
                p.dot(hex(color), cx as i32 + dx, cy as i32 + dy);
            }
        }
    }
    // Graphics card.
    p.rect(0x9BA2AF, 178, 73, 72, 10);
    p.rect(0xC8CDD6, 178, 73, 72, 1);
    p.rect(0x5D636F, 178, 82, 72, 1);
    for x in (182..246).step_by(4) {
        p.rect(0x6C7380, x, 76, 2, 4);
    }
    // Strip that holds the motherboard LEDs.
    p.rect(0x2B2E37, 186, 87, 56, 4);
    // Glass edge and a soft diagonal reflection.
    p.rect(0x8890A2, 170, 28, 90, 1);
    p.rect(0x8890A2, 170, 97, 90, 1);
    for y in 29..97 {
        for band in [0, 1, 2, 3, 9, 10] {
            if let Some(i) = index(252 - (y - 29) / 2 + band - 6, y)
                && y < 66
            {
                p.surface[i] = p.surface[i].map(|v| v + 0.05);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Rgb = Rgb(0, 0, 0);

    fn average(image: &ColorImage) -> [f32; 3] {
        let mut sum = [0.0; 3];
        for p in image.pixels() {
            for (s, v) in sum.iter_mut().zip([p.r(), p.g(), p.b()]) {
                *s += f32::from(v);
            }
        }
        sum.map(|s| s / image.pixels().len() as f32)
    }

    #[test]
    fn leds_light_the_room_in_their_color() {
        let scene = Scene::new();
        let dark = average(&scene.draw(&[BLACK; 3], &[BLACK; 12], 0.0));
        let red = average(&scene.draw(&[BLACK; 3], &[Rgb(255, 0, 0); 12], 0.0));
        let blue = average(&scene.draw(&[Rgb(0, 0, 255); 3], &[BLACK; 12], 0.0));
        assert!(
            red[0] > dark[0] + 10.0 && red[2] < dark[2] + 5.0,
            "{dark:?} {red:?}"
        );
        assert!(
            blue[2] > dark[2] + 3.0 && blue[0] < dark[0] + 3.0,
            "{dark:?} {blue:?}"
        );
    }

    /// Writes scenes for a look: SCENE_OUT=folder cargo test --release scene -- --ignored
    #[test]
    #[ignore]
    fn preview() {
        let out = std::env::var("SCENE_OUT").unwrap();
        let scene = Scene::new();
        let rainbow = [
            Rgb(255, 0, 0),
            Rgb(255, 128, 0),
            Rgb(255, 255, 0),
            Rgb(128, 255, 0),
            Rgb(0, 255, 0),
            Rgb(0, 255, 128),
            Rgb(0, 255, 255),
            Rgb(0, 128, 255),
            Rgb(0, 0, 255),
            Rgb(128, 0, 255),
            Rgb(255, 0, 255),
            Rgb(255, 0, 128),
        ];
        let looks = [
            ("off", [BLACK; 3], [BLACK; 12]),
            ("rainbow", [rainbow[0], rainbow[4], rainbow[8]], rainbow),
            ("orange", [Rgb(255, 128, 0); 3], [Rgb(255, 128, 0); 12]),
            ("cyan", [Rgb(140, 0, 255); 3], [Rgb(0, 200, 255); 12]),
        ];
        for (name, board, ring) in looks {
            let image = scene.draw(&board, &ring, 1.0);
            let mut ppm = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
            image
                .pixels()
                .iter()
                .for_each(|p| ppm.extend([p.r(), p.g(), p.b()]));
            std::fs::write(format!("{out}/scene-{name}.ppm"), ppm).unwrap();
        }
        let start = std::time::Instant::now();
        for i in 0..200 {
            std::hint::black_box(scene.draw(&[rainbow[0]; 3], &rainbow, f64::from(i)));
        }
        println!("frame: {:?}", start.elapsed() / 200);
    }

    #[test]
    fn neighbouring_leds_mix_and_the_ring_closes() {
        let leds = [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(between(&leds, 1.0, true), leds[1]);
        assert_eq!(between(&leds, 0.5, true), [0.5, 0.0, 0.0]);
        assert_eq!(between(&leds, 2.5, true), [0.5, 0.0, 0.5]);
        assert_eq!(between(&leds, 2.5, false), leds[2]);
    }

    #[test]
    fn bloom_is_only_there_when_leds_are_lit() {
        let sum =
            |image: ColorImage| -> u32 { image.pixels().iter().map(|p| u32::from(p.r())).sum() };
        assert_eq!(sum(Scene::bloom(&[BLACK; 3], &[BLACK; 12])), 0);
        assert!(sum(Scene::bloom(&[BLACK; 3], &[Rgb(255, 0, 0); 12])) > 1000);
    }
}
