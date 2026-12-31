//! How each live effect looks. Everything here is worked out from the time alone, without
//! any memory of earlier frames, so another program can carry on at the same spot.
//!
//! Strips are often short: a fan has about 12 LEDs, a board 3. There, a shape that moves one
//! LED at a time looks like stutter, so every effect has to follow these rules:
//!
//! - Places and times are fractions. Never round them to an LED or to a step in time.
//! - Moving shapes fade in and out over `soft` LEDs, also at the front. An LED never
//!   switches, it always passes through the shades in between.
//! - Something new starts dark or outside the strip, and is gone before it starts again.
//! - Speeds are low enough for an LED to take several frames to light up.
//!
//! The test `lights_change_gradually` measures this for every effect. Those that follow music
//! may change faster, because a beat that fades in slowly comes too late.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::pattern::{Pattern, dim, hue, mix, random};
use crate::protocol::Rgb;
use crate::senses::Input;

const BLACK: Rgb = Rgb(0, 0, 0);
const WHITE: Rgb = Rgb(255, 255, 255);

/// Where an effect takes its colours from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Palette {
    /// The colours that the user picked
    Mine,
    Rainbow,
    Sunset,
    Embers,
    Forest,
    Aurora,
    Ocean,
    Ice,
    Neon,
    Candy,
    Arcade,
}

impl Palette {
    pub const ALL: [Palette; 11] = [
        Palette::Mine,
        Palette::Rainbow,
        Palette::Sunset,
        Palette::Embers,
        Palette::Forest,
        Palette::Aurora,
        Palette::Ocean,
        Palette::Ice,
        Palette::Neon,
        Palette::Candy,
        Palette::Arcade,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Palette::Mine => "My colours",
            Palette::Rainbow => "Rainbow",
            Palette::Sunset => "Sunset",
            Palette::Embers => "Embers",
            Palette::Forest => "Forest",
            Palette::Aurora => "Aurora",
            Palette::Ocean => "Ocean",
            Palette::Ice => "Ice",
            Palette::Neon => "Neon",
            Palette::Candy => "Candy",
            Palette::Arcade => "Arcade",
        }
    }

    /// Strong colours, because LEDs wash pale ones out. The last one leads back to the first.
    fn stops(self) -> &'static [Rgb] {
        match self {
            Palette::Mine | Palette::Rainbow => &[],
            Palette::Sunset => &[
                Rgb(255, 45, 0),
                Rgb(255, 130, 0),
                Rgb(255, 40, 110),
                Rgb(120, 25, 255),
            ],
            Palette::Embers => &[
                Rgb(255, 24, 0),
                Rgb(255, 100, 0),
                Rgb(255, 175, 20),
                Rgb(150, 14, 0),
            ],
            Palette::Forest => &[
                Rgb(0, 130, 30),
                Rgb(20, 210, 60),
                Rgb(165, 235, 0),
                Rgb(0, 175, 120),
            ],
            Palette::Aurora => &[
                Rgb(0, 255, 120),
                Rgb(0, 215, 200),
                Rgb(50, 90, 255),
                Rgb(165, 30, 255),
            ],
            Palette::Ocean => &[
                Rgb(0, 25, 205),
                Rgb(0, 100, 255),
                Rgb(0, 210, 255),
                Rgb(0, 235, 180),
            ],
            Palette::Ice => &[
                Rgb(235, 250, 255),
                Rgb(140, 215, 255),
                Rgb(35, 125, 255),
                Rgb(110, 185, 255),
            ],
            Palette::Neon => &[Rgb(255, 0, 190), Rgb(125, 0, 255), Rgb(0, 225, 255)],
            Palette::Candy => &[
                Rgb(255, 60, 150),
                Rgb(255, 140, 205),
                Rgb(110, 205, 255),
                Rgb(170, 110, 255),
            ],
            Palette::Arcade => &[
                Rgb(255, 210, 0),
                Rgb(255, 0, 0),
                Rgb(255, 80, 170),
                Rgb(0, 230, 255),
                Rgb(255, 120, 0),
            ],
        }
    }
}

/// Percent, for `Style::size`.
pub const SIZES: std::ops::RangeInclusive<u16> = 25..=300;

/// How the user has adjusted an effect. The defaults show it as it was designed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    /// `None` for the effect's own colours
    pub palette: Option<Palette>,
    /// Percent. What it changes depends on the effect.
    pub size: u16,
    pub reverse: bool,
    /// Both halves of the strip show the same
    pub mirror: bool,
    /// Fills the dark parts
    pub background: Option<Rgb>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            palette: None,
            size: 100,
            reverse: false,
            mirror: false,
            background: None,
        }
    }
}

/// The colours that an effect draws with.
#[derive(Clone, Copy)]
pub struct Colors {
    pub palette: Palette,
    pub first: Rgb,
    pub second: Rgb,
}

impl Colors {
    /// A colour from the whole range. It repeats smoothly after each whole number.
    pub fn at(&self, place: f64) -> Rgb {
        let place = place.rem_euclid(1.0);
        match self.palette {
            Palette::Rainbow => hue(place),
            Palette::Mine => mix(self.first, self.second, 0.5 - 0.5 * (TAU * place).cos()),
            ready => {
                let stops = ready.stops();
                let at = place * stops.len() as f64;
                let (from, to) = (at as usize % stops.len(), (at as usize + 1) % stops.len());
                mix(stops[from], stops[to], at.fract())
            }
        }
    }

    /// The main colour. Only ready-made palettes let it wander.
    fn main(&self, place: f64) -> Rgb {
        match self.palette {
            Palette::Mine => self.first,
            _ => self.at(place),
        }
    }

