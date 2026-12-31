//! What the lights should look like, and the messages that make it so.

use serde::{Deserialize, Serialize};

use crate::pattern::Live;
use crate::protocol::{
    self, DIRECT_BOARD, EFFECT_OFF, Effect, Layout, MAX_ARGB_LEDS, Packet, Power, Rgb, Zone,
    ZoneKind,
};
use crate::wiring::{Reach, Wiring};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// `None` is off
    pub effect: Option<Effect>,
    /// Kept while the effect doesn't use it, so switching back restores it
    pub color: Rgb,
}

impl Look {
    pub const OFF: Look = Look {
        effect: None,
        color: Rgb(0, 0, 0),
    };
}

/// Converts a screen (sRGB) colour to LED brightness levels. Screens show a value of 128
/// at about a fifth of full brightness but LEDs show it at half, so without this, mixed
/// colours come out wrong: orange looks yellow.
pub fn led_levels(color: Rgb) -> Rgb {
    let level = |v: u8| {
        let s = f32::from(v) / 255.0;
        let linear = if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
        // Keep very dark colours from turning fully off.
        ((linear * 255.0).round() as u8).max((v > 0) as u8)
    };
    Rgb(level(color.0), level(color.1), level(color.2))
}

/// Onboard LEDs of the B550M-PLUS. The controller counts the two 4-pin headers after them.
pub const BOARD_LEDS: u8 = 3;

/// `others` gives the zone's LEDs after the first their own colours.
pub fn zone_packets(
    zone: &Zone,
    power: Power,
    look: Look,
    others: Option<[Rgb; 2]>,
) -> Vec<Packet> {
    let mut colors = vec![look.color; zone.led_count];
    for (color, other) in colors.iter_mut().skip(1).zip(others.iter().flatten()) {
        *color = *other;
    }
    match look.effect {
        None => colors.fill(Rgb(0, 0, 0)),
        Some(effect) if effect.takes_color() => {
            colors.iter_mut().for_each(|c| *c = led_levels(*c));
        }
        Some(_) => colors.clear(),
    }
    let effect = look.effect.map_or(EFFECT_OFF, Effect::code);
    let mut out = vec![protocol::set_effect(zone.channel, power, effect)];
    if !colors.is_empty() {
        out.push(protocol::set_colors(zone.first_led, power, &colors));
    }
    out
}

/// Separate colours for the board's LEDs. The first one uses the board's main colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Split {
    pub on: bool,
    pub others: [Rgb; 2],
}

impl Default for Split {
    fn default() -> Self {
        Self {
            on: false,
            others: [Rgb(0, 255, 0), Rgb(0, 0, 255)],
        }
    }
}

fn board_live() -> Live {
    Live {
        leds: BOARD_LEDS,
        ..Default::default()
    }
}

/// Addressable headers that can show live patterns. The board itself comes right after
/// them in the controller's numbering.
pub const MAX_HEADERS: usize = protocol::DIRECT_BOARD as usize;

/// How often live patterns are redrawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Smoothness {
    Light,
    #[default]
    Balanced,
    Smooth,
}

impl Smoothness {
    pub fn frames_per_second(self) -> u32 {
        match self {
            Smoothness::Light => 20,
            Smoothness::Balanced => 30,
            Smoothness::Smooth => 60,
        }
    }
}

/// Describes the PC rather than the look, so it stays the same between effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// LEDs on each addressable header, or 0 if not set yet
    pub header_leds: [u8; MAX_HEADERS],
    pub smoothness: Smoothness,
    pub wiring: Wiring,
    /// Screen colours also follow full-screen games, which can disturb G-Sync and the like
    pub follow_games: bool,
    /// None always follows the main display. A chosen monitor is shared by both zones.
    pub display: Option<u64>,
}

impl Setup {
    /// Only what matters to built-in effects.
    pub fn wiring_only(&self) -> Self {
        Self {
            wiring: self.wiring,
            ..Self::default()
        }
    }
}

/// Board lighting while the PC is asleep or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Asleep {
    Unchanged,
    SameAsOn,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub board: Look,
    pub components: Look,
    pub asleep: Asleep,
    /// Takes the components over from `components` while it has a pattern
    #[serde(default)]
    pub live: Live,
    /// The same for the board
    #[serde(default = "board_live")]
    pub board_live: Live,
    #[serde(default)]
    pub split: Split,
    #[serde(default)]
    pub setup: Setup,
    #[serde(default = "on")]
    pub power: bool,
    /// Percent. Only for colours the user picks and for live patterns, because the
    /// controller chooses the colours of its other effects itself.
    #[serde(default = "full")]
    pub brightness: u8,
}

