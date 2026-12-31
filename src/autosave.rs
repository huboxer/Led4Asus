//! Decides when to store the lighting in the controller. Its flash memory wears a little
//! with every write, so this waits until the changes have settled.

use std::time::{Duration, Instant};

use crate::lighting::{Look, Settings};

const DELAY: Duration = Duration::from_secs(2);

pub struct AutoSave {
    wanted: Settings,
    /// What the controller has confirmed since the window opened
    stored: Option<Settings>,
    due: Option<Instant>,
    sending: bool,
    urgent: bool,
}

impl AutoSave {
    /// Nothing is stored until something changes.
    pub fn new(settings: &Settings) -> Self {
        Self {
            wanted: settings.stored(),
            stored: None,
            due: None,
            sending: false,
            urgent: false,
        }
    }

    /// `picked` means the user chose these settings, even if they are the same as before.
    pub fn update(&mut self, settings: &Settings, picked: bool, now: Instant) {
        let mut wanted = settings.stored();
        // While a part is live, its colours are for the live pattern. What is stored only
        // shows before Windows starts, and isn't worth interrupting the lights for.
        if settings.board_live.pattern.is_some() && !is_off(&self.wanted.board) {
            (wanted.board, wanted.split) = (self.wanted.board, self.wanted.split);
        }
        if settings.live.pattern.is_some() && !is_off(&self.wanted.components) {
            wanted.components = self.wanted.components;
        }
        let all_off = is_off(&self.wanted.board) && is_off(&self.wanted.components);
        if settings.is_live() && !all_off {
            wanted.brightness = self.wanted.brightness;
        }
        // The lights are only coming on now, so saving can't interrupt them.
        self.urgent = (self.urgent || (settings.is_live() && all_off)) && self.due.is_some();
        if picked || wanted != self.wanted {
            self.wanted = wanted;
            self.due = (self.stored != Some(wanted)).then_some(now + DELAY);
            if settings.is_live() && all_off && self.due.is_some() {
                self.urgent = true;
                self.due = Some(now);
            }
        }
    }

    /// For lights that the app changed by itself. A write each time would wear out the
    /// memory, and nobody asked to keep them.
    pub fn follow(&mut self, settings: &Settings, now: Instant) {
        self.update(settings, false, now);
        self.due = None;
        self.urgent = false;
    }

    /// Worth saving even while a live pattern runs.
    pub fn is_urgent(&self) -> bool {
        self.urgent
    }

    pub fn is_pending(&self) -> bool {
        self.due.is_some()
    }

    /// How long until it is time to save, if there is anything to save.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.due.map(|due| due.saturating_duration_since(now))
    }

    pub fn sent(&mut self) {
        self.urgent = false;
        self.due = None;
        self.sending = true;
    }

    pub fn saved(&mut self, stored: Settings, now: Instant) {
        self.sending = false;
        self.stored = Some(stored);
        if stored == self.wanted {
            self.due = None;
        } else {
            self.due = self.due.or(Some(now + DELAY));
        }
    }

    pub fn failed(&mut self, now: Instant) {
        if self.sending {
            self.sending = false;
            self.due = self.due.or(Some(now));
        }
    }
}

fn is_off(look: &Look) -> bool {
    look.effect.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Pattern;
    use crate::protocol::{Effect, Rgb};

    fn red(level: u8) -> Settings {
        Settings::new(Look {
            effect: Some(Effect::Static),
            color: Rgb(level, 0, 0),
        })
    }

    #[test]
    fn automatic_changes_are_never_stored() {
        let now = Instant::now();
        let mut auto = AutoSave::new(&red(0));
        for level in 1..=200 {
            auto.follow(&red(level), now);
            assert!(!auto.is_pending());
            auto.update(&red(level), false, now);
            assert!(!auto.is_pending());
        }
        auto.update(&red(9), false, now);
        assert!(auto.is_pending(), "the user's own changes still are");
    }

    #[test]
    fn a_long_drag_is_saved_once_after_it_settles() {
        let start = Instant::now();
        let mut auto = AutoSave::new(&red(0));
        assert!(!auto.is_pending());
        let mut now = start;
        for level in 1..=200 {
            now += Duration::from_millis(50);
            auto.update(&red(level), true, now);
            assert_eq!(auto.wait(now), Some(DELAY));
        }
        assert_eq!(auto.wait(now + DELAY), Some(Duration::ZERO));
        auto.sent();
        auto.saved(red(200).stored(), now);
        auto.update(&red(200), false, now);
        // Choosing what is already stored doesn't write it again.
        auto.update(&red(200), true, now);
        assert!(!auto.is_pending());
    }

    #[test]
    fn live_settings_are_not_worth_a_write() {
        let now = Instant::now();
        let mut auto = AutoSave::new(&red(9));
        let mut s = red(9);
        s.live.pattern = Some(Pattern::Comet);
        s.live.speed = 250;
        s.setup.header_leds[0] = 30;
        auto.update(&s, false, now);
        // Nor are the colours of a live pattern, which would interrupt it on closing.
        s.board_live.pattern = Some(Pattern::Comet);
        s.board.color = Rgb(1, 2, 3);
        s.components.color = Rgb(1, 2, 3);
        s.brightness = 40;
        auto.update(&s, false, now);
        assert!(!auto.is_pending());
        // They count once that part is built in again.
        s.live.pattern = None;
        auto.update(&s, true, now);
        assert!(auto.is_pending() && !auto.is_urgent());
    }

    #[test]
    fn turning_live_lights_back_on_replaces_the_stored_darkness() {
        let now = Instant::now();
        let mut s = red(9);
        s.live.pattern = Some(Pattern::Comet);
        s.board_live.pattern = Some(Pattern::Comet);
        let mut auto = AutoSave::new(&s);
        s.power = false;
        auto.update(&s.applied(), false, now);
        assert!(auto.is_pending() && !auto.is_urgent());
        auto.sent();
        auto.saved(s.applied().stored(), now);
        s.power = true;
        auto.update(&s.applied(), false, now);
        assert!(auto.is_urgent());
        assert_eq!(auto.wait(now), Some(Duration::ZERO));
        auto.sent();
        auto.saved(s.stored(), now);
        auto.update(&s.applied(), false, now);
        assert!(!auto.is_pending() && !auto.is_urgent());
    }

    #[test]
    fn changes_during_a_save_and_failed_saves_are_tried_again() {
        let now = Instant::now();
        let mut auto = AutoSave::new(&red(0));
        auto.update(&red(1), true, now);
        auto.sent();
        auto.update(&red(2), true, now);
        auto.saved(red(1).stored(), now);
        assert!(auto.is_pending());
        auto.sent();
        auto.failed(now);
        assert_eq!(auto.wait(now), Some(Duration::ZERO));
        // A failure that has nothing to do with saving changes nothing.
        auto.sent();
        auto.saved(red(2).stored(), now);
        auto.failed(now);
        assert!(!auto.is_pending());
    }
}
