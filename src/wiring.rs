//! How to reach the lights of a particular motherboard, and finding that out.
//!
//! The channel numbers for the controller's own effects differ between ASUS boards, even
//! between boards with the same firmware, and what the controller reports about them isn't
//! reliable. So the light check tries the ways that people have measured on real boards
//! and asks what lit up. It never tries anything else.

use serde::{Deserialize, Serialize};

use crate::lighting::{Look, Settings};
use crate::pattern::Pattern;
use crate::protocol::{self, EFFECT_DIRECT, Effect, Layout, Packet, Power, Rgb, Zone, ZoneKind};

/// How the addressable headers are numbered. The names say where they start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Numbering {
    /// What fits the firmware best
    #[default]
    Auto,
    /// Right after the board's channel, as on the B550M-PLUS
    One,
    /// Measured on a ProArt X670E-CREATOR (OpenRGB !3752)
    Zero,
    /// After one channel for each fixed LED, as on a ROG STRIX B760-F (OpenRGB !3971)
    AfterBoard,
    /// Captured from Armoury Crate on a ROG STRIX X870-A (OpenRGB #5910)
    Sixteen,
}

impl Numbering {
    pub fn guess(firmware: &str) -> Self {
        if firmware.starts_with("AULA3-AR32") {
            Numbering::AfterBoard
        } else {
            Numbering::One
        }
    }

    /// The first header's channel, or `None` to leave it as it is.
    pub fn first_channel(self, fixed_leds: usize) -> Option<usize> {
        match self {
            Numbering::Auto => None,
            Numbering::One => Some(usize::from(fixed_leds > 0)),
            Numbering::Zero => Some(0),
            Numbering::AfterBoard => Some(fixed_leds),
            Numbering::Sixteen => Some(0x10),
        }
    }
}

/// Which kinds of effects a part of the lights responds to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    #[default]
    Everything,
    LiveOnly,
    BuiltInOnly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wiring {
    pub headers: Numbering,
    /// The board's channel comes after the headers instead of being 0
    pub board_last: bool,
    /// "Gen 2" headers need to be told to accept ordinary strips
    pub first_generation: bool,
    pub board_reach: Reach,
    pub headers_reach: Reach,
}

impl Wiring {
    pub fn reach(&self, kind: ZoneKind) -> Reach {
        match kind {
            ZoneKind::Board => self.board_reach,
            ZoneKind::Argb => self.headers_reach,
        }
    }

    fn reach_mut(&mut self, kind: ZoneKind) -> &mut Reach {
        match kind {
            ZoneKind::Board => &mut self.board_reach,
            ZoneKind::Argb => &mut self.headers_reach,
        }
    }

    /// What the controller has to be told before anything else. Nothing, on most boards.
    pub fn prelude(&self) -> Vec<Packet> {
        let mut out = Vec::new();
        if self.first_generation {
            out.push(protocol::first_generation());
        }
        if self.headers == Numbering::Sixteen {
            out.extend(protocol::enable_headers());
        }
        out
    }

    /// Lets the app draw `zone`, which is one of `layout`'s.
    pub fn direct(&self, layout: &Layout, zone: &Zone) -> Vec<Packet> {
        let mut channels = vec![usize::from(zone.channel)];
        if zone.kind == ZoneKind::Argb && self.headers_reach == Reach::LiveOnly {
            // Which channel did it can't be seen, because an earlier try may have switched
            // the header over already. So switch every channel that could be it.
            let board = layout.zones.iter().find(|z| z.kind == ZoneKind::Board);
            let fixed = board.map_or(0, |z| z.led_count);
            for start in [Numbering::One, Numbering::Zero, Numbering::AfterBoard] {
                let channel = start.first_channel(fixed).unwrap_or(0) + zone.first_led - fixed;
                let is_board = board.is_some_and(|z| usize::from(z.channel) == channel);
                if !is_board && !channels.contains(&channel) {
                    channels.push(channel);
                }
            }
        }
        let direct = |channel| protocol::set_effect(channel as u8, Power::On, EFFECT_DIRECT);
        channels.into_iter().map(direct).collect()
    }
}

