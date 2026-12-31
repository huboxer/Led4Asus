//! Changes the lights by itself: at set times, or to another mix every few minutes.
//!
//! What to show follows from the clock alone. That way the window and the background program
//! always agree, and neither has to tell the other where it was.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::lighting::{BOARD_LEDS, Look, Settings};
use crate::pattern::{Live, random};

/// An effect saved with its colours and adjustments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mix {
    pub id: u32,
    /// Empty for the name of the effect
    pub name: String,
    pub look: Look,
    pub live: Live,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Off,
    Schedule,
    Shuffle,
}

/// From this time of day on, a mix shows, or the lights are off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    /// Minutes since midnight, local time
    pub from: u16,
    /// The mix's id, or `None` for lights off
    pub mix: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Automation {
    pub mode: Mode,
    pub slots: Vec<Slot>,
    /// Minutes between changes when shuffling
    pub every: u16,
}

impl Default for Automation {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            slots: Vec::new(),
            every: 10,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Show {
    Mix(u32),
    Off,
}

impl Automation {
    /// What to show, or `None` to leave the lights to the user. `day_minute` is local time,
    /// `minute` counts from a fixed moment, and `mixes` are the ids that exist.
    pub fn show(&self, day_minute: u16, minute: u64, mixes: &[u32]) -> Option<Show> {
        match self.mode {
            Mode::Off => None,
            Mode::Schedule => {
                let known = |s: &&Slot| s.mix.is_none_or(|id| mixes.contains(&id));
                let slots = || self.slots.iter().filter(known);
                // Before the first one of today, the last one of yesterday still counts.
                let slot = slots()
                    .filter(|s| s.from <= day_minute)
                    .max_by_key(|s| s.from)
                    .or_else(|| slots().max_by_key(|s| s.from))?;
                Some(slot.mix.map_or(Show::Off, Show::Mix))
            }
            Mode::Shuffle => {
                let turn = minute / u64::from(self.every.max(1));
                let count = mixes.len() as u64;
                if count == 0 {
                    return None;
                }
                let (round, place) = (turn / count, (turn % count) as usize);
                let order = order(round, mixes);
                Some(Show::Mix(order[place]))
            }
        }
    }
}

impl Show {
    /// Puts this on all the lights.
    pub fn apply(self, settings: &mut Settings, mixes: &[Mix]) {
        let Show::Mix(id) = self else {
            settings.power = false;
            return;
        };
        let Some(mix) = mixes.iter().find(|m| m.id == id) else {
            return;
        };
        settings.power = true;
        settings.split.on = false;
        (settings.board, settings.components) = (mix.look, mix.look);
        settings.live = Live {
            leds: settings.live.leds,
            ..mix.live
        };
        settings.board_live = Live {
            leds: BOARD_LEDS,
            ..mix.live
        };
    }
}

/// Everything the background program needs to know.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// The lights now, which the user may have changed since the last automatic change
    pub settings: Settings,
    pub automation: Automation,
    pub mixes: Vec<Mix>,
    /// The last automatic change
    pub followed: Option<Show>,
}

impl Plan {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            automation: Automation::default(),
            mixes: Vec::new(),
            followed: None,
        }
    }

    /// What should show at this moment.
    pub fn due(&self) -> Option<Show> {
        // Lights that the user turned off stay off, unless a time is set for them to come on.
        if self.automation.mode == Mode::Shuffle && !self.settings.power {
            return None;
        }
        let ids: Vec<_> = self.mixes.iter().map(|m| m.id).collect();
        self.automation.show(local_minute(), unix_minute(), &ids)
    }

    /// Applies the next automatic change if it is time. Returns whether it did. Anything the
    /// user picks in between stays until then.
    pub fn follow(&mut self) -> bool {
        let due = self.due();
        if due == self.followed {
            return false;
        }
        self.followed = due;
        if let Some(show) = due {
            show.apply(&mut self.settings, &self.mixes);
        }
        due.is_some()
    }

    /// Whether the lights need a program. Built-in effects that never change don't.
    pub fn needs_program(&self) -> bool {
        self.settings.applied().is_live() || self.due().is_some()
    }

    /// The lights from now on, for a program that asks before each frame.
    pub fn lights(mut self) -> impl FnMut() -> Settings {
        let mut checked = None::<Instant>;
        let mut settings = self.settings.applied();
        move || {
            if checked.is_none_or(|at| at.elapsed() >= Duration::from_secs(1)) {
                checked = Some(Instant::now());
                if self.follow() {
                    settings = self.settings.applied();
                }
            }
            settings
        }
    }
}

fn unix_seconds() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

fn unix_minute() -> u64 {
    unix_seconds() / 60
}

/// Changes only happen when a minute begins.
pub fn until_next_minute() -> Duration {
    Duration::from_millis((60 - unix_seconds() % 60) * 1000 + 50)
}

/// Minutes since midnight where the user is.
#[cfg(windows)]
fn local_minute() -> u16 {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: all zeros is a valid `SYSTEMTIME`, and the call only writes to it.
    let now = unsafe {
        let mut now: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut now);
        now
    };
    now.wHour * 60 + now.wMinute
}

