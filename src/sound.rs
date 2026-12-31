//! Turns what the PC is playing into a few numbers that effects can follow. The sound itself
//! is never kept, only how loud each range of it is.

use std::f64::consts::TAU;

/// Ranges from deep to high, about an octave apart.
pub const BANDS: usize = 8;
const CENTERS: [f64; BANDS] = [55., 110., 220., 450., 900., 1800., 3600., 8000.];

/// Seconds between the entries of `Sound::wave`.
const STEP: f64 = 0.025;
const WAVE: usize = 80;

/// Everything runs from 0 to 1 and adapts to the volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub bands: [f32; BANDS],
    pub level: f32,
    /// Jumps up with each drum beat and falls slowly
    pub beat: f32,
    /// Earlier values of `beat`, newest first
    wave: [f32; WAVE],
    /// Seconds since the newest one
    since: f64,
}

impl Sound {
    pub const SILENCE: Sound = Sound {
        bands: [0.0; BANDS],
        level: 0.0,
        beat: 0.0,
        wave: [0.0; WAVE],
        since: 0.0,
    };

    /// The loudness at a place from 0, deep, to 1, high.
    pub fn band(&self, place: f64) -> f64 {
        between(&self.bands, place.clamp(0.0, 1.0) * (BANDS - 1) as f64)
    }

    /// What `beat` was some seconds ago.
    pub fn earlier(&self, age: f64) -> f64 {
        if age < self.since {
            let part = age / self.since;
            return f64::from(self.beat) * (1.0 - part) + f64::from(self.wave[0]) * part;
        }
        between(&self.wave, (age - self.since) / STEP)
    }

    /// A made-up song, for previews.
    pub fn pretend(time: f64) -> Sound {
        const RISE: f64 = 0.12;
        let beat = |t: f64| {
            let since = (t * 1.9).rem_euclid(1.0) / 1.9;
            // The previous beat hasn't quite faded when the next one comes.
            let rise = (since / RISE).min(1.0);
            let end = ((RISE - 1.0 / 1.9) / 0.2).exp();
            (end * (1.0 - rise) + rise * (-(since - RISE).max(0.0) / 0.2).exp()) as f32
        };
        let melody = |i: usize| {
            let i = i as f64;
            let slow = (time * (0.9 + i * 0.23) + i * 1.7).sin();
            0.45 + 0.3 * slow + 0.15 * (time * (2.6 - i * 0.2) + i).sin()
        };
        let mut bands = std::array::from_fn(|i| melody(i) as f32);
        bands[0] = beat(time);
        bands[1] = bands[1] * 0.5 + bands[0] * 0.5;
        Sound {
            bands,
            level: (0.25 + 0.28 * beat(time) + 0.3 * melody(3) as f32).min(1.0),
            beat: beat(time),
            wave: std::array::from_fn(|i| beat(time - i as f64 * STEP)),
            since: 0.0,
        }
    }
}

fn between(values: &[f32], at: f64) -> f64 {
    let at = at.clamp(0.0, (values.len() - 1) as f64);
    let next = (at as usize + 1).min(values.len() - 1);
    let (a, b) = (f64::from(values[at as usize]), f64::from(values[next]));
    a + (b - a) * at.fract()
}

/// Lets each range of sound through on its own. Two filters in a row keep them apart. Kept
/// as arrays over the ranges, which the processor can work through several at a time.
struct Filters {
    b0: [f64; BANDS],
    a1: [f64; BANDS],
    a2: [f64; BANDS],
    /// The last two values going into the first filter
    input: [f64; 2],
    /// The last two values coming out of each filter
    first: [[f64; BANDS]; 2],
    second: [[f64; BANDS]; 2],
}