    /// One of the user's two colours, or the same distance apart in a palette.
    fn pair(&self, second: bool, place: f64) -> Rgb {
        match (self.palette, second) {
            (Palette::Mine, false) => self.first,
            (Palette::Mine, true) => self.second,
            _ => self.at(place + if second { 0.5 } else { 0.0 }),
        }
    }
}

/// Moves a colour away from grey, or towards it if `amount` is below 1.
fn vivid(Rgb(r, g, b): Rgb, amount: f64) -> Rgb {
    let grey = (f64::from(r) + f64::from(g) + f64::from(b)) / 3.0;
    let move_away = |v: u8| (grey + (f64::from(v) - grey) * amount).clamp(0.0, 255.0) as u8;
    Rgb(move_away(r), move_away(g), move_away(b))
}

/// Adds light, as two lamps on the same spot would.
fn add(a: Rgb, b: Rgb) -> Rgb {
    Rgb(
        a.0.saturating_add(b.0),
        a.1.saturating_add(b.1),
        a.2.saturating_add(b.2),
    )
}

fn sum(lights: impl Iterator<Item = Rgb>) -> Rgb {
    lights.fold(BLACK, add)
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Brightness at a distance from a soft light that reaches `width` far.
fn glow(distance: f64, width: f64) -> f64 {
    smooth(1.0 - distance.abs() / width)
}

/// How many LEDs a moving edge is spread over. Less on a strip so short that it would be
/// all edge.
fn soft(n: f64) -> f64 {
    (n / 10.0).max((n * 0.45).clamp(1.2, 2.5))
}

/// A light that fades in over `front` and leaves a tail. `behind` is how far it has passed.
fn trail(behind: f64, tail: f64, front: f64) -> f64 {
    if behind < 0.0 {
        glow(behind, front)
    } else {
        (1.0 - behind / tail).max(0.0)
    }
}

/// The same for a light that goes round and round. It is just about to come back at the end
/// of each lap.
fn lap_trail(behind: f64, lap: f64, tail: f64, front: f64) -> f64 {
    trail(behind, tail, front).max(trail(behind - lap, tail, front))
}

/// Random hills that change slowly along both directions, from 0 to 1.
fn noise(x: f64, y: f64) -> f64 {
    let (column, row) = (x.floor(), y.floor());
    let corner = |dx: f64, dy: f64| {
        let place = (column + dx + 10_000.0).max(0.0) as usize;
        random(place, (row + dy + 10_000.0).max(0.0) as u64)
    };
    let (across, down) = (smooth(x - column), smooth(y - row));
    let blend = |a: f64, b: f64, t: f64| a + (b - a) * t;
    blend(
        blend(corner(0.0, 0.0), corner(1.0, 0.0), across),
        blend(corner(0.0, 1.0), corner(1.0, 1.0), across),
        down,
    )
}

/// Splits time into rounds: which one it is, and how far along, from 0 to 1.
fn round(time: f64) -> (u64, f64) {
    ((time.floor() + 1000.0).max(0.0) as u64, time - time.floor())
}

/// Which adjustments make a difference to an effect.
impl Pattern {
    /// The colours it was designed with.
    pub fn palette(self) -> Palette {
        match self {
            Pattern::RainbowFlow | Pattern::Fireworks | Pattern::Stacker => Palette::Rainbow,
            Pattern::Aurora => Palette::Aurora,
            Pattern::Tide | Pattern::Raindrops | Pattern::Storm => Palette::Ocean,
            Pattern::LavaLamp | Pattern::Sunrise => Palette::Sunset,
            Pattern::Plasma => Palette::Neon,
            Pattern::Fire | Pattern::Candle => Palette::Embers,
            Pattern::MeteorShower => Palette::Ice,
            Pattern::Radar | Pattern::Fireflies | Pattern::DigitalRain => Palette::Forest,
            Pattern::Bounce => Palette::Candy,
            Pattern::Chomper => Palette::Arcade,
            Pattern::BeatPulse | Pattern::SoundWaves => Palette::Neon,
            Pattern::Equalizer | Pattern::SoundMeter => Palette::Rainbow,
            Pattern::BassBloom => Palette::Sunset,
            Pattern::Stardust => Palette::Ice,
            Pattern::Duet => Palette::Aurora,
            _ => Palette::Mine,
        }
    }

    /// Whether the user can choose its colours.
    pub fn takes_colors(self) -> bool {
        self != Pattern::ScreenColors
    }

    /// Whether its speed makes a difference.
    pub fn has_speed(self) -> bool {
        !matches!(self, Pattern::SoundMeter | Pattern::ScreenColors)
    }

    /// Whether it needs both of the user's colours, or only the first.
    pub fn takes_second_color(self) -> bool {
        !matches!(
            self,
            Pattern::Comet
                | Pattern::Scanner
                | Pattern::MeteorShower
                | Pattern::Twinkle
                | Pattern::Fireflies
                | Pattern::Candle
                | Pattern::DigitalRain
                | Pattern::Heartbeat
        ) && !self.is_tool()
            && self.takes_colors()
    }

    /// What `Style::size` changes, if anything.
    pub fn size_label(self) -> Option<&'static str> {
        Some(match self {
            Pattern::RainbowFlow
            | Pattern::TwoColorWave
            | Pattern::Aurora
            | Pattern::Tide
            | Pattern::Plasma => "Stretch",
            Pattern::Comet | Pattern::MeteorShower | Pattern::Orbit => "Tail",
            Pattern::Scanner => "Width",
            Pattern::LavaLamp => "Blobs",
            Pattern::Twinkle => "Glow",
            Pattern::Fire => "Heat",
            Pattern::Candle => "Flicker",
            Pattern::Fireflies | Pattern::Raindrops => "Amount",
            Pattern::Radar => "Echoes",
            Pattern::Storm => "Lightning",
            Pattern::DigitalRain => "Spacing",
            Pattern::Fireworks => "Bursts",
            Pattern::Bounce => "Balls",
            Pattern::Stacker => "Blocks",
            Pattern::Chomper => "Size",
            Pattern::PingPong => "Paddles",
            Pattern::SoundMeter => "Reach",
            Pattern::SoundWaves => "Stretch",
            Pattern::BassBloom => "Spread",
            Pattern::Stardust => "Density",
            Pattern::Duet => "Width",
            Pattern::ScreenColors => "Colour",
            Pattern::Sunrise
            | Pattern::Heartbeat
            | Pattern::Beacon
            | Pattern::BeatPulse
            | Pattern::Equalizer
            | Pattern::CountLeds
            | Pattern::Solid => return None,
        })
    }

    pub fn has_direction(self) -> bool {
        matches!(
            self,
            Pattern::RainbowFlow
                | Pattern::TwoColorWave
                | Pattern::Tide
                | Pattern::Sunrise
                | Pattern::Comet
                | Pattern::MeteorShower
                | Pattern::Radar
                | Pattern::DigitalRain
                | Pattern::Fireworks
                | Pattern::Bounce
                | Pattern::Stacker
                | Pattern::Chomper
                | Pattern::Equalizer
                | Pattern::SoundMeter
                | Pattern::SoundWaves
                | Pattern::Duet
                | Pattern::ScreenColors
        )
    }

    pub fn can_mirror(self) -> bool {
        !self.is_tool() && !matches!(self, Pattern::Heartbeat | Pattern::BassBloom)
    }

    /// Whether it leaves LEDs dark, which a background can fill.
    pub fn has_dark_parts(self) -> bool {
        matches!(
            self,
            Pattern::Comet
                | Pattern::Scanner
                | Pattern::MeteorShower
                | Pattern::Orbit
                | Pattern::Radar
                | Pattern::Twinkle
                | Pattern::Fireflies
                | Pattern::DigitalRain
                | Pattern::Raindrops
                | Pattern::Fireworks
                | Pattern::Heartbeat
                | Pattern::Beacon
                | Pattern::Bounce
                | Pattern::Stacker
                | Pattern::Chomper
                | Pattern::PingPong
                | Pattern::Equalizer
                | Pattern::SoundMeter
                | Pattern::SoundWaves
                | Pattern::BassBloom
                | Pattern::Stardust
                | Pattern::Duet
        )
    }
}