fn on() -> bool {
    true
}

fn full() -> u8 {
    100
}

impl Settings {
    pub fn new(look: Look) -> Self {
        Self {
            board: look,
            components: look,
            asleep: Asleep::Unchanged,
            live: Live::default(),
            board_live: board_live(),
            split: Split::default(),
            setup: Setup::default(),
            power: true,
            brightness: 100,
        }
    }

    /// What the lights should do once `power` is taken into account. Being off is a
    /// built-in effect like any other, so it needs no program to run.
    pub fn applied(&self) -> Self {
        if self.power {
            return *self;
        }
        let mut off = self.built_in();
        off.board = Look::OFF;
        off.components = Look::OFF;
        off.split.on = false;
        off.power = true;
        off
    }

    pub fn dim(&self, Rgb(r, g, b): Rgb) -> Rgb {
        let dim = |v: u8| (u32::from(v) * u32::from(self.brightness.min(100)) / 100) as u8;
        Rgb(dim(r), dim(g), dim(b))
    }

    fn dim_look(&self, look: Look) -> Look {
        Look {
            color: self.dim(look.color),
            ..look
        }
    }

    /// LEDs on an addressable header. Older settings had one number for all of them.
    pub fn header_leds(&self, header: usize) -> u8 {
        match self.setup.header_leds[header] {
            0 => self.live.leds,
            leds => leds,
        }
    }

    /// The same without live patterns, which the controller can't store or run alone.
    pub fn built_in(mut self) -> Self {
        self.live.pattern = None;
        self.board_live.pattern = None;
        self
    }

    /// Only the part that the controller can store.
    pub fn stored(&self) -> Self {
        Self {
            components: self.components,
            asleep: self.asleep,
            split: self.split,
            brightness: self.brightness,
            setup: self.setup.wiring_only(),
            ..Self::new(self.board)
        }
    }

    pub fn live(&self, kind: ZoneKind) -> &Live {
        match kind {
            ZoneKind::Board => &self.board_live,
            ZoneKind::Argb => &self.live,
        }
    }

    pub fn is_live(&self) -> bool {
        self.live.pattern.is_some() || self.board_live.pattern.is_some()
    }

    fn board_look(&self) -> (Look, Option<[Rgb; 2]>) {
        let others = self.split.others.map(|c| self.dim(c));
        (self.dim_look(self.board), self.split.on.then_some(others))
    }

    /// `None` means the app draws the zone.
    fn look(&self, kind: ZoneKind) -> Option<(Look, Option<[Rgb; 2]>)> {
        self.live(kind).pattern.is_none().then(|| match kind {
            ZoneKind::Board => self.board_look(),
            ZoneKind::Argb => (self.dim_look(self.components), None),
        })
    }

    fn asleep_look(&self) -> Option<(Look, Option<[Rgb; 2]>)> {
        match self.asleep {
            Asleep::Unchanged => None,
            Asleep::SameAsOn => Some(self.board_look()),
            Asleep::Off => Some((Look::OFF, None)),
        }
    }