/// What someone saw while the lights were told to switch between blue and white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Both,
    /// Only the controller's own effect
    Blue,
    /// Only what the app draws
    White,
    Nothing,
    /// There are no lights to look at
    NotThere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Found(Reach),
    NotFound,
    NotThere,
}

/// Goes through the parts of the lights, trying other ways to reach them if needed.
#[derive(Clone, Debug)]
pub struct Check {
    layout: Layout,
    /// Still to check, the current one first
    parts: Vec<ZoneKind>,
    tries: Vec<Wiring>,
    attempt: usize,
    /// The way that worked partly, in case nothing works fully
    best: Option<(Wiring, Reach)>,
    wiring: Wiring,
    outcomes: Vec<(ZoneKind, Outcome)>,
}

impl Check {
    pub fn new(layout: &Layout) -> Self {
        let has = |kind| layout.zones.iter().any(|z| z.kind == kind);
        let mut check = Self {
            layout: layout.clone(),
            parts: [ZoneKind::Board, ZoneKind::Argb]
                .into_iter()
                .filter(|kind| has(*kind))
                .collect(),
            tries: Vec::new(),
            attempt: 0,
            best: None,
            wiring: Wiring::default(),
            outcomes: Vec::new(),
        };
        check.tries = check.tries();
        check
    }

    /// The part to look at now, or `None` when all are done.
    pub fn part(&self) -> Option<ZoneKind> {
        self.parts.first().copied()
    }

    /// The current try, counted from 1, and how many there are at most.
    pub fn progress(&self) -> (usize, usize) {
        (self.attempt + 1, self.tries.len())
    }

    /// The best way found so far to reach all lights.
    pub fn wiring(&self) -> Wiring {
        self.wiring
    }

    pub fn outcomes(&self) -> &[(ZoneKind, Outcome)] {
        &self.outcomes
    }

    /// Different ways to reach the current part, the likeliest first.
    fn tries(&self) -> Vec<Wiring> {
        let base = self.wiring;
        let ways = match self.part() {
            None => vec![],
            Some(ZoneKind::Board) => vec![
                base,
                Wiring {
                    board_last: true,
                    ..base
                },
            ],
            Some(ZoneKind::Argb) => {
                let way = |headers, first_generation| Wiring {
                    headers,
                    first_generation,
                    ..base
                };
                // Each includes what the ones before it changed.
                vec![
                    way(Numbering::Auto, false),
                    way(Numbering::Auto, true),
                    way(Numbering::One, true),
                    way(Numbering::Zero, true),
                    way(Numbering::AfterBoard, true),
                    way(Numbering::Sixteen, true),
                ]
            }
        };
        // On many boards some of these come down to the same messages.
        let messages = |way: &Wiring| (way.prelude(), self.layout.wired(way));
        let mut tries: Vec<Wiring> = Vec::new();
        for way in ways {
            if !tries.iter().any(|t| messages(t) == messages(&way)) {
                tries.push(way);
            }
        }
        tries
    }

    /// What the lights should show now: only the current part is on, in blue drawn by the
    /// controller or in white drawn by the app. These colours look the same on strips that
    /// swap red and green.
    pub fn settings(&self, white: bool) -> Settings {
        let mut s = Settings::new(Look::OFF);
        // Bright enough to see, but easy on the headers' power supply.
        s.brightness = 70;
        let blue = Look {
            effect: Some(Effect::Static),
            color: Rgb(0, 0, 255),
        };
        let solid = white.then_some(Pattern::Solid);
        match self.part() {
            Some(ZoneKind::Board) => (s.board, s.board_live.pattern) = (blue, solid),
            Some(ZoneKind::Argb) => (s.components, s.live.pattern) = (blue, solid),
            None => {}
        }
        s.setup.wiring = self.tries.get(self.attempt).copied().unwrap_or(self.wiring);
        s
    }