/// A background at full strength would hide the effect.
const BACKGROUND: f64 = 0.4;

/// One frame with the user's adjustments.
pub fn frame(
    pattern: Pattern,
    time: f64,
    count: usize,
    style: &Style,
    colors: Colors,
    input: &Input,
) -> Vec<Rgb> {
    if pattern.is_tool() {
        return draw(pattern, time, count, 1.0, colors, input);
    }
    let size = f64::from(style.size.clamp(*SIZES.start(), *SIZES.end())) / 100.0;
    let mirror = style.mirror && pattern.can_mirror();
    let drawn = if mirror { count.div_ceil(2) } else { count };
    let mut leds = draw(pattern, time, drawn, size, colors, input);
    if style.reverse {
        leds.reverse();
    }
    if mirror {
        leds = (0..count).map(|i| leds[i.min(count - 1 - i)]).collect();
    }
    if let Some(background) = style.background.filter(|_| pattern.has_dark_parts()) {
        for led in &mut leds {
            let level = f64::from(led.0.max(led.1).max(led.2)) / 255.0;
            *led = add(*led, dim(background, BACKGROUND * (1.0 - level)));
        }
    }
    leds
}

/// One frame of `count` LEDs. `size` is 1 as designed.
fn draw(
    pattern: Pattern,
    time: f64,
    count: usize,
    size: f64,
    colors: Colors,
    input: &Input,
) -> Vec<Rgb> {
    let n = count as f64;
    let t = time;
    let c = &colors;
    let edge = soft(n);
    // `x` counts LEDs and `u` runs from 0 to 1 along the strip.
    let each = |led: &dyn Fn(usize, f64, f64) -> Rgb| -> Vec<Rgb> {
        (0..count)
            .map(|i| led(i, i as f64, (i as f64 + 0.5) / n))
            .collect()
    };
    match pattern {
        // Never fully dark, so that silence doesn't look like something is broken.
        Pattern::BeatPulse => {
            let beat = f64::from(input.sound.beat);
            each(&|_, _, u| dim(c.at(t * 0.05 + u * 0.2), 0.1 + 0.9 * beat))
        }
        Pattern::Equalizer => each(&|_, _, u| {
            let level = input.sound.band(u);
            dim(c.at(u * 0.8 + t * 0.02), 0.05 + 0.95 * level)
        }),
        Pattern::SoundMeter => {
            // It can leap far, so its end is wide.
            let edge = (edge * 1.8).max(n * 0.38);
            let reach = f64::from(input.sound.level) * size * (n + edge);
            each(&|_, x, u| dim(c.at(u * 0.5), 0.05 + 0.95 * smooth((reach - x) / edge)))
        }
        Pattern::SoundWaves => each(&|_, _, u| {
            let beat = input.sound.earlier(u * 0.9 / size);
            dim(c.at(t * 0.05 - u * 0.4), 0.05 + 0.95 * beat)
        }),
        Pattern::BassBloom => {
            // A warm core swells with sustained bass. Kicks send a second colour
            // out to both ends, arriving later the further they travel.
            let bass = input.sound.band(0.08);
            let reach = (0.18 + 0.72 * bass) * size.sqrt();
            each(&|_, _, u| {
                let radius = (2.0 * u - 1.0).abs();
                let core = glow(radius, reach + edge / n) * bass;
                let ring = input.sound.earlier(radius * 0.55 / size.sqrt());
                let light = mix(c.pair(false, t * 0.04), c.pair(true, t * 0.04), radius);
                dim(light, 0.04 + 0.96 * core.max(ring))
            })
        }
        Pattern::Stardust => {
            // Each star hears a different part of the treble. The haze below
            // them responds to lower notes, even between cymbal hits.
            let haze = input.sound.band(0.25);
            each(&|i, _, u| {
                let high = input.sound.band(0.68 + 0.32 * random(i, 17));
                let star = noise(i as f64 * 3.0, t * 1.6);
                let shine = smooth((star - 0.72 + 0.35 * size.sqrt()) / 0.44) * high.sqrt();
                let sky = 0.04 + 0.55 * haze * noise(3.0 * u, t * 0.35);
                add(dim(c.pair(true, 0.0), sky), dim(c.pair(false, 0.0), shine))
            })
        }
        Pattern::Duet => {
            // Two spotlights pass through each other. Each listens to its own
            // instrument range and their colours add where they meet.
            let position = 0.42 * (TAU * t * 0.17).sin();
            let width = edge * 0.72 + n * 0.22 * size;
            let low = 0.05 + 0.95 * input.sound.band(0.10);
            let high = 0.05 + 0.95 * input.sound.band(0.85);
            each(&|_, _, u| {
                let spot = |at| glow((u - 0.5 - at) * n, width);
                add(
                    dim(c.pair(false, 0.0), low * spot(position)),
                    dim(c.pair(true, 0.0), high * spot(-position)),
                )
            })
        }
        Pattern::ScreenColors => {
            let screen = &input.screen;
            each(&|_, _, u| {
                let at = (u * screen.len() as f64 - 0.5).clamp(0.0, (screen.len() - 1) as f64);
                let next = (at as usize + 1).min(screen.len() - 1);
                vivid(mix(screen[at as usize], screen[next], at.fract()), size)
            })
        }
        Pattern::RainbowFlow => each(&|_, x, _| c.at(x / n / size - t * 0.25)),
        Pattern::TwoColorWave => each(&|_, x, _| {
            let turn = 2.0 * x / n / size - t * 0.4;
            match c.palette {
                Palette::Mine => mix(c.first, c.second, 0.5 + 0.5 * (TAU * turn).sin()),
                _ => c.at(0.5 * turn),
            }
        }),
        Pattern::Comet => each(&|_, x, _| {
            let behind = (t * 0.45 * n - x).rem_euclid(n);
            let tail = (n / 2.6 * size).max(1.5).min(n.max(1.5));
            // Just ahead of the head, so it has the colour of the head.
            let place = if behind > n - edge {
                behind - n
            } else {
                behind
            };
            let color = c.main(t * 0.07 - place / n * 0.5);
            dim(color, lap_trail(behind, n, tail, edge))
        }),
        Pattern::Scanner => each(&|_, x, _| {
            let sweep = 0.5 - 0.5 * (TAU * t * 0.2).cos();
            let width = (edge.max(n / 7.0) * size).max(1.2);
            dim(c.main(t * 0.06), glow(sweep * (n - 1.0) - x, width))
        }),
        Pattern::Twinkle => each(&|i, _, _| {
            let rate = 0.2 + 0.32 * random(i, 1);
            let light = (TAU * (t * rate + random(i, 2))).sin().max(0.0);
            dim(c.main(random(i, 4)), 0.12 + 0.88 * light.powf(4.0 / size))
        }),
        Pattern::Fire => each(&|_, x, _| {
            // Large flames with smaller ones on top, all rising along the strip.
            let flames = 0.62 * noise(x * 0.5 - t * 0.9, t * 1.3)
                + 0.38 * noise(x * 0.9 - t * 1.7, t * 2.1 + 40.0);
            let heat = smooth((flames - 0.2) / 0.6).powf(1.0 / size);
            match c.palette {
                Palette::Embers => mix(Rgb(130, 20, 0), Rgb(255, 170, 30), heat),
                _ => dim(c.at(heat * 0.5), 0.3 + 0.7 * heat),
            }
        }),
        Pattern::Aurora => each(&|_, _, u| {
            let curtain = noise(u * 4.2 / size + t * 0.2, t * 0.4);
            let color = c.at(noise(u * 1.4 / size - t * 0.05, t * 0.11 + 50.0) * 1.3 + t * 0.02);
            dim(color, 0.14 + 0.86 * smooth(curtain * 1.8 - 0.15))
        }),
        Pattern::Tide => each(&|_, _, u| {
            let swell = (TAU * (u * 1.2 / size - t * 0.2)).sin();
            let chop = (TAU * (u * 2.3 / size + t * 0.13)).sin();
            let height = 0.5 + 0.33 * swell + 0.17 * chop;
            let water = dim(c.at(0.55 * height), 0.16 + 0.84 * height.powf(1.6));
            mix(water, WHITE, 0.55 * smooth(height * 5.0 - 3.9))
        }),
        Pattern::LavaLamp => each(&|_, _, u| {
            let width = (0.13 * size).max(1.2 / n);
            let blobs: f64 = (0..3)
                .map(|k| {
                    let k = f64::from(k);
                    let place = 0.5 + 0.55 * (t * (0.2 + 0.06 * k) + k * 2.1).sin();
                    (-((u - place) / width).powi(2)).exp()
                })
                .sum();
            let heat = smooth(blobs * 0.9);
            dim(c.at(0.27 * heat), 0.2 + 0.8 * heat)
        }),
        Pattern::Plasma => each(&|_, _, u| {
            let u = u / size;
            let waves = (TAU * u * 1.1 + t * 0.9).sin()
                + (TAU * u * 1.9 - t * 0.6 + 1.7).sin()
                + (t * 0.5 + 2.5 * (t * 0.2 + u * 4.0).sin()).sin();
            c.at(waves / 6.0 + t * 0.04)
        }),
        Pattern::Sunrise => each(&|_, _, u| {
            const SKY: [Rgb; 6] = [
                Rgb(6, 8, 52),
                Rgb(64, 16, 104),
                Rgb(205, 34, 50),
                Rgb(255, 105, 10),
                Rgb(255, 175, 60),
                Rgb(255, 225, 165),
            ];
            let day = 0.5 - 0.5 * (TAU * (t / 36.0 - u * 0.09)).cos();
            match c.palette {
                Palette::Sunset => {
                    let at = day * (SKY.len() - 1) as f64;
                    let from = (at as usize).min(SKY.len() - 2);
                    mix(SKY[from], SKY[from + 1], at - from as f64)
                }
                _ => dim(c.at(day * 0.5), 0.12 + 0.88 * day),
            }
        }),
        Pattern::Fireflies => {
            let flies = ((n / 5.0 * size).round() as usize).clamp(1, 40);
            let flies: Vec<_> = (0..flies)
                .map(|k| {
                    let life = 3.0 + 3.0 * random(k, 11);
                    let (id, age) = round(t / life + random(k, 12));
                    let drift = (random(k, id * 3 + 1) - 0.5) * n * 0.25 * age;
                    let place = random(k, id * 3) * (n - 1.0) + drift;
                    let color = dim(c.main(random(k, id * 3 + 2)), (PI * age).sin().powi(2));
                    (place, color)
                })
                .collect();
            each(&|_, x, _| {
                sum(flies
                    .iter()
                    .map(|(place, color)| dim(*color, glow(x - place, 2.0))))
            })
        }
        Pattern::Candle => each(&|_, x, u| {
            let breeze = noise(t * 2.3, 3.0);
            let flutter = noise(t * 5.0 + u * 1.5, 9.0);
            let own = noise(t * 3.0, 20.0 + x * 0.7);
            let level = 1.0 - size.min(2.0) * (0.24 * breeze + 0.14 * flutter + 0.1 * own);
            match c.palette {
                Palette::Embers => dim(mix(Rgb(255, 82, 4), Rgb(255, 158, 58), level), level),
                _ => dim(c.main(0.1 * level + t * 0.02), level),
            }
        }),
        Pattern::MeteorShower => {
            let tail = (n * 0.34 * size).max(2.0);
            let meteors = [0, 1, 2].map(|k| {
                let pace = 0.11 + 0.026 * k as f64;
                let (id, age) = round(t * pace + random(k, 21) + k as f64 * 0.31);
                // Slower and faster ones, with a wait before the next.
                let way = (n + tail + 2.0 * edge) * (1.05 + 0.3 * random(k, id * 2));
                (age * way - edge, c.main(random(k, id * 2 + 1)), id as f64)
            });
            each(&|_, x, _| {
                sum(meteors.iter().map(|(head, color, id)| {
                    let behind = head - x;
                    // The tail crumbles more towards its end.
                    let crumble = 0.7 * noise(x * 0.9 + id * 3.0, t * 2.2);
                    let light = trail(behind, tail, edge).powf(1.2)
                        * (1.0 - crumble * smooth(behind / tail * 2.0));
                    mix(dim(*color, light), WHITE, 0.25 * glow(behind, edge))
                }))
            })
        }
        Pattern::Orbit => {
            let tail = (0.34 * n * size).max(1.5).min(n.max(1.5));
            each(&|_, x, _| {
                let one = (t * 0.32 * n - x).rem_euclid(n);
                let two = (x + t * 0.25 * n).rem_euclid(n);
                let light = |behind| lap_trail(behind, n, tail, edge).powf(1.2);
                add(
                    dim(c.pair(false, t * 0.04), light(one)),
                    dim(c.pair(true, t * 0.04), light(two)),
                )
            })
        }
        Pattern::Radar => each(&|i, _, u| {
            let (turn, behind) = round(t * 0.3 - u);
            let front = edge / n;
            let beam = lap_trail(behind, 1.0, 0.42, front).powf(1.6);
            // What this turn found fades while the next one is already coming.
            let found = |turn: u64| random(i, turn * 5 + 3) < (1.6 / n * size).min(0.6);
            let echo = |turn, behind| {
                if found(turn) {
                    trail(behind, 1.0, front).powi(2)
                } else {
                    0.0
                }
            };
            mix(
                dim(c.pair(false, 0.22), 0.07 + 0.83 * beam),
                c.pair(true, 0.0),
                echo(turn, behind).max(echo(turn + 1, behind - 1.0)),
            )
        }),
        Pattern::Heartbeat => each(&|_, _, u| {
            let beat = (t * 0.7 - (u - 0.5).abs() * 0.12).rem_euclid(1.0);
            let bump = |start: f64, fall: f64| {
                let age = beat - start;
                if age < 0.0 {
                    glow(age, 0.21)
                } else {
                    (-age * fall).exp()
                }
            };
            let light = bump(0.22, 8.0).max(0.65 * bump(0.5, 7.0));
            dim(c.main(t * 0.03), 0.07 + 0.93 * light)
        }),
        Pattern::Beacon => each(&|_, _, u| {
            let side = |second: bool| {
                let turn = TAU * t * 0.5 + if second { PI } else { 0.0 };
                let half = if second { u } else { 1.0 - u };
                turn.sin().max(0.0).powf(1.5) * smooth(half * 3.0 - 1.0)
            };
            let one = dim(c.pair(false, 0.0), side(false));
            add(one, dim(c.pair(true, 0.0), side(true)))
        }),
        Pattern::DigitalRain => {
            let gap = ((n / 2.4).max(8.0) * size).max(3.0);
            let front = edge.min(gap * 0.6);
            each(&|_, x, _| {
                let passed = (t * (4.0 + 0.09 * n) - x) / gap + 1e4;
                let (drop, behind) = (passed.floor() as usize, passed.fract() * gap);
                let light = |drop: usize, behind: f64| {
                    let length = gap * (0.5 + 0.45 * random(drop, 31));
                    let shimmer = 0.45 * noise(x * 0.9, t * 2.6);
                    let light = trail(behind, length, front).powf(1.4)
                        * (1.0 - shimmer * smooth(behind / 2.0));
                    let color = dim(c.main(0.3 + 0.35 * random(drop, 32)), light);
                    mix(color, WHITE, 0.55 * glow(behind, front * 0.8))
                };
                add(light(drop, behind), light(drop + 1, behind - gap))
            })
        }
        Pattern::Raindrops => {
            let drops = ((n / 5.0 * size).round() as usize).clamp(1, 40);
            let reach = (n * 0.16).clamp(1.6, 7.0);
            let drops: Vec<_> = (0..drops)
                .map(|k| {
                    let life = 2.8 + 1.8 * random(k, 41);
                    let (id, age) = round(t / life + random(k, 42));
                    let place = random(k, id * 2) * (n - 1.0);
                    let fade = 1.5 * smooth(age * 4.5) * (1.0 - age).powi(2);
                    let ring = dim(c.at(random(k, id * 2 + 1)), fade);
                    let splash = dim(WHITE, 0.5 * glow(age - 0.16, 0.16));
                    (place, age * reach, ring, splash)
                })
                .collect();
            let water = dim(c.at(0.0), 0.06);
            each(&|_, x, _| {
                let rings = drops.iter().map(|(place, radius, ring, splash)| {
                    let distance = (x - place).abs();
                    add(
                        dim(*ring, glow(distance - radius, 2.0)),
                        dim(*splash, glow(distance, 2.0)),
                    )
                });
                add(water, sum(rings))
            })
        }
        Pattern::Storm => each(&|_, _, u| {
            let cloud = noise(u * 2.5 + t * 0.3, t * 0.4);
            let sky = dim(c.at(0.35 * cloud), 0.12 + 0.45 * cloud);
            let (id, age) = round(t * 0.55);
            // Not every round brings a flash, so that they stay a surprise.
            if random(1, id) > 0.75 * size {
                return sky;
            }
            let age = age / 0.55 - random(2, id) * 0.4;
            // It swells up fast but not at once. A second, weaker stroke follows.
            let stroke = |age: f64| smooth(age / 0.26) * (-(age - 0.26).max(0.0) * 5.0).exp();
            let after = stroke(age).max(0.7 * stroke(age - 0.4)) * smooth((1.4 - age) * 5.0);
            let place = random(3, id);
            let bolt = 0.35 + 0.65 * glow(u - place, 0.45);
            mix(sky, Rgb(222, 232, 255), after * bolt)
        }),
        Pattern::Fireworks => {
            const CLIMB: f64 = 0.36;
            let rockets = [0, 1].map(|k: usize| {
                let (id, age) = round(t * 0.22 + k as f64 * 0.47);
                let seed = id * 2 + k as u64;
                let target = (0.3 + 0.6 * random(5, seed)) * (n - 1.0);
                (age, seed as f64, target, c.at(random(6, seed)))
            });
            each(&|_, x, _| {
                sum(rockets.iter().map(|&(age, seed, target, color)| {
                    // The rocket slows down on its way, and goes out as it bursts.
                    let climb = 1.0 - (1.0 - (age / CLIMB).min(1.0)).powf(1.5);
                    let place = climb * (target + edge) - edge;
                    let burst = ((age - CLIMB) / (1.0 - CLIMB)).max(0.0);
                    let glowing = 0.5 * glow(x - place, edge) * (1.0 - smooth(burst * 9.0));
                    let rocket = dim(Rgb(255, 170, 90), glowing);

                    let spread = n * 0.3 * size * (1.0 - (1.0 - burst).powi(3)) + 1.5;
                    let inside = glow((x - target).abs() - spread * 0.5, spread * 0.6 + 1.0);
                    let glitter = burst * 0.8 * noise(x * 0.9 + seed * 5.0, t * 3.0);
                    let rise = smooth(burst * 9.0);
                    let light = rise * inside * (1.0 - burst).powf(1.6) * (1.0 - glitter);
                    let flash = rise * glow(x - target, edge) * (-burst * 9.0).exp();
                    add(rocket, mix(dim(color, light), WHITE, 0.9 * flash))
                }))
            })
        }
        Pattern::Bounce => {
            let width = ((edge * 1.1).max(n / 7.0) * size).max(1.1);
            each(&|_, x, _| {
                sum((0..3).map(|k| {
                    let high = [1.0, 0.72, 0.46][k];
                    // A real ball needs the square root of the height.
                    let age = (t * 0.14 / f64::sqrt(high) + k as f64 * 0.3).rem_euclid(1.0);
                    let place = high * 4.0 * age * (1.0 - age) * (n - 1.0);
                    let color = match c.palette {
                        Palette::Mine => mix(c.first, c.second, k as f64 / 2.0),
                        _ => c.at(k as f64 / 3.0),
                    };
                    dim(color, glow(x - place, width))
                }))
            })
        }
        Pattern::Stacker => stacker(t, count, size, c),
        Pattern::Chomper => chomper(t, count, size, c),
        Pattern::PingPong => {
            let paddle = (n / 10.0 * size).max(1.0).min(n / 3.0);
            // The rally speeds up and slows down.
            let play = t * 0.2 + 0.08 * (t * 0.6).sin();
            let ball = (1.0 - (play.rem_euclid(1.0) * 2.0 - 1.0).abs()).clamp(0.0, 1.0);
            each(&|_, x, _| {
                let place = paddle - 0.5 + ball * (n - 2.0 * paddle);
                let hit = |near: f64| 0.4 + 0.6 * smooth(1.0 - near * 5.0);
                let paddles = if x < paddle {
                    dim(c.pair(false, 0.0), hit(ball))
                } else if x >= n - paddle {
                    dim(c.pair(true, 0.0), hit(1.0 - ball))
                } else {
                    BLACK
                };
                add(paddles, dim(WHITE, glow(x - place, edge)))
            })
        }
        Pattern::Solid => vec![WHITE; count],
        Pattern::CountLeds => each(&|i, _, _| match i + 1 {
            last if last == count => Rgb(255, 0, 0),
            tenth if tenth % 10 == 0 => Rgb(0, 0, 255),
            _ => Rgb(90, 90, 90),
        }),
    }
}