/// The app is for Windows, so elsewhere this is only for trying it out.
#[cfg(not(windows))]
fn local_minute() -> u16 {
    (unix_minute() % (24 * 60)) as u16
}

/// Every mix once per round, never the same one twice in a row.
fn order(round: u64, mixes: &[u32]) -> Vec<u32> {
    let shuffled = |round: u64| {
        let mut ids = mixes.to_vec();
        ids.sort_by(|a, b| random(*a as usize, round).total_cmp(&random(*b as usize, round)));
        ids
    };
    let mut ids = shuffled(round);
    // With two mixes this would need the round before that too, so they just take turns.
    if ids.len() == 2 {
        ids.sort_unstable();
    } else if ids.len() > 2 && round > 0 && shuffled(round - 1).last() == ids.first() {
        // Not the last one, which the next round compares with.
        ids.swap(0, 1);
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Pattern;
    use crate::protocol::{Effect, Rgb};

    #[test]
    fn a_schedule_follows_the_day_and_wraps_at_midnight() {
        let slot = |hour: u16, mix| Slot {
            from: hour * 60,
            mix,
        };
        let mut plan = Automation {
            mode: Mode::Schedule,
            slots: vec![slot(23, None), slot(8, Some(1)), slot(19, Some(2))],
            ..Default::default()
        };
        let at = |plan: &Automation, hour: u16| plan.show(hour * 60, 0, &[1, 2]);
        assert_eq!(at(&plan, 8), Some(Show::Mix(1)));
        assert_eq!(at(&plan, 18), Some(Show::Mix(1)));
        assert_eq!(at(&plan, 20), Some(Show::Mix(2)));
        assert_eq!(at(&plan, 23), Some(Show::Off));
        assert_eq!(at(&plan, 3), Some(Show::Off));
        // A removed mix is skipped, and an empty plan leaves the lights alone.
        assert_eq!(plan.show(20 * 60, 0, &[1]), Some(Show::Mix(1)));
        plan.slots.clear();
        assert_eq!(at(&plan, 12), None);
    }

    fn mix(id: u32, pattern: Option<Pattern>) -> Mix {
        Mix {
            id,
            name: String::new(),
            look: Look {
                effect: Some(Effect::Rainbow),
                color: Rgb(1, 2, 3),
            },
            live: Live {
                pattern,
                leds: 0,
                ..Default::default()
            },
        }
    }

    #[test]
    fn a_change_applies_once_and_leaves_later_picks_alone() {
        let mut settings = Settings::new(Look::OFF);
        settings.live.leds = 12;
        settings.split.on = true;
        let mut plan = Plan::new(settings);
        assert!(!plan.needs_program() && !plan.follow());

        plan.mixes = vec![mix(7, Some(Pattern::Comet))];
        plan.automation.mode = Mode::Schedule;
        assert!(!plan.needs_program(), "no times set");
        let slot = |mix| vec![Slot { from: 0, mix }];
        plan.automation.slots = slot(Some(7));
        assert!(plan.needs_program() && plan.follow());
        let s = plan.settings;
        assert_eq!((s.live.pattern, s.live.leds), (Some(Pattern::Comet), 12));
        assert_eq!(
            (s.board_live.pattern, s.board_live.leds),
            (Some(Pattern::Comet), 3)
        );
        assert!(!s.split.on);

        plan.settings.live.pattern = Some(Pattern::Fire);
        assert!(!plan.follow());
        let restored: Plan = ron::from_str(&ron::to_string(&plan).unwrap()).unwrap();
        assert_eq!(restored, plan);
        assert_eq!(restored.lights()().live.pattern, Some(Pattern::Fire));

        plan.automation.slots = slot(None);
        assert!(plan.follow() && !plan.settings.power);
        assert!(plan.needs_program(), "to turn them on again later");
    }

    #[test]
    fn shuffling_leaves_lights_off_that_the_user_turned_off() {
        let mut plan = Plan::new(Settings::new(Look::OFF));
        plan.mixes = vec![mix(1, None), mix(2, None)];
        plan.automation.mode = Mode::Shuffle;
        assert!(plan.needs_program());
        plan.settings.power = false;
        assert!(!plan.needs_program() && !plan.follow());
    }

    #[test]
    fn shuffling_shows_every_mix_and_never_repeats_one() {
        for count in 1..7u32 {
            let mixes: Vec<_> = (1..=count).collect();
            let plan = Automation {
                mode: Mode::Shuffle,
                every: 5,
                ..Default::default()
            };
            let show = |turn: u64| plan.show(0, turn * 5, &mixes).unwrap();
            for turn in 0..500 {
                assert_eq!(show(turn), plan.show(0, turn * 5 + 4, &mixes).unwrap());
                assert!(count == 1 || show(turn) != show(turn + 1), "{count} {turn}");
            }
            for round in 0..50 {
                let n = u64::from(count);
                let shown = |id| (0..n).any(|i| show(round * n + i) == Show::Mix(id));
                assert!(mixes.iter().all(|id| shown(*id)));
            }
        }
        let none = Automation {
            mode: Mode::Shuffle,
            ..Default::default()
        };
        assert_eq!(none.show(0, 0, &[]), None);
    }
}
