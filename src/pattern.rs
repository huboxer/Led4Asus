//! Per-LED patterns. The controller can't run these itself, so the app draws each frame.
//! `effects` holds how each one looks.

use std::f64::consts::TAU;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::effects::{self, Colors, Palette, Style};
use crate::protocol::{Effect, MAX_ARGB_LEDS, Rgb};
use crate::senses::Input;

/// In the order of the gallery. Saved by name, so the order can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
pub enum Pattern {
    RainbowFlow,
    TwoColorWave,
    Aurora,
    Tide,
    LavaLamp,
    Plasma,
    Sunrise,
    Comet,
    Scanner,
    MeteorShower,
    Orbit,
    Radar,
    Twinkle,
    Fireflies,
    Fire,
    Candle,
    Raindrops,
    Storm,
    DigitalRain,
    Fireworks,
    Heartbeat,
    Beacon,
    Bounce,
    Stacker,
    Chomper,
    PingPong,
    BeatPulse,
    Equalizer,
    SoundMeter,
    SoundWaves,
    BassBloom,
    Stardust,
    Duet,
    ScreenColors,
    CountLeds,
    /// White, for the light check
    Solid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    /// What the PC is playing
    Sound,
    /// What is on the screen
    Screen,
}

impl Pattern {
    pub fn label(self) -> &'static str {
        match self {
            Pattern::RainbowFlow => "Rainbow flow",
            Pattern::TwoColorWave => "Two-colour wave",
            Pattern::Comet => "Comet",
            Pattern::Scanner => "Scanner",
            Pattern::Twinkle => "Twinkle",
            Pattern::Fire => "Fire",
            Pattern::Aurora => "Aurora",
            Pattern::Tide => "Tide",
            Pattern::LavaLamp => "Lava lamp",
            Pattern::Plasma => "Plasma",
            Pattern::Sunrise => "Sunrise",
            Pattern::MeteorShower => "Meteor shower",
            Pattern::Orbit => "Orbit",
            Pattern::Radar => "Radar",
            Pattern::Fireflies => "Fireflies",
            Pattern::Candle => "Candle",
            Pattern::Raindrops => "Raindrops",
            Pattern::Storm => "Storm",
            Pattern::DigitalRain => "Digital rain",
            Pattern::Fireworks => "Fireworks",
            Pattern::Heartbeat => "Heartbeat",
            Pattern::Beacon => "Beacon",
            Pattern::Bounce => "Bounce",
            Pattern::Stacker => "Stacker",
            Pattern::Chomper => "Chomper",
            Pattern::PingPong => "Ping pong",
            Pattern::BeatPulse => "Beat pulse",
            Pattern::Equalizer => "Equalizer",
            Pattern::SoundMeter => "Sound meter",
            Pattern::SoundWaves => "Sound waves",
            Pattern::BassBloom => "Bass bloom",
            Pattern::Stardust => "Stardust",
            Pattern::Duet => "Duet",
            Pattern::ScreenColors => "Screen colours",
            Pattern::CountLeds => "Count LEDs",
            Pattern::Solid => "Solid",
        }
    }

    /// What it needs to know about the PC, if anything.
    pub fn sense(self) -> Option<Sense> {
        match self {
            Pattern::BeatPulse
            | Pattern::Equalizer
            | Pattern::SoundMeter
            | Pattern::SoundWaves
            | Pattern::BassBloom
            | Pattern::Stardust
            | Pattern::Duet => Some(Sense::Sound),
            Pattern::ScreenColors => Some(Sense::Screen),
            _ => None,
        }
    }

    pub fn moves(self) -> bool {
        !self.is_tool()
    }

    /// For setting up rather than for looking at.
    pub fn is_tool(self) -> bool {
        matches!(self, Pattern::CountLeds | Pattern::Solid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Live {
    /// `None` leaves the header to the controller's own effects
    pub pattern: Option<Pattern>,
    pub second: Rgb,
    pub leds: u8,
    /// Percent
    pub speed: u16,
    #[serde(default)]
    pub style: Style,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            pattern: None,
            second: Rgb(0, 0, 255),
            leds: 60,
            speed: 100,
            style: Style::default(),
        }
    }
}