/// Blocks slide in one by one and pile up until the strip is full.
fn stacker(t: f64, count: usize, size: f64, c: &Colors) -> Vec<Rgb> {
    const FULL: f64 = 1.2;
    const FADE: f64 = 1.4;
    let n = count as f64;
    let edge = soft(n);
    let block = (n / 6.0 * size).round().clamp(1.0, n);
    let blocks = (n / block).ceil() as usize;
    let speed = n * 0.5;
    // Seconds for a block to get to its place. Later ones have less far to go.
    let start = n + edge;
    let takes = |j: usize| (start - j as f64 * block) / speed;
    let total: f64 = (0..blocks).map(takes).sum();
    let (id, age) = round(t / (total + FULL + FADE));
    let mut left = age * (total + FULL + FADE);

    let mut leds = vec![BLACK; count];
    for j in 0..blocks {
        if left <= 0.0 {
            break;
        }
        let place = (start - left * speed).max(j as f64 * block);
        let color = c.at(j as f64 / blocks as f64 * 0.8 + random(7, id));
        // Each block covers what is below, so nothing changes at the moment it lands.
        for (i, led) in leds.iter_mut().enumerate() {
            let x = i as f64;
            let outside = (place - x).max(x - (place + block - 1.0)).max(0.0);
            *led = mix(*led, color, glow(outside, edge));
        }
        left -= takes(j);
    }
    let fade = 1.0 - smooth((left - FULL) / FADE);
    leds.iter().map(|led| dim(*led, fade)).collect()
}