    /// Messages for what differs from `shown`. Leaving the rest alone keeps a running
    /// effect in one zone from restarting while the other zone changes.
    pub fn packets(&self, layout: &Layout, shown: Option<&Settings>) -> Vec<Packet> {
        let wiring = &self.setup.wiring;
        let layout = layout.wired(wiring);
        // Reached in another way, so what was shown there means nothing.
        let shown = shown.filter(|s| s.setup.wiring == *wiring);
        let mut out = match shown {
            Some(_) => Vec::new(),
            None => wiring.prelude(),
        };
        let mut headers = 0..DIRECT_BOARD;
        for zone in &layout.zones {
            let target = match zone.kind {
                ZoneKind::Board => Some(DIRECT_BOARD),
                ZoneKind::Argb => headers.next(),
            };
            let look = self.look(zone.kind);
            if shown.map(|s| s.look(zone.kind)) != Some(look) {
                match (look, target) {
                    // The app draws these once, because the controller's effects don't
                    // reach this zone.
                    (Some((look, _)), Some(target))
                        if wiring.reach(zone.kind) == Reach::LiveOnly
                            && matches!(look.effect, None | Some(Effect::Static)) =>
                    {
                        let color = match look.effect {
                            None => Rgb(0, 0, 0),
                            Some(_) => led_levels(look.color),
                        };
                        let colors = [color; MAX_ARGB_LEDS];
                        out.extend(wiring.direct(&layout, zone));
                        out.extend(protocol::zone_frame(target, &colors, wiring));
                    }
                    (Some((look, others)), _) => {
                        out.extend(zone_packets(zone, Power::On, look, others));
                    }
                    (None, _) => out.extend(wiring.direct(&layout, zone)),
                }
            }
            if zone.kind == ZoneKind::Board
                && let Some((look, others)) = self.asleep_look()
                && shown.and_then(Settings::asleep_look) != Some((look, others))
            {
                out.extend(zone_packets(zone, Power::Sleep, look, others));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Look = Look {
        effect: Some(Effect::Static),
        color: Rgb(255, 0, 0),
    };
    const RAINBOW: Look = Look {
        effect: Some(Effect::Rainbow),
        color: Rgb(255, 0, 0),
    };

    fn heads(s: Settings, shown: Option<Settings>) -> Vec<[u8; 6]> {
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        s.packets(&layout, shown.as_ref())
            .iter()
            .map(|p| p[..6].try_into().unwrap())
            .collect()
    }

    #[test]
    fn mixed_colors_are_converted_and_pure_ones_are_not() {
        assert_eq!(led_levels(Rgb(255, 128, 0)), Rgb(255, 55, 0));
        assert_eq!(led_levels(Rgb(255, 0, 255)), Rgb(255, 0, 255));
        assert_eq!(led_levels(Rgb(5, 1, 0)), Rgb(1, 1, 0));
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let orange = Look {
            color: Rgb(255, 128, 0),
            ..RED
        };
        let sent = zone_packets(&layout.zones[0], Power::On, orange, None);
        assert_eq!(sent[1][5..8], [255, 55, 0]);
    }

    #[test]
    fn first_time_sends_every_zone() {
        let s = Settings {
            board: RED,
            components: RAINBOW,
            asleep: Asleep::Off,
            ..Settings::new(RED)
        };
        assert_eq!(
            heads(s, None),
            [
                [0xEC, 0x35, 0, 0, 0, 1],
                [0xEC, 0x36, 0, 0x1F, 0, 255],
                [0xEC, 0x35, 0, 0, 1, 0],
                [0xEC, 0x36, 0, 0x1F, 1, 0],
                [0xEC, 0x35, 1, 0, 0, 5],
            ]
        );
        assert!(heads(s, Some(s)).is_empty());
    }

    #[test]
    fn changing_the_board_leaves_the_components_alone() {
        let before = Settings {
            board: RED,
            components: RAINBOW,
            asleep: Asleep::Unchanged,
            ..Settings::new(RED)
        };
        let after = Settings {
            board: Look::OFF,
            ..before
        };
        let sent = heads(after, Some(before));
        assert_eq!(
            sent,
            [[0xEC, 0x35, 0, 0, 0, 0], [0xEC, 0x36, 0, 0x1F, 0, 0]]
        );
    }

    #[test]
    fn sleep_lighting_follows_the_board() {
        let before = Settings {
            board: RED,
            components: RED,
            asleep: Asleep::SameAsOn,
            ..Settings::new(RED)
        };
        let after = Settings {
            board: RAINBOW,
            ..before
        };
        assert_eq!(
            heads(after, Some(before)),
            [[0xEC, 0x35, 0, 0, 0, 5], [0xEC, 0x35, 0, 0, 1, 5]]
        );
    }

    #[test]
    fn live_pattern_takes_over_the_components_and_gives_them_back() {
        let plain = Settings {
            board: RED,
            components: RAINBOW,
            asleep: Asleep::Unchanged,
            ..Settings::new(RED)
        };
        let mut live = plain;
        live.live.pattern = Some(crate::pattern::Pattern::Comet);
        assert_eq!(heads(live, Some(plain)), [[0xEC, 0x35, 1, 0, 0, 0xFF]]);
        assert_eq!(
            heads(live.built_in(), Some(live)),
            [[0xEC, 0x35, 1, 0, 0, 5]]
        );
        // Colour, length and speed only affect the frames.
        let mut faster = live;
        faster.live.speed = 200;
        faster.components.color = Rgb(1, 2, 3);
        assert!(heads(faster, Some(live)).is_empty());
    }

    #[test]
    fn settings_from_before_live_patterns_still_load() {
        let old = r#"(board:(effect:None,color:(1,2,3)),components:(effect:None,color:(1,2,3)),asleep:Off)"#;
        let s: Settings = ron::from_str(old).unwrap();
        assert_eq!(s.live, Live::default());
        assert_eq!(s.board_live.leds, 3);
        assert!(!s.split.on);
    }

    #[test]
    fn split_gives_each_board_led_its_color() {
        let mut s = Settings::new(RED);
        s.split.on = true;
        s.asleep = Asleep::SameAsOn;
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let sent = s.packets(&layout, None);
        // Three LEDs, then the two 4-pin headers in the main colour.
        let colors = [
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [255, 0, 0],
            [255, 0, 0],
        ];
        for awake_or_asleep in [&sent[1], &sent[3]] {
            assert_eq!(awake_or_asleep[1..4], [0x36, 0, 0x1F]);
            assert_eq!(awake_or_asleep[5..20], colors.concat());
        }
        // The components keep one colour.
        assert_eq!(sent[5][20..23], [255, 0, 0]);
    }

    #[test]
    fn board_can_go_live_alone() {
        let before = Settings::new(RED);
        let mut live = before;
        live.board_live.pattern = Some(crate::pattern::Pattern::Comet);
        assert_eq!(heads(live, Some(before)), [[0xEC, 0x35, 0, 0, 0, 0xFF]]);
        assert!(live.is_live() && !live.built_in().is_live());
    }

    #[test]
    fn off_needs_no_program_and_comes_back_as_it_was() {
        let mut s = Settings::new(RED);
        s.live.pattern = Some(crate::pattern::Pattern::Comet);
        s.split.on = true;
        s.power = false;
        let off = s.applied();
        assert!(!off.is_live());
        let sent = heads(off, None);
        let effects: Vec<_> = sent.iter().filter(|p| p[1] == 0x35).map(|p| p[5]).collect();
        assert_eq!(effects, [EFFECT_OFF; 2]);
        s.power = true;
        assert_eq!(s.applied(), s);
    }

    #[test]
    fn brightness_dims_chosen_colors() {
        let mut s = Settings::new(RED);
        s.brightness = 50;
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let sent = s.packets(&layout, None);
        // Half as bright to the eye is about a fifth of the power.
        assert_eq!(sent[1][5], led_levels(Rgb(127, 0, 0)).0);
        assert_ne!(s.stored(), Settings::new(RED));
    }

    #[test]
    fn headers_without_effects_still_turn_off_and_show_plain_colors() {
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let mut s = Settings::new(RED);
        s.setup.wiring.headers_reach = Reach::LiveOnly;
        let frames = |s: &Settings, shown| -> Vec<Packet> {
            let all = s.packets(&layout, shown);
            assert!(all.iter().any(|p| p[..6] == [0xEC, 0x35, 1, 0, 0, 0xFF]));
            all.into_iter().filter(|p| p[1] == 0x40).collect()
        };
        let red = frames(&s, None);
        assert_eq!(red.len(), 6);
        assert!(red.iter().all(|p| p[5..8] == [255, 0, 0]));
        // Drawn once: nothing is sent again while it stays the same.
        assert!(s.packets(&layout, Some(&s)).is_empty());
        let off = Settings { power: false, ..s }.applied();
        assert!(
            frames(&off, Some(&s))
                .iter()
                .all(|p| p[5..].iter().all(|b| *b == 0))
        );
    }

    #[test]
    fn a_new_way_to_reach_the_lights_sends_everything_again() {
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let before = Settings::new(RED);
        let mut s = before;
        s.setup.wiring.first_generation = true;
        let sent = s.packets(&layout, Some(&before));
        assert_eq!(sent[0][..5], [0xEC, 0x52, 0x53, 0, 1]);
        assert_eq!(sent[1..], before.packets(&layout, None));
        assert!(s.packets(&layout, Some(&s)).is_empty());
    }

    #[test]
    fn settings_from_before_the_light_check_still_load() {
        let old = "(board:(effect:Some(Static),color:(255,0,0)),components:(effect:None,color:(1,2,3)),\
                   asleep:Off,live:(pattern:Some(Comet),second:(0,0,255),leds:12,speed:100),\
                   setup:(header_leds:(12,0,0,0),smoothness:Smooth),power:true,brightness:80)";
        let s: Settings = ron::from_str(old).unwrap();
        assert_eq!(s.setup.wiring, Wiring::default());
        assert_eq!((s.header_leds(0), s.brightness), (12, 80));
        assert_eq!(
            ron::from_str::<Settings>(&ron::to_string(&s).unwrap()),
            Ok(s)
        );
    }
}