impl Live {
    /// The same as `frame_with`, but music and the screen are made up.
    pub fn frame(&self, phase: f64, color: Rgb) -> Vec<Rgb> {
        let input = Input::pretend(self.pattern.unwrap_or(Pattern::Solid), phase);
        self.frame_with(phase, color, &input)
    }

    /// Screen colours of each LED. `phase` is the running time in seconds, scaled by speed.
    pub fn frame_with(&self, phase: f64, color: Rgb, input: &Input) -> Vec<Rgb> {
        let count = usize::from(self.leds).clamp(1, MAX_ARGB_LEDS);
        match self.pattern {
            None => vec![Rgb(0, 0, 0); count],
            Some(pattern) => {
                let colors = self.colors(color);
                effects::frame(pattern, phase, count, &self.style, colors, input)
            }
        }
    }

    /// Where the colours come from, or `None` without a pattern.
    pub fn palette(&self) -> Option<Palette> {
        self.pattern
            .map(|p| self.style.palette.unwrap_or(p.palette()))
    }

    /// What it draws with when `first` is the user's main colour.
    pub fn colors(&self, first: Rgb) -> Colors {
        Colors {
            palette: self.palette().unwrap_or(Palette::Mine),
            first,
            second: self.second,
        }
    }
}

/// Roughly what the controller's own effects look like, for the preview. The controller
/// draws them itself and can't report its timing, so the real lights will differ a little.
pub fn built_in_frame(effect: Option<Effect>, t: f64, count: usize, color: Rgb) -> Vec<Rgb> {
    let n = count.max(1) as f64;
    let breath = 0.5 - 0.5 * (TAU * t / 4.0).cos();
    let led = |i: usize| {
        let x = i as f64;
        let behind = |speed: f64| ((t * speed).fract() * n - x).rem_euclid(n) / n;
        let block = |speed: f64| if behind(speed) < 0.3 { 1.0 } else { 0.0 };
        let ripple = |t: f64| hue((x - (n - 1.0) / 2.0).abs() / n - t * 0.3);
        match effect {
            None => Rgb(0, 0, 0),
            Some(Effect::Static) => color,
            Some(Effect::Breathing) => dim(color, breath),
            Some(Effect::Flashing) => dim(color, if t.fract() < 0.5 { 1.0 } else { 0.0 }),
            Some(Effect::Cycle) => hue(t / 8.0),
            Some(Effect::Rainbow) => hue(x / n - t * 0.25),
            Some(Effect::CycleBreathing) => dim(hue((t / 4.0).floor() * 0.17), breath),
            Some(Effect::ChaseFade) => dim(color, 1.0 - behind(0.6) * 2.2),
            Some(Effect::CycleChaseFade) => dim(hue(t / 8.0), 1.0 - behind(0.6) * 2.2),
            Some(Effect::Chase) => dim(color, block(0.6)),
            Some(Effect::CycleChase) => dim(hue(t / 8.0), block(0.6)),
            Some(Effect::CycleWave) => {
                let wave = 0.55 + 0.45 * (TAU * (x / n - t * 0.4)).sin();
                dim(hue(t / 10.0 + 0.3 * x / n), wave)
            }
            Some(Effect::RainbowPulse) => dim(hue(x / n - t * 0.2), 1.0 - behind(0.5) * 1.4),
            Some(Effect::Flicker) => {
                let on = random(i, (t * 6.0) as u64) > 0.6;
                dim(hue(random(i, 9)), if on { 1.0 } else { 0.05 })
            }
            Some(Effect::GentleTransition) => {
                let step = (t / 3.0).floor();
                let fade = (t / 3.0 - step).powi(2);
                mix(hue(step * 0.21), hue((step + 1.0) * 0.21), fade)
            }
            Some(Effect::WavePropagation) => ripple(t),
            Some(Effect::WavePropagationPause) => ripple(t.floor() + (t.fract() * 2.0).min(1.0)),
            Some(Effect::RedPulse) => dim(Rgb(255, 0, 0), breath * breath),
        }
    };
    (0..count).map(led).collect()
}