impl Filters {
    fn new(rate: f64) -> Self {
        // Devices with a low rate can't carry the highest range.
        let w = CENTERS.map(|center| TAU * center.min(rate * 0.4) / rate);
        let alpha = w.map(|w| w.sin() / 2.0);
        Self {
            b0: alpha.map(|a| a / (1.0 + a)),
            a1: std::array::from_fn(|i| -2.0 * w[i].cos() / (1.0 + alpha[i])),
            a2: alpha.map(|a| (1.0 - a) / (1.0 + a)),
            input: [0.0; 2],
            first: [[0.0; BANDS]; 2],
            second: [[0.0; BANDS]; 2],
        }
    }

    /// Adds the energy of `x` in each range to `energy`.
    fn pass(&mut self, x: f64, energy: &mut [f64; BANDS]) {
        let change = x - self.input[1];
        self.input = [x, self.input[0]];
        let ([a, b], [c, d]) = (&mut self.first, &mut self.second);
        for i in 0..BANDS {
            let y = self.b0[i] * change - self.a1[i] * a[i] - self.a2[i] * b[i];
            let z = self.b0[i] * (y - b[i]) - self.a1[i] * c[i] - self.a2[i] * d[i];
            (b[i], a[i]) = (a[i], y);
            (d[i], c[i]) = (c[i], z);
            energy[i] += z * z;
        }
    }

    /// Fading echoes end up as numbers so small that processors get very slow with them.
    fn settle(&mut self) {
        let echoes = self.first.iter_mut().chain(&mut self.second).flatten();
        for value in echoes.chain(&mut self.input) {
            if value.abs() < 1e-9 {
                *value = 0.0;
            }
        }
    }
}

/// The loudest value lately, which everything is measured against.
#[derive(Clone, Copy, Default)]
struct Peak(f64);

impl Peak {
    /// Seconds for the reference to fade after something loud
    const MEMORY: f64 = 9.0;

    fn compare(&mut self, value: f64, floor: f64, dt: f64) -> f64 {
        self.0 = value.max(self.0 * (-dt / Self::MEMORY).exp());
        (value / self.0.max(floor)).min(1.0)
    }
}

/// How strong a range has to be, next to the loudest sound, to count fully. High ranges are
/// always weaker in music.
const WEIGHT: [f64; BANDS] = [0.3, 0.3, 0.25, 0.2, 0.14, 0.09, 0.06, 0.04];

/// Open the gate gradually so a faint noise floor can't light the whole strip.
const NOISE: f64 = 0.00025;
pub(crate) const AUDIBLE: f64 = NOISE * 2.0;

/// Keep the usual slow peak decay between beats. If even the loudest sound in
/// the last half to one second is much quieter, the volume probably changed.
/// Two alternating buckets keep the cost independent of the frame rate.
#[derive(Default)]
struct Volume {
    peak: Peak,
    previous: f64,
    current: f64,
    elapsed: f64,
}

impl Volume {
    fn measure(&mut self, rms: f64, dt: f64, bands: &mut [Peak; BANDS]) -> f64 {
        self.elapsed += dt;
        if self.elapsed >= 0.5 {
            self.elapsed -= 0.5;
            self.previous = std::mem::take(&mut self.current);
        }
        self.current = self.current.max(rms);
        let recent = self.current.max(self.previous).max(AUDIBLE);
        let old = self.peak.0;
        if recent < old * 0.75 {
            // Lower all references together, so the bass and treble keep their balance.
            let scale = recent / old;
            self.peak.0 = recent;
            for band in bands {
                band.0 *= scale;
            }
        }
        self.peak.compare(rms, AUDIBLE, dt)
    }
}

/// Sound arrives in packets, so a frame without any doesn't mean silence yet.
const GAP: f64 = 0.06;

pub struct Analyzer {
    filters: Filters,
    /// How many samples are averaged into one. Half the usual rate is plenty for lights.
    join: usize,
    joined: f64,
    held: usize,
    energy: [f64; BANDS],
    total: f64,
    samples: usize,
    loudness: [f64; BANDS],
    volume: f64,
    peaks: [Peak; BANDS],
    reference: Volume,
    average: f64,
    quiet: f64,
    sound: Sound,
}