/// A hungry dot eats its way along the strip with ghosts behind it, then chases them back.
fn chomper(t: f64, count: usize, size: f64, c: &Colors) -> Vec<Rgb> {
    let n = count as f64;
    let edge = soft(n);
    let width = (edge * 0.75 * size).max(1.1);
    let gap = width * 1.7;
    let ghosts = (count / 6).clamp(1, 4);
    let offset = |k: usize| gap * (k as f64 + 1.15);
    // Everyone runs off the end before they turn round.
    let line = offset(ghosts - 1);
    let run = n + 2.0 * width + line;
    let speed = 2.6 + 0.17 * n;
    let (lap, age) = round(t * speed / run);
    let back = lap % 2 != 0;
    let hero = if back {
        n + width + line - age * run
    } else {
        age * run - width
    };
    let mouth = 0.84 + 0.16 * (TAU * t * 1.6).cos();
    // The dots come back while the hero starts over.
    let dots = if back { 0.0 } else { smooth(age * run / speed) };
    let dot_gap = (n / 14.0).max(3.0);
    let led = |i: usize| {
        let x = i as f64;
        let dot = 0.5 + 0.5 * (TAU * x / dot_gap).cos();
        let ahead = smooth((x - hero) / edge);
        let food = dim(Rgb(96, 76, 60), dots * ahead * (0.2 + 0.8 * dot));
        // They are always on the side that the hero came from or runs to.
        let crowd = (0..ghosts).map(|k| {
            let color = match (back, c.palette) {
                (true, _) => Rgb(25, 45, 255),
                (false, Palette::Mine) => c.second,
                (false, _) => c.at((k + 1) as f64 / 5.0),
            };
            dim(color, glow(x - (hero - offset(k)), width))
        });
        let hero = dim(c.pair(false, 0.0), mouth * glow(x - hero, width));
        add(add(food, hero), sum(crowd))
    };
    (0..count).map(led).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::{Live, Sense};
    use clap::ValueEnum;

    const ORANGE: Rgb = Rgb(255, 128, 0);
    const TIMES: [f64; 6] = [0.0, 0.4, 3.3, 47.9, 1234.5, 1e6];

    fn effects() -> impl Iterator<Item = Pattern> {
        Pattern::value_variants()
            .iter()
            .copied()
            .filter(|p| !p.is_tool())
    }

    fn live(pattern: Pattern, leds: u8, style: Style) -> Live {
        Live {
            pattern: Some(pattern),
            leds,
            style,
            ..Default::default()
        }
    }

    /// Whether changing the style or colours changes any of a few hundred frames.
    fn differs(a: Live, b: Live, colors: [Rgb; 2]) -> bool {
        (0..300).any(|i| {
            let t = f64::from(i) * 0.11;
            a.frame(t, colors[0]) != b.frame(t, colors[1])
        })
    }

    #[test]
    fn music_changes_the_lights_even_when_animation_time_is_fixed() {
        let mut input = Input::pretend(Pattern::BeatPulse, 0.0);
        input.sound = crate::sound::Sound::SILENCE;
        let mut playing = input;
        playing.sound = crate::sound::Sound::pretend(0.12);
        for pattern in effects().filter(|p| p.sense() == Some(Sense::Sound)) {
            for count in [3, 12, 60] {
                let effect = live(pattern, count, Style::default());
                let dark = effect.frame_with(1.0, ORANGE, &input);
                let lit = effect.frame_with(1.0, ORANGE, &playing);
                assert_ne!(dark, lit, "{pattern:?} with {count} LEDs");
            }
        }
    }

    #[test]
    fn every_adjustment_works_at_any_length() {
        for pattern in effects() {
            for leds in [1, 2, 3, 12, 120] {
                for size in [0, 25, 100, 300, u16::MAX] {
                    for (reverse, mirror) in [(false, false), (true, true)] {
                        for palette in Palette::ALL {
                            let style = Style {
                                palette: Some(palette),
                                size,
                                reverse,
                                mirror,
                                background: mirror.then_some(ORANGE),
                            };
                            for t in TIMES {
                                let frame = live(pattern, leds, style).frame(t, ORANGE);
                                assert_eq!(frame.len(), usize::from(leds));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Short strips show every jump. See the rules at the top of this file.
    #[test]
    fn lights_change_gradually() {
        for pattern in effects() {
            // Longer strips have more LEDs to cross in the same time.
            for (leds, most) in [(3, 0.2), (6, 0.2), (12, 0.2), (60, 0.35), (120, 0.35)] {
                let most = if pattern.sense() == Some(Sense::Sound) {
                    0.5
                } else {
                    most
                };
                let live = live(pattern, leds, Style::default());
                let mut last = live.frame(0.0, ORANGE);
                for i in 1..9000 {
                    let t = f64::from(i) / 30.0;
                    let now = live.frame(t, ORANGE);
                    let jump = last
                        .iter()
                        .zip(&now)
                        .map(|(a, b)| {
                            let (r, g) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
                            r.max(g).max(a.2.abs_diff(b.2))
                        })
                        .max()
                        .map_or(0.0, |jump| f64::from(jump) / 255.0);
                    assert!(
                        jump <= most,
                        "{pattern:?}, {leds} LEDs at {t:.2}: {jump:.2}"
                    );
                    last = now;
                }
            }
        }
    }

    /// The window only offers what these say, so they have to be right.
    #[test]
    fn offered_adjustments_change_the_lights_and_others_are_not_offered() {
        for pattern in effects() {
            let plain = Style::default();
            let original = live(pattern, 12, plain);
            let changes = |style| differs(original, live(pattern, 12, style), [ORANGE; 2]);
            // Blocks can't get smaller than one LED, so this needs a longer strip.
            let long = |size| {
                let sized = live(pattern, 60, Style { size, ..plain });
                differs(live(pattern, 60, plain), sized, [ORANGE; 2])
            };
            let sized = pattern.size_label().is_some();
            assert_eq!((long(25), long(300)), (sized, sized), "{pattern:?}");
            let size = 300;
            assert_eq!(changes(Style { size, ..plain }), sized, "{pattern:?}");
            if pattern.has_direction() {
                let reverse = true;
                assert!(changes(Style { reverse, ..plain }), "{pattern:?}");
            }
            if pattern.can_mirror() {
                let mirror = true;
                assert!(changes(Style { mirror, ..plain }), "{pattern:?}");
            }
            let background = Some(Rgb(0, 0, 255));
            let filled = changes(Style {
                background,
                ..plain
            });
            assert_eq!(filled, pattern.has_dark_parts(), "{pattern:?}");
        }
    }

    #[test]
    fn my_colours_use_exactly_what_the_window_asks_for() {
        for pattern in effects().filter(|p| p.takes_colors()) {
            let palette = Some(Palette::Mine);
            let mine = live(
                pattern,
                12,
                Style {
                    palette,
                    ..Default::default()
                },
            );
            let green = Rgb(0, 255, 0);
            assert!(differs(mine, mine, [ORANGE, green]), "{pattern:?}");
            let second = Live {
                second: green,
                ..mine
            };
            let used = differs(mine, second, [ORANGE; 2]);
            assert_eq!(used, pattern.takes_second_color(), "{pattern:?}");
        }
    }

    #[test]
    fn mirrored_strips_are_symmetrical() {
        for pattern in effects().filter(|p| p.can_mirror()) {
            let mirror = true;
            for leds in [3, 12, 60] {
                let style = Style {
                    mirror,
                    ..Default::default()
                };
                let mut frame = live(pattern, leds, style).frame(7.7, ORANGE);
                let same = frame.clone();
                frame.reverse();
                assert_eq!(frame, same, "{pattern:?}");
            }
        }
    }

    #[test]
    fn settings_from_before_styles_look_the_same() {
        let old = "(pattern:Some(Comet),second:(0,0,255),leds:12,speed:150)";
        let live: Live = ron::from_str(old).unwrap();
        assert_eq!(live.style, Style::default());
        assert_eq!(live.palette(), Some(Palette::Mine));
    }

    #[test]
    fn palettes_repeat_without_a_seam() {
        for palette in Palette::ALL {
            let colors = Colors {
                palette,
                first: ORANGE,
                second: Rgb(0, 0, 255),
            };
            assert_eq!(colors.at(0.0), colors.at(1.0), "{palette:?}");
            let Rgb(r, g, b) = colors.at(0.9999);
            let start = colors.at(0.0);
            let close = |a: u8, b: u8| a.abs_diff(b) <= 2;
            assert!(close(r, start.0) && close(g, start.1) && close(b, start.2));
        }
    }
}
