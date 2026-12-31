//! What some live effects react to: the sound that the PC plays, and the picture on its
//! screen. Both are only read while such an effect is on, and nothing is stored or sent.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::display::{Display, Displays};
use crate::fullscreen::Games;
use crate::lighting::Setup;
use crate::pattern::{Pattern, Sense};
use crate::screen::{self, COLUMNS, Screen};
use crate::sound::Sound;
use crate::usage::Reading;

/// What an effect gets for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub sound: Sound,
    pub screen: Screen,
}

impl Input {
    const NOTHING: Input = Input {
        sound: Sound::SILENCE,
        screen: screen::DARK,
    };

    /// Made up, for previews. Most effects don't look at it, so this skips the work for them.
    pub fn pretend(pattern: Pattern, time: f64) -> Input {
        let mut input = Self::NOTHING;
        match pattern.sense() {
            Some(Sense::Sound) => input.sound = Sound::pretend(time),
            Some(Sense::Screen) => input.screen = screen::pretend(time),
            None => {}
        }
        input
    }
}

/// The last frame's input, for the picture in the window. `None` while nothing is read.
static LATEST: Mutex<Option<Input>> = Mutex::new(None);

pub fn latest() -> Option<Input> {
    *LATEST.lock().unwrap()
}

/// Why the sound or the screen can't be read at the moment.
static TROUBLE: Mutex<Option<String>> = Mutex::new(None);

pub fn trouble() -> Option<String> {
    TROUBLE.lock().unwrap().clone()
}

/// How long to wait before trying again, for example without any speakers. It doubles each
/// time, because trying costs more than waiting.
const RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(10);
/// Something that worked this long broke for a passing reason, such as other headphones or a
/// new resolution, and usually opens again right away.
const WORKED: Duration = Duration::from_secs(3);
/// Shorter interruptions aren't worth mentioning.
const PATIENCE: Duration = Duration::from_millis(1500);

/// Something that is opened when needed and opened again after it breaks.
struct Source<T> {
    open: Option<T>,
    opened: Instant,
    retry: Instant,
    wait: Duration,
    /// What went wrong, and since when
    error: Option<(Instant, String)>,
}

impl<T> Source<T> {
    fn new() -> Self {
        Self {
            open: None,
            opened: Instant::now(),
            retry: Instant::now(),
            wait: RETRY,
            error: None,
        }
    }

    fn read<R>(
        &mut self,
        open: impl FnOnce() -> anyhow::Result<T>,
        read: impl FnOnce(&mut T) -> anyhow::Result<R>,
    ) -> Option<R> {
        if self.open.is_none() && Instant::now() >= self.retry {
            match open() {
                Ok(source) => {
                    self.open = Some(source);
                    self.opened = Instant::now();
                }
                Err(error) => self.failed(&error),
            }
        }
        match read(self.open.as_mut()?) {
            Ok(result) => {
                self.error = None;
                if self.opened.elapsed() > WORKED {
                    self.wait = RETRY;
                }
                Some(result)
            }
            Err(error) => {
                self.open = None;
                self.failed(&error);
                None
            }
        }
    }

    fn failed(&mut self, error: &anyhow::Error) {
        let since = self.error.take().map_or(Instant::now(), |(since, _)| since);
        // It was fine until now, so the first new try is immediate.
        if since.elapsed() < Duration::from_millis(1) && self.opened.elapsed() > WORKED {
            self.retry = Instant::now();
        } else {
            self.retry = Instant::now() + self.wait;
            self.wait = (self.wait * 2).min(MAX_RETRY);
        }
        self.error = Some((since, format!("{error:#}")));
    }

    fn trouble(&self) -> Option<&str> {
        let (since, text) = self.error.as_ref()?;
        (since.elapsed() > PATIENCE).then_some(text)
    }
}

/// Belongs to the thread that draws the lights, and is read once per frame.
pub struct Senses {
    ears: Source<platform::Ears>,
    eyes: Source<platform::Eyes>,
    games: Games,
    displays: Displays,
    display: Option<Display>,
    shown: [[f32; 3]; COLUMNS],
    goal: Screen,
    last: Instant,
}

impl Default for Senses {
    fn default() -> Self {
        Self {
            ears: Source::new(),
            eyes: Source::new(),
            games: Games::new(),
            displays: Displays::default(),
            display: None,
            shown: [[0.0; 3]; COLUMNS],
            goal: screen::DARK,
            last: Instant::now(),
        }
    }
}