pub(crate) fn mix(a: Rgb, b: Rgb, amount: f64) -> Rgb {
    let amount = amount.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * amount).round();
    Rgb(
        channel(a.0, b.0) as u8,
        channel(a.1, b.1) as u8,
        channel(a.2, b.2) as u8,
    )
}

pub(crate) fn dim(color: Rgb, brightness: f64) -> Rgb {
    mix(Rgb(0, 0, 0), color, brightness)
}

/// A fully saturated colour; `turn` wraps around at 1.
pub(crate) fn hue(turn: f64) -> Rgb {
    let channel = |offset: f64| {
        let distance = ((turn + offset).rem_euclid(1.0) * 6.0 - 3.0).abs();
        ((distance - 1.0).clamp(0.0, 1.0) * 255.0).round() as u8
    };
    Rgb(channel(0.0), channel(2.0 / 3.0), channel(1.0 / 3.0))
}

/// A repeatable number from 0 to 1 (SplitMix64).
pub(crate) fn random(led: usize, salt: u64) -> f64 {
    let mut z = (led as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(salt.wrapping_mul(0xD1B5_4A32_D192_ED03))
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) as f64 / u64::MAX as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb(255, 0, 0);

    fn live(pattern: Pattern, leds: u8) -> Live {
        Live {
            pattern: Some(pattern),
            leds,
            ..Default::default()
        }
    }

    #[test]
    fn every_pattern_draws_any_strip_length() {
        for &pattern in Pattern::value_variants() {
            for leds in [0, 1, 2, 7, 120, 255] {
                for phase in [0.0, 0.3, 12.7, 1e6] {
                    let frame = live(pattern, leds).frame(phase, RED);
                    assert_eq!(frame.len(), usize::from(leds).clamp(1, 120));
                }
            }
        }
    }

    #[test]
    fn moving_patterns_differ_along_the_strip_and_over_time() {
        for pattern in Pattern::value_variants().iter().copied() {
            if pattern == Pattern::Solid {
                continue;
            }
            let now = live(pattern, 30).frame(1.3, RED);
            assert!(now.iter().any(|c| *c != now[0]), "{pattern:?}");
            let later = live(pattern, 30).frame(1.92, RED);
            assert_eq!(now != later, pattern.moves(), "{pattern:?}");
        }
    }

    #[test]
    fn built_in_previews_move_unless_static() {
        let effects = Effect::value_variants().iter().copied().map(Some);
        for effect in std::iter::once(None).chain(effects) {
            let frames: Vec<_> = (0..40)
                .map(|i| built_in_frame(effect, f64::from(i) * 0.13, 12, RED))
                .collect();
            assert!(frames.iter().all(|f| f.len() == 12));
            let moves = frames.iter().any(|f| *f != frames[0]);
            assert_eq!(moves, effect.is_some_and(Effect::moves), "{effect:?}");
        }
    }

    #[test]
    fn hue_goes_red_green_blue() {
        assert_eq!(hue(0.0), RED);
        assert_eq!(hue(1.0 / 3.0), Rgb(0, 255, 0));
        assert_eq!(hue(-1.0 / 3.0), Rgb(0, 0, 255));
    }

    #[test]
    fn counting_marks_the_last_led() {
        let frame = live(Pattern::CountLeds, 25).frame(0.0, RED);
        assert_eq!(frame[24], RED);
        assert_eq!((frame[9], frame[19]), (Rgb(0, 0, 255), Rgb(0, 0, 255)));
        assert_eq!(frame.iter().filter(|c| **c == RED).count(), 1);
    }
}