    pub fn answer(&mut self, seen: Seen) {
        let (Some(part), Some(mut way)) = (self.part(), self.tries.get(self.attempt).copied())
        else {
            return;
        };
        let reach = match seen {
            Seen::Both => Some(Reach::Everything),
            Seen::Blue => Some(Reach::BuiltInOnly),
            Seen::White => Some(Reach::LiveOnly),
            Seen::Nothing | Seen::NotThere => None,
        };
        if let Some(reach) = reach {
            *way.reach_mut(part) = reach;
            if reach == Reach::Everything || self.best.is_none() {
                self.best = Some((way, reach));
            }
        }
        self.attempt += 1;
        let more = self.attempt < self.tries.len();
        if more && seen != Seen::Both && seen != Seen::NotThere {
            return;
        }
        let outcome = match self.best.take() {
            Some((way, reach)) => {
                self.wiring = way;
                Outcome::Found(reach)
            }
            None if seen == Seen::NotThere => Outcome::NotThere,
            None => Outcome::NotFound,
        };
        self.outcomes.push((part, outcome));
        self.parts.remove(0);
        self.attempt = 0;
        self.tries = self.tries();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{SAMPLE_CONFIG, config_with};

    /// A made-up controller that only reacts to its own way of numbering.
    struct Board {
        layout: Layout,
        needs_first_generation: bool,
        needs_enabling: bool,
        effects: bool,
        // State
        ready: bool,
        /// For each zone: in direct mode, showing blue, showing white
        zones: Vec<(bool, bool, bool)>,
    }

    impl Board {
        fn new(layout: &Layout, real: Wiring) -> Self {
            Self {
                layout: layout.wired(&real),
                needs_first_generation: real.first_generation,
                needs_enabling: real.headers == Numbering::Sixteen,
                effects: real.headers_reach == Reach::Everything,
                ready: !real.first_generation && real.headers != Numbering::Sixteen,
                zones: vec![(false, false, false); layout.zones.len()],
            }
        }

        fn receive(&mut self, p: &Packet) {
            self.ready |= self.needs_first_generation && p[1] == 0x52;
            self.ready |= self.needs_enabling && p[1] == 0x38;
            for (i, zone) in self.layout.zones.iter().enumerate() {
                let argb = zone.kind == ZoneKind::Argb;
                if argb && !self.ready {
                    continue;
                }
                let (direct, blue, white) = &mut self.zones[i];
                match p[1] {
                    0x35 if p[2] == zone.channel && p[4] == 0 => {
                        let effects = self.effects || !argb;
                        if p[5] == 0xFF || effects {
                            *direct = p[5] == 0xFF;
                            (*blue, *white) = (p[5] == 1, false);
                        }
                    }
                    0x40 if *direct => {
                        let first = self.layout.zones.iter().position(|z| z.kind == zone.kind);
                        let own = if argb { (i - first.unwrap()) as u8 } else { 4 };
                        if p[2] & 0x7F == own && p[3] == 0 {
                            *white = p[5] > 0;
                        }
                    }
                    _ => {}
                }
            }
        }

        /// Runs the whole check, answering what the lights really do.
        fn check(&mut self, reported: &Layout) -> Check {
            let mut check = Check::new(reported);
            let mut shown = None;
            while let Some(part) = check.part() {
                let mut saw = [false; 2];
                for white in [false, true, false, true] {
                    let settings = check.settings(white);
                    for p in settings.packets(reported, shown.as_ref()) {
                        self.receive(&p);
                    }
                    if white {
                        let target = if part == ZoneKind::Board { 4 } else { 0 };
                        for p in protocol::direct_frame(target, &[Rgb(200, 200, 200)]) {
                            self.receive(&p);
                        }
                    }
                    shown = Some(settings);
                    let i = self.layout.zones.iter().position(|z| z.kind == part);
                    let (_, blue, lit) = self.zones[i.unwrap()];
                    saw[usize::from(white)] |= if white { lit } else { blue };
                }
                check.answer(match saw {
                    [true, true] => Seen::Both,
                    [true, false] => Seen::Blue,
                    [false, true] => Seen::White,
                    [false, false] => Seen::Nothing,
                });
            }
            check
        }
    }

    #[test]
    fn the_check_finds_every_known_way() {
        // Fixed LEDs, RGB headers, ARGB headers and firmware of real boards.
        let boards = [
            (5, 2, 1, "AULA3-AR42-0222"),
            (8, 3, 3, "AULA3-6K75-0207"),
            (3, 2, 3, "AULA3-AR32-0309"),
            (1, 2, 3, "AULA3-AR32-0207"),
            (0, 3, 3, "AULA3-AR32-0309"),
            (0, 0, 3, "AULA3-AR36-0104"),
        ];
        use Numbering::{AfterBoard, One, Sixteen, Zero};
        for (fixed, rgb, argb, firmware) in boards {
            let reported = Layout::decode(&config_with(fixed, rgb, argb), firmware).unwrap();
            for headers in [One, Zero, AfterBoard, Sixteen] {
                for first_generation in [false, true] {
                    for headers_reach in [Reach::Everything, Reach::LiveOnly] {
                        let real = Wiring {
                            headers,
                            first_generation: first_generation && headers != Sixteen,
                            // It can't share a channel with the first header.
                            board_last: headers == Zero && fixed > 0,
                            headers_reach,
                            ..Wiring::default()
                        };
                        let mut board = Board::new(&reported, real);
                        let check = board.check(&reported);
                        let found = check.wiring();
                        let name = format!("{firmware} {fixed} {real:?} -> {found:?}");
                        assert_eq!(found.headers_reach, headers_reach, "{name}");

                        // It must also work from scratch, after the PC restarts.
                        let mut board = Board::new(&reported, real);
                        let blue = Look {
                            effect: Some(Effect::Static),
                            color: Rgb(0, 0, 255),
                        };
                        let mut s = Settings::new(blue);
                        s.setup.wiring = found;
                        s.live.pattern = Some(Pattern::Solid);
                        s.board_live.pattern = Some(Pattern::Solid);
                        let mut sent = s.packets(&reported, None);
                        sent.push(protocol::direct_frame(4, &[Rgb(9, 9, 9)])[0]);
                        for header in 0..argb {
                            sent.push(protocol::direct_frame(header, &[Rgb(9, 9, 9)])[0]);
                        }
                        sent.iter().for_each(|p| board.receive(p));
                        assert!(board.zones.iter().all(|z| z.2), "live: {name}");
                        if headers_reach == Reach::Everything {
                            let sent = s.built_in().packets(&reported, Some(&s));
                            sent.iter().for_each(|p| board.receive(p));
                            assert!(board.zones.iter().all(|z| z.1), "built in: {name}");
                        }
                        assert!(
                            check
                                .outcomes()
                                .iter()
                                .all(|(_, o)| matches!(o, Outcome::Found(_))),
                            "{name}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_tested_board_needs_nothing_special() {
        let layout = Layout::decode(&SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let mut check = Check::new(&layout);
        check.answer(Seen::Both);
        check.answer(Seen::Both);
        assert_eq!(check.part(), None);
        assert_eq!(check.wiring(), Wiring::default());
        assert!(check.wiring().prelude().is_empty());
    }

    #[test]
    fn lights_that_never_react_leave_everything_as_it_was() {
        let layout = Layout::decode(&SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let mut check = Check::new(&layout);
        check.answer(Seen::NotThere);
        assert_eq!(check.progress(), (1, 5));
        for _ in 0..5 {
            assert_eq!(check.part(), Some(ZoneKind::Argb));
            check.answer(Seen::Nothing);
        }
        assert_eq!(check.part(), None);
        assert_eq!(check.wiring(), Wiring::default());
        assert_eq!(
            check.outcomes(),
            [
                (ZoneKind::Board, Outcome::NotThere),
                (ZoneKind::Argb, Outcome::NotFound)
            ]
        );
    }

    #[test]
    fn nothing_is_stored_and_only_known_messages_are_sent() {
        for (fixed, firmware) in [(5, "AULA3-AR42-0222"), (3, "AULA3-AR32-0309")] {
            let layout = Layout::decode(&config_with(fixed, 2, 3), firmware).unwrap();
            let mut check = Check::new(&layout);
            while check.part().is_some() {
                for white in [false, true] {
                    for p in check.settings(white).packets(&layout, None) {
                        let known = match p[1] {
                            0x35 | 0x36 | 0x40 => true,
                            0x52 => p[2..6] == [0x53, 0, 1, 0],
                            0x38 => p[3..6] == [1, 0, 0],
                            _ => false,
                        };
                        assert!(known, "{:02X?}", &p[..8]);
                    }
                }
                check.answer(Seen::Nothing);
            }
        }
    }
}