impl Senses {
    /// Reads what `patterns` need and closes the rest. `time` is only for making something up
    /// where neither can be read.
    ///
    /// Unless `follow_games` is set, the screen is left alone while a game fills it. Reading
    /// it then can turn G-Sync off or cost frames, and nothing is as harmless as not reading.
    pub fn read(&mut self, patterns: [Option<Pattern>; 2], setup: &Setup, time: f64) -> Input {
        let needs = |sense| patterns.iter().flatten().any(|p| p.sense() == Some(sense));
        let (hear, see) = (needs(Sense::Sound), needs(Sense::Screen));
        let mut input = Input::NOTHING;
        if !hear && !see {
            self.close();
            return input;
        }
        let dt = self.last.elapsed().as_secs_f64().clamp(0.001, 0.1);
        self.last = Instant::now();
        if hear {
            let sound = self
                .ears
                .read(platform::Ears::open, |ears| ears.read(dt, time));
            input.sound = sound.unwrap_or(Sound::SILENCE);
        } else {
            self.ears = Source::new();
        }
        if see {
            let display = self.displays.selected(setup.display);
            if display != self.display {
                // Release the old desktop before opening the new one. Do not
                // disturb playback capture when the other zone follows sound.
                self.close_screen();
                self.display = display;
            }
            if let Some(display) = display {
                let secondary = (!display.main).then_some(display.area);
                if !setup.follow_games && self.games.playing_on(secondary) {
                    // Gives everything back to Windows. The lights keep their last colours.
                    self.eyes = Source::new();
                } else {
                    // Without news the picture is still the same.
                    let news = self
                        .eyes
                        .read(|| platform::Eyes::open(display), |eyes| eyes.read(time));
                    if let Some(Some(new)) = news {
                        self.goal = new;
                    } else if self.eyes.trouble().is_some() {
                        self.goal = screen::DARK;
                    }
                }
            }
            input.screen = screen::blend(&mut self.shown, &self.goal, dt);
        } else {
            self.close_screen();
        }
        *LATEST.lock().unwrap() = Some(input);
        let sound = self.ears.trouble();
        let sound = sound.map(|e| format!("Can't read the PC's sound right now: {e}"));
        let screen = if see && self.display.is_none() {
            Some("Connect the selected display or choose another one.")
        } else {
            self.eyes.trouble()
        };
        let screen = screen.map(|e| format!("Can't read the screen right now: {e}"));
        *TROUBLE.lock().unwrap() = sound.or(screen);
        input
    }

    /// Stops reading anything.
    pub fn close(&mut self) {
        // One by one: replacing all of `self` would drop it, which leads back here.
        self.ears = Source::new();
        self.close_screen();
        *LATEST.lock().unwrap() = None;
        *TROUBLE.lock().unwrap() = None;
    }

    fn close_screen(&mut self) {
        self.eyes = Source::new();
        self.display = None;
        self.games = Games::new();
        self.shown = [[0.0; 3]; COLUMNS];
        self.goal = screen::DARK;
    }
}

/// Reads both for some seconds and describes how it went, for the command line. Meant for
/// finding out what this costs on a real PC.
pub fn check(seconds: u32, mut tell: impl FnMut(String)) {
    let (send, lines) = std::sync::mpsc::channel();
    let work = move || {
        let mut senses = Senses::default();
        let mut games = Games::new();
        for second in 1..=seconds {
            let (mut slowest, mut total) = (Duration::ZERO, Duration::ZERO);
            let mut input = Input::NOTHING;
            for _ in 0..30 {
                let start = Instant::now();
                let patterns = [Some(Pattern::Equalizer), Some(Pattern::ScreenColors)];
                input = senses.read(patterns, &Setup::default(), f64::from(second));
                let took = start.elapsed();
                slowest = slowest.max(took);
                total += took;
                std::thread::sleep(Duration::from_millis(33).saturating_sub(took));
            }
            let state = |open: bool, error: Option<&str>| match (open, error) {
                (true, _) => "reading".to_owned(),
                (false, Some(error)) => format!("failed ({error})"),
                (false, None) => "paused".to_owned(),
            };
            let error = |e: &Option<(Instant, String)>| e.as_ref().map(|e| e.1.clone());
            let ears = error(&senses.ears.error);
            let eyes = error(&senses.eyes.error);
            let middle = input.screen[COLUMNS / 2];
            let _ = send.send(format!(
                "{second:>3} s  sound: {}, level {:.2}  screen: {}, middle {:02X}{:02X}{:02X}  \
                 game: {}  time per frame: {:.2} ms, slowest {:.2} ms",
                state(senses.ears.open.is_some(), ears.as_deref()),
                input.sound.level,
                state(senses.eyes.open.is_some(), eyes.as_deref()),
                middle.0,
                middle.1,
                middle.2,
                if games.playing() { "yes" } else { "no" },
                total.as_secs_f64() * 1000.0 / 30.0,
                slowest.as_secs_f64() * 1000.0,
            ));
        }
    };
    let thread = std::thread::Builder::new().name("check".into()).spawn(work);
    let Ok(thread) = thread else {
        return tell("Windows could not start a thread".into());
    };
    let first = Reading::of(&thread);
    let mut last = first;
    for line in lines {
        last = Reading::of(&thread).or(last);
        tell(line);
    }
    let _ = thread.join();
    if let (Some(first), Some(last)) = (first, last) {
        tell(format!(
            "Processor use: {:.2}% of one core",
            last.percent_since(&first)
        ));
    }
}