impl Analyzer {
    pub fn new(rate: u32) -> Self {
        let join = (rate / 24_000).max(1);
        Self {
            filters: Filters::new(f64::from(rate) / f64::from(join)),
            join: join as usize,
            joined: 0.0,
            held: 0,
            energy: [0.0; BANDS],
            total: 0.0,
            samples: 0,
            loudness: [0.0; BANDS],
            volume: 0.0,
            peaks: Default::default(),
            reference: Volume::default(),
            average: 0.0,
            quiet: 0.0,
            sound: Sound::SILENCE,
        }
    }

    /// Takes in one moment of sound, from -1 to 1.
    pub fn hear(&mut self, sample: f32) {
        let x = if sample.is_finite() {
            f64::from(sample.clamp(-1.0, 1.0))
        } else {
            0.0
        };
        self.joined += x;
        self.held += 1;
        if self.held == self.join {
            let x = self.joined / self.join as f64;
            (self.joined, self.held) = (0.0, 0);
            self.samples += 1;
            self.total += x * x;
            self.filters.pass(x, &mut self.energy);
        }
    }

    /// Takes in this many samples of silence, without working through them one by one.
    pub fn hear_nothing(&mut self, samples: usize) {
        self.filters = Filters {
            input: [0.0; 2],
            first: [[0.0; BANDS]; 2],
            second: [[0.0; BANDS]; 2],
            ..self.filters
        };
        self.samples += samples / self.join;
    }

    /// Seconds without any sound.
    pub fn quiet(&self) -> f64 {
        self.quiet
    }

    /// The numbers for the next frame, `dt` seconds after the last one.
    pub fn next(&mut self, dt: f64) -> Sound {
        self.quiet += dt;
        self.filters.settle();
        if self.samples > 0 {
            let n = self.samples as f64;
            self.loudness = self.energy.map(|e| (e / n).sqrt());
            self.volume = (self.total / n).sqrt();
            (self.energy, self.total, self.samples) = ([0.0; BANDS], 0.0, 0);
            if self.volume > NOISE {
                self.quiet = 0.0;
            }
        } else if self.quiet > GAP {
            (self.loudness, self.volume) = ([0.0; BANDS], 0.0);
        }
        let gate = ((self.volume - NOISE) / (AUDIBLE - NOISE)).clamp(0.0, 1.0);
        let level = self.reference.measure(self.volume, dt, &mut self.peaks);
        let loudest = self.reference.peak.0.max(AUDIBLE);
        let s = &mut self.sound;
        let mut bass = 0.0_f64;
        for (i, weight) in WEIGHT.into_iter().enumerate() {
            let now = self.peaks[i].compare(self.loudness[i], loudest * weight, dt);
            if i < 2 {
                bass = bass.max(now * gate);
            }
            move_to(&mut s.bands[i], now.powf(1.4) * gate, 0.05, 0.22, dt);
        }
        move_to(&mut s.level, level.powf(1.2) * gate, 0.06, 0.3, dt);
        // A beat stands out from the bass around it. A steady hum doesn't.
        self.average += (bass - self.average) * (1.0 - (-dt / 0.9).exp());
        let stands_out = (bass - self.average * 0.85) / (1.0 - self.average * 0.85).max(0.3);
        let before = s.beat;
        move_to(&mut s.beat, stands_out.clamp(0.0, 1.0), 0.045, 0.24, dt);

        s.since += dt;
        while s.since >= STEP {
            s.since -= STEP;
            let part = (1.0 - s.since / dt).clamp(0.0, 1.0) as f32;
            s.wave.copy_within(0..WAVE - 1, 1);
            s.wave[0] = before + (s.beat - before) * part;
        }
        *s
    }
}

