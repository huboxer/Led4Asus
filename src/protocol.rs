//! ASUS Aura USB messages: building requests and decoding replies. No I/O here.
//!
//! Every message is 65 bytes, starts with report ID 0xEC and is zero-padded.

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::wiring::{Numbering, Wiring};

pub const REPORT_ID: u8 = 0xEC;
pub const PACKET_LEN: usize = 65;
/// The colour message addresses LEDs with a 16-bit mask.
const MAX_COLOR_SLOTS: usize = 16;
pub const MAX_ARGB_LEDS: usize = 120;
const LEDS_PER_FRAME_PACKET: usize = 20;
/// The board's number in direct mode, where it differs from its effect channel.
pub const DIRECT_BOARD: u8 = 4;

pub const FIRST_GENERATION: u8 = 0x52;
/// Set in the LED count of a frame for headers that are numbered from sixteen
const MARK: u8 = 0x20;

pub const REPLY_FIRMWARE: u8 = 0x02;
pub const REPLY_CONFIG: u8 = 0x30;

pub type Packet = [u8; PACKET_LEN];

fn packet(body: &[u8]) -> Packet {
    let mut p = [0; PACKET_LEN];
    p[0] = REPORT_ID;
    p[1..=body.len()].copy_from_slice(body);
    p
}

pub fn request_firmware() -> Packet {
    packet(&[0x82])
}

pub fn request_config() -> Packet {
    packet(&[0xB0])
}

/// Stores the current state in the controller, so it survives a power cycle.
pub fn save() -> Packet {
    packet(&[0x3F, 0x55])
}

/// Makes "Gen 2" headers accept ordinary strips. OpenRGB and SignalRGB send this to every
/// board; here only the light check does, and only if a header doesn't react otherwise.
pub fn first_generation() -> Packet {
    packet(&[FIRST_GENERATION, 0x53, 0x00, 0x01])
}

/// What Armoury Crate sends first to a ROG STRIX X870-A.
pub fn enable_headers() -> [Packet; 2] {
    [packet(&[0x38, 0x01, 0x01]), packet(&[0x38, 0x00, 0x01])]
}

/// Which lighting state a message changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    On,
    Sleep,
}

impl Power {
    fn flag(self) -> u8 {
        (self == Power::Sleep) as u8
    }
}

pub fn set_effect(channel: u8, power: Power, effect: u8) -> Packet {
    packet(&[0x35, channel, 0x00, power.flag(), effect])
}

/// Sets the LEDs from `first` on, one colour each. They must fit the 16-bit mask, which
/// `Layout::decode` guarantees for the zones it returns.
pub fn set_colors(first: usize, power: Power, colors: &[Rgb]) -> Packet {
    let count = colors.len();
    assert!(first + count <= MAX_COLOR_SLOTS, "LED range out of bounds");
    let mask = (((1u32 << count) - 1) << first) as u16;
    let [hi, lo] = mask.to_be_bytes();
    let mut p = packet(&[0x36, hi, lo, power.flag()]);
    for (led, c) in (first..).zip(colors) {
        p[5 + led * 3..8 + led * 3].copy_from_slice(&[c.0, c.1, c.2]);
    }
    p
}

/// One colour per LED for a zone in direct mode. `target` is the addressable header,
/// counted from 0, or `DIRECT_BOARD`. The last message makes the whole frame visible at once.
pub fn direct_frame(target: u8, colors: &[Rgb]) -> Vec<Packet> {
    assert!(colors.len() <= MAX_ARGB_LEDS, "too many LEDs");
    let chunks = colors.chunks(LEDS_PER_FRAME_PACKET);
    let last = chunks.len().saturating_sub(1);
    chunks
        .enumerate()
        .map(|(i, leds)| {
            let apply = if i == last { 0x80 } else { 0 };
            let first = (i * LEDS_PER_FRAME_PACKET) as u8;
            let mut p = packet(&[0x40, apply | target, first, leds.len() as u8]);
            for (bytes, c) in p[5..].as_chunks_mut::<3>().0.iter_mut().zip(leds) {
                bytes.copy_from_slice(&[c.0, c.1, c.2]);
            }
            p
        })
        .collect()
}