impl Drop for Senses {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(windows)]
#[path = "senses_windows.rs"]
mod platform;

/// The app is for Windows. Elsewhere this makes something up, to try the effects out.
#[cfg(not(windows))]
mod platform {
    use super::{Screen, Sound, screen};

    pub struct Ears;

    impl Ears {
        pub fn open() -> anyhow::Result<Self> {
            Ok(Self)
        }

        pub fn read(&mut self, _dt: f64, time: f64) -> anyhow::Result<Sound> {
            Ok(Sound::pretend(time))
        }
    }

    pub struct Eyes(f64);

    impl Eyes {
        pub fn open(display: super::Display) -> anyhow::Result<Self> {
            Ok(Self(if display.main { 0.0 } else { 9.0 }))
        }

        pub fn read(&mut self, time: f64) -> anyhow::Result<Option<Screen>> {
            Ok(Some(screen::pretend(time + self.0)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_needed_is_open_and_closing_ends_it() {
        let mut senses = Senses::default();
        let open = |s: &Senses| (s.ears.open.is_some(), s.eyes.open.is_some());
        senses.read([Some(Pattern::Comet), None], &Setup::default(), 1.0);
        assert_eq!(open(&senses), (false, false));
        #[cfg(not(windows))]
        {
            let input = senses.read([None, Some(Pattern::Equalizer)], &Setup::default(), 1.0);
            assert_eq!(open(&senses), (true, false));
            assert_eq!(input.sound, Sound::pretend(1.0));
            senses.read(
                [Some(Pattern::ScreenColors), Some(Pattern::BeatPulse)],
                &Setup::default(),
                1.0,
            );
            assert_eq!(open(&senses), (true, true));
            senses.read([Some(Pattern::ScreenColors); 2], &Setup::default(), 1.0);
            assert_eq!(open(&senses), (false, true));
        }
        senses.read([None; 2], &Setup::default(), 1.0);
        assert_eq!(open(&senses), (false, false));
        senses.read([Some(Pattern::Equalizer); 2], &Setup::default(), 1.0);
        drop(senses);
    }

    #[test]
    #[cfg(not(windows))]
    fn switching_displays_replaces_the_picture_and_keeps_listening() {
        let mut senses = Senses::default();
        let patterns = [Some(Pattern::Duet), Some(Pattern::ScreenColors)];
        let mut setup = Setup::default();
        senses.read(patterns, &setup, 1.0);
        assert_eq!(senses.goal, screen::pretend(1.0));
        let listening = senses.ears.opened;
        setup.display = Some(2);
        senses.read(patterns, &setup, 1.0);
        assert_eq!(senses.goal, screen::pretend(10.0));
        setup.display = Some(99);
        let missing = senses.read(patterns, &setup, 1.0);
        assert_eq!(missing.screen, screen::DARK);
        assert!(senses.eyes.open.is_none());
        setup.display = Some(2);
        senses.read(patterns, &setup, 1.0);
        assert_eq!(senses.goal, screen::pretend(10.0));
        assert_eq!(senses.ears.opened, listening);
    }

    #[test]
    fn something_broken_is_tried_again_later_but_not_every_frame() {
        let mut source = Source::<()>::new();
        let mut tries = 0;
        for _ in 0..50 {
            let open = || {
                tries += 1;
                anyhow::bail!("no speakers")
            };
            assert_eq!(source.read(open, |()| Ok(())), None);
        }
        assert_eq!(tries, 1);
        assert_eq!(source.trouble(), None, "not worth mentioning yet");
        source.error.as_mut().unwrap().0 -= PATIENCE * 2;
        assert_eq!(source.trouble(), Some("no speakers"));
        for _ in 0..20 {
            source.failed(&anyhow::anyhow!("still none"));
        }
        assert_eq!(source.wait, MAX_RETRY);
        source.retry = Instant::now();
        assert_eq!(source.read(|| Ok(()), |()| Ok(1)), Some(1));
        assert_eq!(source.trouble(), None);
    }

    #[test]
    fn what_worked_before_opens_again_at_once() {
        let mut source = Source::<()>::new();
        let unplugged = |()| -> anyhow::Result<()> { anyhow::bail!("unplugged") };
        source.read(|| Ok(()), |()| Ok(()));
        source.opened -= WORKED * 2;
        assert_eq!(source.read(|| Ok(()), |()| unplugged(())), None);
        assert_eq!(source.read(|| Ok(()), |()| Ok(1)), Some(1));
        // But not if it breaks right after.
        assert_eq!(source.read(|| Ok(()), |()| unplugged(())), None);
        assert_eq!(source.read(|| Ok(()), |()| Ok(1)), None);
    }
}
