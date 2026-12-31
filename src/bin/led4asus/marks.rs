//! Pixel icons for the gallery. The strip previews still use blended light.
use aura::pattern::Pattern;
use aura::protocol::Effect;
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, vec2};

use crate::theme::{self, blend};

#[derive(Clone, Copy)]
pub enum LookIcon {
    Live(Pattern),
    BuiltIn(Option<Effect>),
}

impl LookIcon {
    pub fn label(self) -> &'static str {
        match self {
            Self::Live(p) => p.label(),
            Self::BuiltIn(e) => e.map_or("Off", Effect::label),
        }
    }

    pub fn detail(self) -> &'static str {
        use Effect::*;
        use LookIcon::*;
        match self {
            Live(Pattern::RainbowFlow) => "A rainbow flows along the strip",
            Live(Pattern::TwoColorWave) => "Two colours blend in waves",
            Live(Pattern::Comet) => "A bright point leaves a fading tail",
            Live(Pattern::Scanner) => "Light sweeps back and forth",
            Live(Pattern::Twinkle) => "Small lights sparkle at random",
            Live(Pattern::Fire) => "Warm reds and oranges flicker",
            Live(Pattern::Aurora) => "Curtains of light drift across",
            Live(Pattern::Tide) => "Waves roll in and leave foam",
            Live(Pattern::LavaLamp) => "Warm blobs melt together and split",
            Live(Pattern::Plasma) => "Colours swirl into each other",
            Live(Pattern::Sunrise) => "Night slowly turns into day",
            Live(Pattern::MeteorShower) => "Falling stars break up as they go",
            Live(Pattern::Orbit) => "Two lights circle in opposite ways",
            Live(Pattern::Radar) => "A beam sweeps and finds echoes",
            Live(Pattern::Fireflies) => "Little lights wander in the dark",
            Live(Pattern::Candle) => "A small flame in a light breeze",
            Live(Pattern::Raindrops) => "Drops land and send out rings",
            Live(Pattern::Storm) => "Dark clouds with sudden lightning",
            Live(Pattern::DigitalRain) => "Code trickles down the strip",
            Live(Pattern::Fireworks) => "Rockets climb and burst into sparks",
            Live(Pattern::Heartbeat) => "Two soft beats, then a rest",
            Live(Pattern::Beacon) => "Two sides take turns to flash",
            Live(Pattern::Bounce) => "Balls bounce, each to its own height",
            Live(Pattern::Stacker) => "Blocks slide in and pile up",
            Live(Pattern::Chomper) => "A hungry dot, chased by ghosts",
            Live(Pattern::PingPong) => "A ball flies between two paddles",
            Live(Pattern::BeatPulse) => "All lights jump with the beat",
            Live(Pattern::Equalizer) => "Deep sounds on one end, high on the other",
            Live(Pattern::SoundMeter) => "Louder music fills more of the strip",
            Live(Pattern::SoundWaves) => "Each beat travels along the strip",
            Live(Pattern::BassBloom) => "Bass blooms from the centre on each kick",
            Live(Pattern::Stardust) => "High notes sparkle over a low glow",
            Live(Pattern::Duet) => "Low and high notes cross like spotlights",
            Live(Pattern::ScreenColors) => "Matches your chosen display, left to right",
            BuiltIn(Some(Static)) => "Steady light in one colour",
            BuiltIn(Some(Breathing)) => "One colour fades in and out",
            BuiltIn(Some(Flashing)) => "One colour blinks on and off",
            BuiltIn(Some(Cycle)) => "All lights cycle through colours",
            BuiltIn(Some(Rainbow)) => "A moving band of colours",
            BuiltIn(Some(CycleBreathing)) => "Each breath brings a new colour",
            BuiltIn(Some(ChaseFade)) => "A trail fades as it moves",
            BuiltIn(Some(CycleChaseFade)) => "A fading trail changes colour",
            BuiltIn(Some(Chase)) => "A band of light moves in a loop",
            BuiltIn(Some(CycleChase)) => "A moving band changes colour",
            BuiltIn(Some(CycleWave)) => "Waves shift in colour and intensity",
            BuiltIn(Some(RainbowPulse)) => "A rainbow travels in pulses",
            BuiltIn(Some(Flicker)) => "Brief flashes of random colours",
            BuiltIn(Some(GentleTransition)) => "One colour melts into the next",
            BuiltIn(Some(WavePropagation)) => "Colour spreads from the centre",
            BuiltIn(Some(WavePropagationPause)) => "Each ripple pauses before the next",
            BuiltIn(Some(RedPulse)) => "Red light pulses softly",
            BuiltIn(None) => "Turn off this zone",
            Live(Pattern::CountLeds | Pattern::Solid) => "",
        }
    }

    fn pixels(self) -> &'static str {
        use Effect::*;
        use LookIcon::*;
        match self {
            Live(Pattern::RainbowFlow) => {
                "...rrr... ..rooor.. .royyyor. roygggyor oygbbbgyo ygbvvvbgy gbv...vbg bv.....vb"
            }
            Live(Pattern::TwoColorWave) => {
                "..bb..... .b..b...b b....bbb. ......... ..pp..... .p..p...p p....ppp."
            }
            Live(Pattern::Comet) => {
                ".......x. ....x.xx. ...x.xxx. ..x.xxx.. .xx##x... .x#**#..x .#***#... ..###...."
            }
            Live(Pattern::Scanner) => {
                ".x.....x. .x..#..x. .x..*..x. .x#***#x. .x..*..x. .x..#..x. .x.....x."
            }
            Live(Pattern::Twinkle) => {
                "......v.. ..b..v*v. ......v.. ...v..... ..v*v.... .v***v..b ..v*v.... ...v...v."
            }
            Live(Pattern::Fire) => {
                "....r.... ....rr... ...ror... .r.roor.. .rrooyor. .rooyyor. .roy*yyr. ..oyyyo.. ...ooo..."
            }
            Live(Pattern::Aurora) => {
                "...g..... ..gg...g. .ggb..gg. .gbb.ggb. .gbv.gbb. .bv..bbv. .v...bv.. .....v..."
            }
            Live(Pattern::Tide) => {
                "...**.... ..*bb*... .*b...*.. .b....... bb....**. bbb.**bb* bbbbbbbbb vbbbvbbbv"
            }
            Live(Pattern::LavaLamp) => {
                "...xxx... ..xoo.x.. ..xoo.x.. .x.....x. .x..rr.x. .x.rrr.x. .xoo...x. ..ooooo.. ..xxxxx.."
            }
            Live(Pattern::Plasma) => {
                "..pppv... .pp..vvv. pp.bb..vv pv.bpp.bv vv..pp.bb .vvv..bb. ...vbbb.."
            }
            Live(Pattern::Sunrise) => {
                "....y.... .y.....y. ...ooo... ..oyyyo.. y.oyyyo.y rrrrrrrrr ..vvvvv.. ...vvv..."
            }
            Live(Pattern::MeteorShower) => {
                "....b...b ...b...b. ..b...b.. .*...b... ....b...b ...b...b. ..*...b.. .....*..."
            }
            Live(Pattern::Orbit) => {
                "...bbb... ..b...b.. .b.....#. .b..*..#. .p.....#. ..p...p.. ...ppp..."
            }
            Live(Pattern::Radar) => {
                "..ggggg.. .g....yg. g....y..g g...y...g g...*...g g.......g .g.*...g. ..ggggg.."
            }
            Live(Pattern::Fireflies) => {
                ".y....... yoy....g. .y....gyg .......g. ...y..... ..yoy.... ...y...y."
            }
            Live(Pattern::Candle) => {
                "....o.... ...oo.... ...oyo... ...y*y... ....y.... ...xxx... ...###... ...###... ...###..."
            }
            Live(Pattern::Raindrops) => {
                "....b.... ....b.... ...bbb... ...b*b... ....b.... .bb...bb. b..bbb..b .bb...bb."
            }
            Live(Pattern::Storm) => {
                "..vvvv... .vvvvvvv. vbvvvbvvv .bbbybbb. ...yy.... ..yyyy... ....yy... ....y.... ...y....."
            }
            Live(Pattern::DigitalRain) => {
                "g..*..g.. g..g..g.* *..g....g ...g..g.g .g....g.. .g.g..*.g .*.g....g ...*....*"
            }
            Live(Pattern::Fireworks) => {
                "....r.... .y..r..b. ..y...b.. ....*.... rr.***.vv ....*.... ..g...p.. .g..o..p. ....o...."
            }
            Live(Pattern::Heartbeat) => {
                ".rr...rr. rrrr.rrrr r*rrrrrrr rrrrrrrrr .rrrrrrr. ..rrrrr.. ...rrr... ....r...."
            }
            Live(Pattern::Beacon) => {
                "r.......b .r.....b. ...r.b... rr.rrb.bb ...rrb... ..xxxxx.. ..xxxxx.."
            }
            Live(Pattern::Bounce) => {
                ".pp...... .pp...... ......... ....vv... ....vv... ......... .......bb .......bb xxxxxxxxx"
            }
            Live(Pattern::Stacker) => {
                "....yyy.. ....y.... ......... ......... .rr...... .rr.gg.bb rrrggbbbb rrrggbbvv"
            }
            Live(Pattern::Chomper) => {
                "..yyyy... .yyyyyy.. yyyyyy... yyyy...*. yyy...*.. yyyy...*. yyyyyy... .yyyyyy.. ..yyyy..."
            }
            Live(Pattern::PingPong) => {
                "#........ #.......# #...*...# #..***..# #...*...# #.......# ........#"
            }
            Live(Pattern::BeatPulse) => {
                "..ppppp.. .p.....p. p..vvv..p p..v*v..p p..vvv..p .p.....p. ..ppppp.."
            }
            Live(Pattern::Equalizer) => {
                ".....y... .....y... .g...y... .g.y.y.r. .g.y.y.r. bg.y.o.r. bg.y.o.rv"
            }
            Live(Pattern::SoundMeter) => {
                "........r ......o.r ....y.o.r ..g.y.o.r g.g.y.o.r g.g.y.o.r"
            }
            Live(Pattern::SoundWaves) => {
                "...#..... .#.#...#. .#.#.#.#. ##.#.#.## .#.#.#.#. .#.#...#. ...#....."
            }
            Live(Pattern::BassBloom) => {
                "....y.... .p..y..p. ..royor.. ..oy*yo.. pro***orp ..oy*yo.. ..royor.. .p..y..p. ....y...."
            }
            Live(Pattern::Stardust) => {
                "..b...... .b*b...v. ..b...... .....*... ....***.. .v...*..b ......... ..b..vv.. vvvbbvvbb"
            }
            Live(Pattern::Duet) => {
                "gg.....vv ggg...vvv .ggg.vvv. ..gg*vv.. ...***... ..vv*gg.. .vvv.ggg. vvv...ggg vv.....gg"
            }
            Live(Pattern::ScreenColors) => {
                "######### #rroyggb# #rroyggb# #rroyggb# ######### ...###... ..#####.."
            }
            BuiltIn(Some(Static)) => {
                "...xxx... ..x###x.. .x#####x. .x#####x. .x#####x. ..x###x.. ...xxx..."
            }
            BuiltIn(Some(Breathing)) => {
                "....x.... ..x...x.. .x..#..x. .x.###.x. .x..#..x. ..x...x.. ....x...."
            }
            BuiltIn(Some(Flashing)) => {
                ".....##.. ....##... ...##.... ..######. ....##... ...##.... ..##..... ..#......"
            }
            BuiltIn(Some(Cycle)) => {
                "..rrroo.. .r....oo. r....ooo. r........ v.......y ........y .bbb....g .bb....g. ..bbbgg.."
            }
            BuiltIn(Some(Rainbow)) => "r.oy.g.bv r.oy.g.bv r.oy.g.bv r.oy.g.bv r.oy.g.bv",
            BuiltIn(Some(CycleBreathing)) => {
                "....y.... ..o...g.. .r..*..b. .r.***.b. .r..*..b. ..p...v.. ....v...."
            }
            BuiltIn(Some(ChaseFade)) => ".....#... ..x..##.. xx..x###. ..x..##.. .....#...",
            BuiltIn(Some(CycleChaseFade)) => ".....r... ..v..or.. bb..gyor. ..v..or.. .....r...",
            BuiltIn(Some(Chase)) => ".#..#.... ..#..#... ...#..#.. ..#..#... .#..#....",
            BuiltIn(Some(CycleChase)) => "r..g..v.. .r..g..v. ..r..g..v .r..g..v. r..g..v..",
            BuiltIn(Some(CycleWave)) => "..oy..... .o..y...v r....gbv. ......... ..yy..b..",
            BuiltIn(Some(RainbowPulse)) => {
                "....g.... ...ygg... ...ygg... ..oyggb.. rroyggbvv ..oyggb.. ...ygg... ....g...."
            }
            BuiltIn(Some(Flicker)) => {
                "....y.... .b.....r. ....v.... ..g.....g o....b... ..r....v. ....y...."
            }
            BuiltIn(Some(GentleTransition)) => {
                "..rrr.... .rrooyy.. .rroygbv. .rroygbv. ..oygbvv. ....bvv.."
            }
            BuiltIn(Some(WavePropagation)) => "..b...b.. .v.....v. .v..*..v. .v.....v. ..b...b..",
            BuiltIn(Some(WavePropagationPause)) => {
                ".b.....b. v..*.*..v v..*.*..v v..*.*..v .b.....b."
            }
            BuiltIn(Some(RedPulse)) => {
                "....r.... ...rr.... ...rr.r.. rrr..r.rr .....r... .....r..."
            }
            BuiltIn(None) | Live(Pattern::CountLeds | Pattern::Solid) => {
                "...xxx... ..x...x.. .x...x.x. .x..x..x. .x.x...x. ..x...x.. ...xxx..."
            }
        }
    }

    pub fn paint(self, painter: &Painter, center: Pos2, tint: Color32, strength: f32) {
        let grid = self.pixels();
        let top_left = center - vec2(9., grid.split(' ').count() as f32);
        let mut mesh = Mesh::default();
        for (row, line) in grid.split(' ').enumerate() {
            debug_assert_eq!(line.len(), 9);
            for (col, pixel) in line.bytes().enumerate() {
                let color = match pixel {
                    b'.' => continue,
                    b'r' => Color32::from_rgb(255, 103, 103),
                    b'o' => Color32::from_rgb(255, 155, 80),
                    b'y' => Color32::from_rgb(255, 218, 101),
                    b'g' => Color32::from_rgb(78, 225, 171),
                    b'b' => Color32::from_rgb(98, 189, 255),
                    b'v' => Color32::from_rgb(174, 142, 255),
                    b'p' => Color32::from_rgb(255, 143, 199),
                    b'#' => tint,
                    b'x' => blend(theme::BACKGROUND, tint, 0.54),
                    b'*' => theme::INK,
                    _ => unreachable!(),
                };
                let corner = top_left + vec2(col as f32, row as f32) * 2.;
                mesh.add_colored_rect(
                    Rect::from_min_size(corner.round(), vec2(2., 2.)),
                    theme::fade(color, strength),
                );
            }
        }
        painter.add(mesh);
    }
}

#[test]
fn gallery_icons_are_distinct_and_fit_their_grid() {
    use clap::ValueEnum;
    let live = Pattern::value_variants()
        .iter()
        .copied()
        .filter(|p| !p.is_tool())
        .map(LookIcon::Live);
    let built_in = Effect::value_variants()
        .iter()
        .copied()
        .map(Some)
        .chain([None])
        .map(LookIcon::BuiltIn);
    let mut designs = std::collections::HashSet::new();
    for icon in live.chain(built_in) {
        assert!(!icon.detail().is_empty(), "{}", icon.label());
        let grid = icon.pixels();
        assert!(designs.insert(grid), "Duplicate icon for {}", icon.label());
        assert!(
            grid.contains(|c: char| c != '.' && c != ' '),
            "Empty icon for {}",
            icon.label()
        );
        assert!(grid.split(' ').count() <= 9);
        for row in grid.split(' ') {
            assert_eq!(row.len(), 9, "{}", icon.label());
            assert!(row.bytes().all(|b| b".roygbvp#x*".contains(&b)));
        }
    }
}