/// The frame of a zone, in the form that `wiring` asks for.
pub fn zone_frame(target: u8, colors: &[Rgb], wiring: &Wiring) -> Vec<Packet> {
    let mut frame = direct_frame(target, colors);
    if wiring.headers == Numbering::Sixteen && target != DIRECT_BOARD {
        frame.iter_mut().for_each(|p| p[4] |= MARK);
    }
    frame
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl std::str::FromStr for Rgb {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("expected a colour like FF8800".into());
        }
        let n = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
        let [_, r, g, b] = n.to_be_bytes();
        Ok(Rgb(r, g, b))
    }
}

pub const EFFECT_OFF: u8 = 0;
/// The controller shows what `direct_frame` sends instead of running an effect.
pub const EFFECT_DIRECT: u8 = 0xFF;

/// Effects the controller runs by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
pub enum Effect {
    /// One steady colour
    Static,
    /// Fades one colour in and out
    Breathing,
    /// Flashes one colour
    Flashing,
    /// Cycles through all colours
    Cycle,
    Rainbow,
    CycleBreathing,
    /// One colour chasing along the LEDs, with a fade
    ChaseFade,
    CycleChaseFade,
    /// One colour chasing along the LEDs
    Chase,
    CycleChase,
    CycleWave,
    RainbowPulse,
    Flicker,
    GentleTransition,
    WavePropagation,
    WavePropagationPause,
    RedPulse,
}

impl Effect {
    pub fn code(self) -> u8 {
        match self {
            Effect::Static => 1,
            Effect::Breathing => 2,
            Effect::Flashing => 3,
            Effect::Cycle => 4,
            Effect::Rainbow => 5,
            Effect::CycleBreathing => 6,
            Effect::ChaseFade => 7,
            Effect::CycleChaseFade => 8,
            Effect::Chase => 9,
            Effect::CycleChase => 10,
            Effect::CycleWave => 11,
            Effect::RainbowPulse => 12,
            Effect::Flicker => 13,
            Effect::GentleTransition => 16,
            Effect::WavePropagation => 17,
            Effect::WavePropagationPause => 18,
            Effect::RedPulse => 19,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Effect::Static => "Static",
            Effect::Breathing => "Breathing",
            Effect::Flashing => "Flashing",
            Effect::Cycle => "Colour cycle",
            Effect::Rainbow => "Rainbow",
            Effect::CycleBreathing => "Cycle breathing",
            Effect::ChaseFade => "Chase fade",
            Effect::CycleChaseFade => "Cycle comet",
            Effect::Chase => "Chase",
            Effect::CycleChase => "Cycle chase",
            Effect::CycleWave => "Colour wave",
            Effect::RainbowPulse => "Rainbow pulse",
            Effect::Flicker => "Flicker",
            Effect::GentleTransition => "Gentle transition",
            Effect::WavePropagation => "Ripple",
            Effect::WavePropagationPause => "Ripple pause",
            Effect::RedPulse => "Red pulse",
        }
    }

    pub fn moves(self) -> bool {
        self != Effect::Static
    }

    pub fn takes_color(self) -> bool {
        matches!(
            self,
            Effect::Static
                | Effect::Breathing
                | Effect::Flashing
                | Effect::ChaseFade
                | Effect::Chase
        )
    }
}

pub fn parse_firmware(reply: &Packet) -> String {
    reply[2..18]
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| {
            if b.is_ascii_graphic() {
                *b as char
            } else {
                '?'
            }
        })
        .collect()
}

pub type Config = [u8; 60];

pub fn parse_config(reply: &Packet) -> Config {
    let mut config = [0; 60];
    config.copy_from_slice(&reply[4..64]);
    config
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneKind {
    /// Onboard LEDs plus the 4-pin RGB headers, which share one channel
    Board,
    /// A 3-pin addressable header
    Argb,
}

/// LEDs that always run the same effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    pub kind: ZoneKind,
    pub channel: u8,
    pub first_led: usize,
    pub led_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub onboard_leds: usize,
    pub rgb_headers: usize,
    pub argb_headers: usize,
    pub zones: Vec<Zone>,
}