/// Goes up quickly and comes down slowly, in seconds.
fn move_to(value: &mut f32, goal: f64, up: f64, down: f64, dt: f64) {
    let now = f64::from(*value);
    let time = if goal > now { up } else { down };
    *value = (now + (goal - now) * (1.0 - (-dt / time).exp())) as f32;
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const FRAME: f64 = 1.0 / 30.0;

    /// Plays `tone` for some seconds and collects each frame.
    fn play(a: &mut Analyzer, seconds: f64, tone: impl Fn(f64) -> f64) -> Vec<Sound> {
        let per_frame = (FRAME * f64::from(RATE)) as usize;
        (0..(seconds / FRAME) as usize)
            .map(|frame| {
                for i in 0..per_frame {
                    let t = (frame * per_frame + i) as f64 / f64::from(RATE);
                    a.hear(tone(t) as f32);
                }
                a.next(FRAME)
            })
            .collect()
    }

    /// `cargo test --release -- --ignored --nocapture cost`
    #[test]
    #[ignore = "measures instead of checking"]
    fn cost() {
        let mut a = Analyzer::new(RATE);
        let start = std::time::Instant::now();
        play(&mut a, 20.0, |t| (t * 1000.0).fract());
        let percent = start.elapsed().as_secs_f64() / 20.0 * 100.0;
        println!("analysing sound: {percent:.3}% of one core");
    }

    #[test]
    fn silence_costs_no_more_than_music() {
        let time = |a: &mut Analyzer, tone: fn(f64) -> f64| {
            let start = std::time::Instant::now();
            play(a, 6.0, tone);
            start.elapsed().as_secs_f64()
        };
        let mut a = Analyzer::new(RATE);
        let music = time(&mut a, |t| (t * 1000.0).fract());
        time(&mut a, |_| 0.0);
        let silence = time(&mut a, |_| 0.0);
        assert!(silence < music * 2.0, "{silence} {music}");
    }

    #[test]
    fn any_rate_and_skipped_silence_give_the_same_result() {
        let last = |rate: u32| {
            let mut a = Analyzer::new(rate);
            let n = rate / 30;
            let mut last = Sound::SILENCE;
            for i in 0..n * 30 {
                a.hear((0.5 * (TAU * 220.0 * f64::from(i) / f64::from(rate)).sin()) as f32);
                if (i + 1) % n == 0 {
                    last = a.next(FRAME);
                }
            }
            assert!(
                last.bands[2] > 0.9 && last.bands[6] < 0.1,
                "{rate}: {:?}",
                last.bands
            );
            a.hear_nothing(n as usize);
            let next = a.next(FRAME);
            assert!(next.level < last.level && next.bands[2] < last.bands[2]);
        };
        for rate in [8_000, 44_100, 48_000, 96_000, 192_000] {
            last(rate);
        }
    }

    #[test]
    fn a_tone_lights_its_own_range() {
        for (i, center) in CENTERS.into_iter().enumerate() {
            let mut a = Analyzer::new(RATE);
            let last = *play(&mut a, 1.0, |t| 0.5 * (TAU * center * t).sin())
                .last()
                .unwrap();
            assert!(last.bands[i] > 0.9, "{center}: {:?}", last.bands);
            let far = (0..BANDS).filter(|b| b.abs_diff(i) > 3);
            assert!(
                far.clone().all(|b| last.bands[b] < 0.5),
                "{center}: {:?}",
                last.bands
            );
        }
    }

    #[test]
    fn drums_beat_at_any_volume_and_a_hum_does_not() {
        for volume in [0.02, 0.8] {
            let drum = |t: f64| {
                let since = t % 0.5;
                volume * (-since / 0.08).exp() * (TAU * 60.0 * t).sin()
            };
            let mut a = Analyzer::new(RATE);
            let beats: Vec<_> = play(&mut a, 6.0, drum).iter().map(|s| s.beat).collect();
            let late = &beats[60..];
            let ups = late
                .windows(2)
                .filter(|w| w[0] < 0.4 && w[1] >= 0.4)
                .count();
            assert!((7..=9).contains(&ups), "{volume}: {ups} beats in 4 seconds");
            assert!(late.iter().any(|b| *b < 0.2), "it falls in between");

            let mut a = Analyzer::new(RATE);
            let hum = play(&mut a, 6.0, |t| volume * (TAU * 60.0 * t).sin());
            assert!(
                hum.last().unwrap().beat < 0.6,
                "{:?}",
                hum.last().unwrap().beat
            );
        }
    }

    #[test]
    fn volume_changes_keep_the_same_level_spectrum_and_beats() {
        let mut a = Analyzer::new(RATE);
        let mut reference = Analyzer::new(RATE);
        let music = |t: f64| {
            let kick = (-(t % 0.5) / 0.085).exp();
            0.55 * kick * (TAU * 60.0 * t).sin()
                + 0.35 * (TAU * 450.0 * t).sin()
                + 0.1 * (TAU * 3600.0 * t).sin()
        };
        for volume in [0.85, 0.003, 0.85, 0.425] {
            let actual = play(&mut a, 3.0, |t| volume * music(t));
            let expected = play(&mut reference, 3.0, music);
            for (s, r) in actual.iter().zip(&expected).skip(45) {
                assert!(
                    (s.level - r.level).abs() < 0.06,
                    "{volume}: {} vs {}",
                    s.level,
                    r.level
                );
                assert!(
                    (s.beat - r.beat).abs() < 0.09,
                    "{volume}: {} vs {}",
                    s.beat,
                    r.beat
                );
                for (band, target) in s.bands.into_iter().zip(r.bands) {
                    assert!((band - target).abs() < 0.08, "{volume}: {band} vs {target}");
                }
            }
        }
    }

    #[test]
    fn normalization_does_not_raise_the_gaps_between_drums() {
        let mut a = Analyzer::new(RATE);
        let frames = play(&mut a, 4.0, |t| {
            (0.01 + 0.8 * (-(t % 0.5) / 0.05).exp()) * (TAU * 60.0 * t).sin()
        });
        for beat in frames.as_chunks::<15>().0.iter().skip(1) {
            assert!(beat[1].level > 0.35 && beat[14].level < 0.2);
            assert!(beat[14].beat < 0.18);
        }
    }

    #[test]
    fn silence_and_broken_samples_fade_to_nothing() {
        let mut a = Analyzer::new(RATE);
        play(&mut a, 1.0, |t| (TAU * 200.0 * t).sin());
        a.hear(f32::NAN);
        a.hear(f32::INFINITY);
        let mut last = a.next(FRAME);
        assert!(last.level > 0.5 && a.quiet() < 0.05);
        for _ in 0..90 {
            last = a.next(FRAME);
        }
        assert!(last.level < 0.01 && last.bands.iter().all(|b| *b < 0.01));
        assert!(a.quiet() > 2.9);
        // Noise too faint to hear stays dark.
        let faint = play(&mut a, 2.0, |t| 0.0002 * (TAU * 300.0 * t).sin());
        assert!(faint.last().unwrap().bands.iter().all(|b| *b < 0.1));
        assert!(faint.last().unwrap().level < 0.01 && a.quiet() > 4.9);
    }

    #[test]
    fn a_beat_travels_back_in_time_smoothly() {
        let sound = Sound::pretend(10.0);
        for i in 0..150 {
            let age = f64::from(i) * 0.01;
            let then = f64::from(Sound::pretend(10.0 - age).beat);
            assert!((sound.earlier(age) - then).abs() < 0.15, "{age}");
        }
        let mut a = Analyzer::new(RATE);
        let drum = |t: f64| (-(t % 0.5) / 0.08).exp() * (TAU * 60.0 * t).sin();
        let sounds = play(&mut a, 3.0, drum);
        let last = sounds.last().unwrap();
        for back in 0..30 {
            let then = f64::from(sounds[sounds.len() - 1 - back].beat);
            assert!(
                (last.earlier(back as f64 * FRAME) - then).abs() < 0.25,
                "{back}"
            );
        }
    }
}