impl Layout {
    /// Channel numbers are a guess for boards other than the B550M-PLUS with firmware
    /// AULA3-AR42-0222. There 0 is the board and 1 the addressable header. Its own channel
    /// list (request 0xB1) says 0-4 and 5, but effects sent to 2-5 do nothing.
    pub fn decode(config: &Config, firmware: &str) -> Result<Self, String> {
        let argb_headers = config[0x02] as usize;
        let fixed = config[0x1B] as usize;
        let mut rgb_headers = config[0x1D] as usize;
        if rgb_headers > fixed {
            // Several boards report headers that they can't control this way.
            rgb_headers = 0;
        }
        if fixed + argb_headers == 0 || fixed + argb_headers > MAX_COLOR_SLOTS {
            return Err(format!(
                "unexpected layout: {fixed} fixed LEDs, {rgb_headers} RGB headers, {argb_headers} addressable headers"
            ));
        }

        let mut zones = Vec::new();
        if fixed > 0 {
            zones.push(Zone {
                kind: ZoneKind::Board,
                channel: 0,
                first_led: 0,
                led_count: fixed,
            });
        }
        let first_channel = Numbering::guess(firmware).first_channel(fixed).unwrap_or(0);
        // The controller's own effects use one colour per addressable header.
        zones.extend((0..argb_headers).map(|n| Zone {
            kind: ZoneKind::Argb,
            channel: (first_channel + n) as u8,
            first_led: fixed + n,
            led_count: 1,
        }));
        Ok(Layout {
            onboard_leds: fixed - rgb_headers,
            rgb_headers,
            argb_headers,
            zones,
        })
    }

    /// The same lights with the channel numbers from `wiring`.
    pub fn wired(&self, wiring: &Wiring) -> Self {
        let mut layout = self.clone();
        let fixed = self.onboard_leds + self.rgb_headers;
        for zone in &mut layout.zones {
            match zone.kind {
                ZoneKind::Board if wiring.board_last => zone.channel = self.argb_headers as u8,
                ZoneKind::Board => {}
                ZoneKind::Argb => {
                    if let Some(first) = wiring.headers.first_channel(fixed) {
                        zone.channel = (first + zone.first_led - fixed) as u8;
                    }
                }
            }
        }
        layout
    }
}

/// Config table logged by a TUF GAMING B550M-PLUS (WI-FI) in OpenRGB issue #1506.
/// Used without hardware: dry runs, the demo and the tests.
pub const SAMPLE_CONFIG: Config = {
    let mut c = [0; 60];
    c[0] = 0x1E;
    c[1] = 0x9F;
    c[2] = 0x01;
    c[3] = 0x01;
    c[6] = 0x78;
    c[7] = 0x3C;
    c[27] = 0x05;
    c[28] = 0x06;
    c[29] = 0x02;
    c[30] = 0x01;
    c[31] = 0xF4;
    c
};

/// The sample with other numbers of LEDs and headers.
#[cfg(test)]
pub fn config_with(fixed: u8, rgb_headers: u8, argb_headers: u8) -> Config {
    let mut config = SAMPLE_CONFIG;
    config[0x02] = argb_headers;
    config[0x1B] = fixed;
    config[0x1D] = rgb_headers;
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_message_bytes() {
        let p = set_effect(1, Power::Sleep, Effect::Rainbow.code());
        assert_eq!(p[..6], [0xEC, 0x35, 1, 0, 1, 5]);
        assert!(p[6..].iter().all(|b| *b == 0));
    }

    #[test]
    fn board_color_covers_only_its_leds() {
        let p = set_colors(0, Power::On, &[Rgb(1, 2, 3); 5]);
        assert_eq!(p[..5], [0xEC, 0x36, 0x00, 0x1F, 0]);
        assert_eq!(p[5..20], [1, 2, 3].repeat(5));
        assert!(p[20..].iter().all(|b| *b == 0));
    }

    #[test]
    fn argb_color_goes_after_the_board_leds() {
        let p = set_colors(5, Power::On, &[Rgb(1, 2, 3)]);
        assert_eq!(p[2..4], [0x00, 0x20]);
        assert_eq!(p[20..23], [1, 2, 3]);
        assert!(p[5..20].iter().all(|b| *b == 0));
    }

    #[test]
    fn frame_is_split_and_applied_once() {
        let colors: Vec<_> = (0..45).map(|i| Rgb(i, 0, 100 + i)).collect();
        let sent = direct_frame(0, &colors);
        let heads: Vec<_> = sent.iter().map(|p| p[..5].to_vec()).collect();
        assert_eq!(
            heads,
            [
                [0xEC, 0x40, 0, 0, 20],
                [0xEC, 0x40, 0, 20, 20],
                [0xEC, 0x40, 0x80, 40, 5]
            ]
        );
        assert_eq!(sent[0][62..65], [19, 0, 119]);
        assert_eq!(sent[2][5..8], [40, 0, 140]);
        assert!(sent[2][20..].iter().all(|b| *b == 0));
    }

    #[test]
    fn color_reaches_the_last_slot() {
        let p = set_colors(15, Power::On, &[Rgb(1, 2, 3)]);
        assert_eq!(p[2..4], [0x80, 0x00]);
        assert_eq!(p[50..53], [1, 2, 3]);
        assert_eq!(
            set_colors(0, Power::On, &[Rgb(0, 0, 0); 16])[2..4],
            [0xFF, 0xFF]
        );
    }

    #[test]
    fn decodes_the_b550m_plus_layout() {
        let l = Layout::decode(&SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        assert_eq!((l.onboard_leds, l.rgb_headers, l.argb_headers), (3, 2, 1));
        let zones: Vec<_> = l
            .zones
            .iter()
            .map(|z| (z.channel, z.first_led, z.led_count))
            .collect();
        assert_eq!(zones, [(0, 0, 5), (1, 5, 1)]);
    }

    #[test]
    fn rejects_implausible_config() {
        assert!(Layout::decode(&[0; 60], "").is_err());
        assert!(Layout::decode(&[0xFF; 60], "").is_err());
    }

    /// Numbers from logs in OpenRGB's issues.
    #[test]
    fn decodes_other_real_boards() {
        for (fixed, rgb, argb, firmware, expected) in [
            // ROG STRIX X570-F: ten fixed LEDs, two of them on headers
            (10, 2, 2, "AULA3-6K75-0207", (8, 2, vec![0, 1, 2])),
            // PRIME X870-P: claims RGB headers but no fixed LEDs
            (0, 3, 3, "AULA3-AR32-0309", (0, 0, vec![0, 1, 2])),
            (1, 2, 3, "AULA3-AR32-0207", (1, 0, vec![0, 1, 2, 3])),
            // ROG STRIX B760-F: its headers are known to be on 3-5
            (3, 2, 3, "AULA3-AR32-0304", (1, 2, vec![0, 3, 4, 5])),
        ] {
            let l = Layout::decode(&config_with(fixed, rgb, argb), firmware).unwrap();
            let channels = l.zones.iter().map(|z| z.channel).collect();
            assert_eq!((l.onboard_leds, l.rgb_headers, channels), expected);
        }
    }

    /// Bytes from the Armoury Crate capture in OpenRGB issue #5910.
    #[test]
    fn numbering_from_sixteen_matches_the_capture() {
        let wiring = Wiring {
            headers: Numbering::Sixteen,
            ..Wiring::default()
        };
        let frame = zone_frame(2, &[Rgb(1, 2, 3); 36], &wiring);
        assert_eq!(frame[0][..5], [0xEC, 0x40, 0x02, 0, 0x34]);
        assert_eq!(frame[1][..5], [0xEC, 0x40, 0x82, 0x14, 0x30]);
        let board = zone_frame(DIRECT_BOARD, &[Rgb(1, 2, 3); 3], &wiring);
        assert_eq!(board[0][..5], [0xEC, 0x40, 0x84, 0, 3]);
        assert_eq!(wiring.prelude()[0][..5], [0xEC, 0x38, 1, 1, 0]);
        assert_eq!(wiring.prelude()[1][..5], [0xEC, 0x38, 0, 1, 0]);
    }

    #[test]
    fn parses_colors() {
        assert_eq!("#FF8000".parse(), Ok(Rgb(255, 128, 0)));
        assert_eq!("ff8000".parse(), Ok(Rgb(255, 128, 0)));
        for bad in [
            "",
            "FFF",
            "GG0000",
            "+12345",
            "FF80000",
            "\u{e9}\u{e9}\u{e9}",
        ] {
            assert!(bad.parse::<Rgb>().is_err(), "{bad}");
        }
    }
}
