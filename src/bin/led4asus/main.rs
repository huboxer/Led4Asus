//! The window. Run with `--demo` to try it without the LED controller.
// The name people see.
#![allow(non_snake_case)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod check;
mod guide;
mod marks;
mod scene;
mod theme;
mod view;
mod widgets;

use std::time::{Duration, Instant};

use aura::automation::{Automation, Mix, Mode, Plan, Show, until_next_minute};
use aura::autosave::AutoSave;
use aura::background::{self, NAME};
use aura::device::{self, Simulated, Transport};
use aura::display::Displays;
use aura::effects::{Palette, Style};
use aura::fullscreen::Games;
use aura::lighting::{BOARD_LEDS, Look, Settings, Smoothness};
use aura::pattern::{Live, Pattern, built_in_frame};
use aura::protocol::{Effect, Rgb};
use aura::senses::{self, Input};
use aura::usage::Reading;
use aura::worker::{Info, Status, Worker};
use eframe::egui::{self, Color32, TextureHandle, TextureOptions, Ui};
use serde::{Deserialize, Serialize};

use check::{Checked, Checking};
use guide::Guide;
use scene::Scene;
use theme::INK;
use widgets::color32;

fn main() -> eframe::Result {
    let demo = std::env::args().any(|a| a == "--demo");
    let name = if demo { "Led4Asus demo" } else { NAME };
    let _open = if demo {
        None
    } else {
        let Some(open) = background::claim_window(name) else {
            return Ok(());
        };
        background::adopt_old_settings();
        Some(open)
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/led4asus.png"))
                    .expect("bundled window icon"),
            )
            .with_inner_size([480.0, 780.0])
            .with_min_inner_size([440.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        name,
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, demo)))),
    )
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Zone {
    #[default]
    Board,
    Components,
}

/// What the window remembers between runs. The controller can't report its lighting.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Remembered {
    settings: Settings,
    /// The motherboard and the components look the same
    linked: bool,
    #[serde(default)]
    zone: Zone,
    /// Live patterns keep running after the window closes, and start with Windows
    #[serde(default = "yes")]
    background: bool,
    #[serde(default = "Checked::before")]
    checked: Checked,
    /// Shared across zones and effects. Only the window saves this palette.
    #[serde(default)]
    palette: [Option<Rgb>; 8],
}

fn yes() -> bool {
    true
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            settings: Settings::new(Look {
                effect: Some(Effect::Static),
                color: Rgb(255, 255, 255),
            }),
            linked: true,
            zone: Zone::default(),
            background: true,
            checked: Checked::New,
            palette: [None; 8],
        }
    }
}

impl Remembered {
    /// The zone being edited. Linked lights are edited as the components, which have
    /// more settings.
    fn editing(&self) -> Zone {
        if self.linked {
            Zone::Components
        } else {
            self.zone
        }
    }

    fn parts(&self, zone: Zone) -> (Look, Live) {
        match zone {
            Zone::Board => (self.settings.board, self.settings.board_live),
            Zone::Components => (self.settings.components, self.settings.live),
        }
    }

    fn parts_mut(&mut self) -> (&mut Look, &mut Live) {
        match self.editing() {
            Zone::Board => (&mut self.settings.board, &mut self.settings.board_live),
            Zone::Components => (&mut self.settings.components, &mut self.settings.live),
        }
    }

    fn copy_if_linked(&mut self) {
        if self.linked {
            // Everything off is what the power button is for.
            if self.name(Zone::Components) == "Off" {
                self.settings.power = false;
                self.settings.components.effect = Some(Effect::Static);
            }
            let s = &mut self.settings;
            s.board = s.components;
            s.split.on = false;
            s.board_live = Live {
                leds: BOARD_LEDS,
                ..s.live
            };
        }
    }

    fn moves(&self, zone: Zone) -> bool {
        if !self.settings.power {
            return false;
        }
        let (look, live) = self.parts(zone);
        match live.pattern {
            Some(pattern) => pattern.moves(),
            None => look.effect.is_some_and(Effect::moves),
        }
    }

    /// Whether the user, not the controller, decides the zone's colours.
    fn can_dim(&self, zone: Zone) -> bool {
        let (look, live) = self.parts(zone);
        live.pattern.is_some() || look.effect.is_some_and(Effect::takes_color)
    }

    /// The zone's own colour, or gold when it has none in particular.
    fn tint(&self, zone: Zone) -> Color32 {
        let (look, live) = self.parts(zone);
        let own = match live.palette() {
            _ if live.pattern == Some(Pattern::ScreenColors) => return theme::GOLD,
            Some(Palette::Mine) => look.color,
            Some(Palette::Rainbow) => return theme::GOLD,
            Some(_) => live.colors(look.color).at(0.25),
            None if look.effect.is_some_and(Effect::takes_color) => look.color,
            None => return theme::GOLD,
        };
        // Lightened, so that text stays readable in dark blues and reds.
        theme::blend(color32(own), INK, 0.38)
    }

    fn name(&self, zone: Zone) -> &'static str {
        let (look, live) = self.parts(zone);
        match live.pattern {
            Some(pattern) => pattern.label(),
            None => look.effect.map_or("Off", Effect::label),
        }
    }
}

/// How the user has adjusted each live effect, so that every one keeps its own settings.
#[derive(Default, Serialize, Deserialize)]
struct Tuning(Vec<(Pattern, u16, Style)>);

impl Tuning {
    const KEY: &str = "tuning";

    /// `live` showing `pattern` the way it was last adjusted.
    fn apply(&self, live: &Live, pattern: Pattern) -> Live {
        let own = self.0.iter().find(|(p, ..)| *p == pattern);
        let (speed, style) = own.map_or((100, Style::default()), |(_, speed, style)| {
            (*speed, *style)
        });
        Live {
            pattern: Some(pattern),
            speed,
            style,
            ..*live
        }
    }

    fn remember(&mut self, live: &Live) {
        let Some(pattern) = live.pattern else {
            return;
        };
        if self.apply(live, pattern) != *live {
            self.0.retain(|(p, ..)| *p != pattern);
            self.0.push((pattern, live.speed, live.style));
        }
    }
}

/// What each smoothness costs, measured while the settings page is open.
#[derive(Default)]
struct Costs {
    /// The lights these were measured with
    lights: Option<Settings>,
    percent: [Option<f32>; 3],
    last: Option<(Smoothness, Instant, Reading)>,
}

impl Costs {
    fn measure(&mut self, shown: &Settings, reading: Option<Reading>) {
        let smoothness = shown.setup.smoothness;
        let mut lights = *shown;
        lights.setup.smoothness = Smoothness::default();
        if self.lights != Some(lights) {
            *self = Self {
                lights: Some(lights),
                ..Self::default()
            };
        }
        let Some(reading) = reading else {
            return;
        };
        match &self.last {
            Some((same, start, first)) if *same == smoothness => {
                if start.elapsed() < Duration::from_secs(1) {
                    return;
                }
                let now = reading.percent_since(first);
                let percent = &mut self.percent[smoothness as usize];
                // Smoothed, so that the number is steady enough to read.
                *percent = Some(percent.map_or(now, |p| p + (now - p) * 0.3));
            }
            _ => {}
        }
        self.last = Some((smoothness, Instant::now(), reading));
    }
}

const MIXES: &str = "mixes";
const AUTOMATION: &str = "automation";

struct App {
    state: Remembered,
    tuning: Tuning,
    /// Effects saved with their colours and adjustments
    mixes: Vec<Mix>,
    automation: Automation,
    /// The last automatic change. What the user picks afterwards stays until the next one.
    followed: Option<Show>,
    demo: bool,
    /// What the background program was last set up for
    synced: Option<(Plan, bool)>,
    status: Option<Status>,
    /// The controller, once it has answered
    info: Option<Info>,
    /// The introduction for new users, while it is open
    guide: Option<Guide>,
    /// The settings page is open
    setting_up: bool,
    /// The components show where each strip ends, instead of their effect
    counting: bool,
    /// The light check, while it is open
    checking: Option<Checking>,
    copied_at: Option<Instant>,
    costs: Costs,
    games: Games,
    displays: Displays,
    autosave: AutoSave,
    saved_at: Option<Instant>,
    worker: Worker,
    scene: Scene,
    texture: TextureHandle,
    bloom: TextureHandle,
    /// What the window shows of each zone's LEDs. It trails the real colours slightly, like
    /// a film exposure, which takes the hard edges off movement.
    seen: [Vec<[f32; 3]>; 2],
    /// Positions in the running patterns, for the board and the components
    phases: [f64; 2],
    tint: [f32; 3],
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, demo: bool) -> Self {
        theme::apply(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let open = move || -> anyhow::Result<Box<dyn Transport>> {
            Ok(if demo {
                Box::new(Simulated::default().with_second_header())
            } else {
                let device = device::open()?;
                // The window draws the patterns itself from here on.
                background::stop();
                Box::new(device)
            })
        };
        let mut state: Remembered = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        // Counting used to be an effect.
        if state.settings.live.pattern == Some(Pattern::CountLeds) {
            state.settings.live.pattern = None;
        }
        let mixes: Vec<Mix> = cc
            .storage
            .and_then(|s| eframe::get_value(s, MIXES))
            .unwrap_or_default();
        let (automation, followed): (Automation, _) = cc
            .storage
            .and_then(|s| eframe::get_value(s, AUTOMATION))
            .unwrap_or_default();
        let mut plan = Plan {
            settings: state.settings,
            automation,
            mixes,
            followed,
        };
        let changed = plan.follow();
        state.settings = plan.settings;
        // Now, so that it doesn't look like a change to save later.
        state.copy_if_linked();
        let mut tuning: Tuning = cc
            .storage
            .and_then(|s| eframe::get_value(s, Tuning::KEY))
            .unwrap_or_default();
        for zone in [Zone::Board, Zone::Components] {
            tuning.remember(&state.parts(zone).1);
        }
        let worker = Worker::start(open, move || ctx.request_repaint());
        // Live patterns stop with the window, so pick up where the last one left off.
        // Built-in effects keep running by themselves and are left alone.
        if changed || state.settings.applied().is_live() {
            worker.show(state.settings.applied());
        }
        let blank = egui::ColorImage::filled([scene::WIDTH, scene::HEIGHT], theme::BACKGROUND);
        let tint = state.tint(state.editing());
        Self {
            state,
            tuning,
            mixes: plan.mixes,
            automation: plan.automation,
            followed: plan.followed,
            demo,
            synced: None,
            status: None,
            info: None,
            guide: (state.checked == Checked::New).then(Guide::new),
            setting_up: false,
            counting: false,
            checking: None,
            copied_at: None,
            costs: Costs::default(),
            games: Games::new(),
            displays: Displays::default(),
            autosave: AutoSave::new(&state.settings.applied()),
            saved_at: None,
            worker,
            scene: Scene::new(),
            texture: cc
                .egui_ctx
                .load_texture("scene", blank, TextureOptions::NEAREST),
            bloom: cc.egui_ctx.load_texture(
                "bloom",
                egui::ColorImage::filled([1, 1], Color32::TRANSPARENT),
                TextureOptions::LINEAR,
            ),
            seen: [Vec::new(), Vec::new()],
            phases: [0.0; 2],
            tint: [tint.r(), tint.g(), tint.b()].map(f32::from),
        }
    }

    /// What the real lights should show now.
    fn shown(&self) -> Settings {
        if let Some(settings) = self.checking.as_ref().and_then(Checking::settings) {
            return settings;
        }
        let mut s = self.state.settings.applied();
        if self.counting {
            s.live.pattern = Some(Pattern::CountLeds);
            s.brightness = 100;
        }
        if !s.is_live() {
            // Only live patterns depend on the setup, so changing it must not touch others.
            s.setup = s.setup.wiring_only();
        }
        s
    }

    /// The lights and everything that changes them by itself.
    fn plan(&self) -> Plan {
        Plan {
            settings: self.state.settings,
            automation: self.automation.clone(),
            mixes: self.mixes.clone(),
            followed: self.followed,
        }
    }

    /// Changes the lights if it is time to.
    fn follow(&mut self) -> bool {
        // Not in the middle of a light check or the guide.
        if self.automation.mode == Mode::Off && self.followed.is_none()
            || self.checking.is_some()
            || self.guide.is_some()
        {
            return false;
        }
        let mut plan = self.plan();
        let changed = plan.follow();
        self.followed = plan.followed;
        if changed {
            self.state.settings = plan.settings;
            self.state.copy_if_linked();
            let settings = self.state.settings.applied();
            self.autosave.follow(&settings, Instant::now());
        }
        changed
    }

    /// Prepares the background program for the current lights, or removes it.
    fn sync(&mut self) {
        let mut plan = self.plan();
        // It doesn't need the names, and this way typing one doesn't write a file.
        plan.mixes.iter_mut().for_each(|mix| mix.name.clear());
        let wanted = (plan, self.state.background);
        if self.demo || self.synced.as_ref() == Some(&wanted) {
            return;
        }
        if let Err(error) = background::sync(&wanted.0, wanted.1) {
            self.status = Some(Status::Failed(format!("{error:#}")));
        }
        self.synced = Some(wanted);
    }

    fn connected(&self) -> bool {
        matches!(self.status, Some(Status::Ready(_) | Status::Saved(..)))
    }

    /// Stores built-in lighting in the controller once it has settled.
    fn autosave(&mut self, ui: &Ui, picked: bool) {
        let settings = self.state.settings.applied();
        let now = Instant::now();
        self.autosave
            .update(&settings, picked && !settings.is_live(), now);
        // Saving would interrupt a live pattern, so that waits until the window closes.
        let live = self.shown().is_live() && !self.autosave.is_urgent();
        let busy = live || self.checking.is_some() || ui.input(|i| i.pointer.any_down());
        if busy || !self.connected() {
            return;
        }
        match self.autosave.wait(now) {
            Some(Duration::ZERO) => {
                self.worker.save(settings);
                self.autosave.sent();
            }
            Some(wait) => ui.ctx().request_repaint_after(wait),
            None => {}
        }
    }

    fn measure(&mut self) {
        let shown = self.shown();
        if self.setting_up && !self.counting && self.connected() && shown.is_live() {
            self.costs.measure(&shown, self.worker.usage());
        } else {
            self.costs.last = None;
        }
    }

    /// How many LEDs a zone has. Several headers are shown as the first one.
    fn count(&self, zone: Zone) -> usize {
        match zone {
            Zone::Board => scene::BOARD_LEDS,
            Zone::Components => self.state.settings.header_leds(0).into(),
        }
    }

    /// What the guide plays in the window, instead of the user's own lights.
    fn picture(&self) -> Option<Live> {
        let hidden = self.setting_up || self.checking.is_some();
        self.guide.as_ref().filter(|_| !hidden)?.picture()
    }

    /// The colours of a zone's LEDs right now.
    fn leds(&self, zone: Zone) -> Vec<Rgb> {
        let count = self.count(zone);
        if let Some(color) = self.checking.as_ref().and_then(|c| c.color(zone)) {
            return vec![color; count];
        }
        let settings = &self.state.settings;
        let (look, mut live) = self.state.parts(zone);
        let phase = self.phases[zone as usize];
        if let Some(picture) = self.picture() {
            live = Live {
                leds: count as u8,
                ..picture
            };
            return live.frame(phase, look.color);
        }
        live.leds = count as u8;
        if self.counting && zone == Zone::Components {
            live.pattern = Some(Pattern::CountLeds);
            return live.frame(phase, look.color);
        }
        if !settings.power {
            return vec![Rgb(0, 0, 0); count];
        }
        let split = settings.split;
        let mut leds = if let Some(pattern) = live.pattern {
            // What the real lights react to, if they are being drawn.
            let input = senses::latest().unwrap_or_else(|| Input::pretend(pattern, phase));
            live.frame_with(phase, look.color, &input)
        } else if zone == Zone::Board && split.on && look.effect.is_some_and(Effect::takes_color) {
            let own = [look.color, split.others[0], split.others[1]];
            (0..count)
                .map(|i| built_in_frame(look.effect, phase, count, own[i % 3])[i])
                .collect()
        } else {
            built_in_frame(look.effect, phase, count, look.color)
        };
        if self.state.can_dim(zone) {
            leds.iter_mut().for_each(|led| *led = settings.dim(*led));
        }
        leds
    }

    /// Moves what the window shows towards the real colours. Returns whether it got there.
    fn expose(&mut self, step: f64) -> bool {
        let blend = 1.0 - (-step as f32 / 0.055).exp();
        let mut settled = true;
        for zone in [Zone::Board, Zone::Components] {
            let leds = self.leds(zone);
            let seen = &mut self.seen[zone as usize];
            seen.resize(leds.len(), [0.0; 3]);
            for (seen, Rgb(r, g, b)) in seen.iter_mut().zip(leds) {
                for (now, goal) in seen.iter_mut().zip([r, g, b]) {
                    let gap = f32::from(goal) - *now;
                    if gap.abs() < 1.0 {
                        *now = goal.into();
                    } else {
                        *now += gap * blend;
                        settled = false;
                    }
                }
            }
        }
        settled
    }

    fn seen(&self, zone: Zone) -> Vec<Rgb> {
        let rgb = |c: &[f32; 3]| Rgb(c[0] as u8, c[1] as u8, c[2] as u8);
        self.seen[zone as usize].iter().map(rgb).collect()
    }

    fn advance(&mut self, ctx: &egui::Context) {
        let step = f64::from(ctx.input(|i| i.stable_dt).min(0.1));
        for (i, zone) in [Zone::Board, Zone::Components].into_iter().enumerate() {
            let (_, live) = self.state.parts(zone);
            let speed = live.pattern.map_or(100, |_| live.speed);
            self.phases[i] += step * f64::from(speed) / 100.0;
        }
        if self.state.linked {
            self.phases[0] = self.phases[1];
        }

        let picture = self.picture();
        let target = match &picture {
            Some(live) => theme::blend(color32(guide::tint(live)), INK, 0.38),
            None => self.state.tint(self.state.editing()),
        };
        let blend = 1.0 - (-step as f32 * 9.0).exp();
        let mut settled = self.expose(step);
        for (now, goal) in self
            .tint
            .iter_mut()
            .zip([target.r(), target.g(), target.b()])
        {
            *now += (f32::from(goal) - *now) * blend;
            settled &= (f32::from(goal) - *now).abs() < 1.0;
        }

        // Still lights in a window you aren't using cost nothing.
        let focused = ctx.input(|i| i.focused);
        let moving = picture.is_some()
            || self.state.moves(Zone::Board)
            || self.state.moves(Zone::Components);
        // Drawing behind a game would only take time from it.
        if !focused && self.games.playing() {
            ctx.request_repaint_after(Duration::from_secs(2));
            return;
        }
        let wait = match (moving || !settled, focused) {
            (true, true) => 33,
            (true, false) => 100,
            (false, true) => 80,
            (false, false) => return,
        };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }

    fn tint(&self) -> Color32 {
        let [r, g, b] = self.tint.map(|v| v as u8);
        Color32::from_rgb(r, g, b)
    }
}

impl eframe::App for App {
    /// Also runs while the window is hidden, so that the lights still change on time.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.follow() {
            self.worker.show(self.shown());
            self.sync();
            ctx.request_repaint();
        }
        if self.automation.mode != Mode::Off {
            ctx.request_repaint_after(until_next_minute());
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Some(status) = self.worker.latest_status() {
            match &status {
                Status::Ready(info) => self.info = Some(info.clone()),
                Status::Saved(info, stored) => {
                    self.info = Some(info.clone());
                    self.autosave.saved(*stored, Instant::now());
                    self.saved_at = Some(Instant::now());
                }
                Status::Failed(_) => self.autosave.failed(Instant::now()),
            }
            self.status = Some(status);
        }
        if self.setting_up && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_setup();
        }
        self.advance(&ui.ctx().clone());
        let before = self.shown();
        if let Some(checking) = &mut self.checking {
            checking.tick();
        }

        let picked = self.page(ui);
        if picked {
            self.guide_picked();
        }

        self.state.copy_if_linked();
        self.tuning
            .remember(&self.state.parts(self.state.editing()).1);
        // Picking what is already selected counts too: the real lights may not match the
        // window, for example on the first run.
        let shown = self.shown();
        if picked || shown != before {
            self.worker.show(shown);
        }
        self.autosave(ui, picked);
        self.measure();
        // Not in the middle of a drag, which changes the settings many times a second.
        if !ui.input(|i| i.pointer.any_down()) {
            self.sync();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let settings = self.state.settings.applied();
        let live =
            !self.demo && background::sync(&self.plan(), self.state.background).unwrap_or(false);
        if !self.demo {
            background::hide_window(NAME);
        }
        if self.checking.is_some() {
            // Don't leave the test colours on.
            self.worker.show(settings);
        }
        if self.autosave.is_pending() {
            self.worker.save(settings);
        }
        // The worker draws until the background program does, so the lights never stop. If
        // nothing takes over, closing it gives them back to the motherboard.
        let taken = live && background::hand_over(self.worker.position());
        self.worker.close(taken);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.state);
        eframe::set_value(storage, Tuning::KEY, &self.tuning);
        eframe::set_value(storage, MIXES, &self.mixes);
        eframe::set_value(storage, AUTOMATION, &(&self.automation, self.followed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_effect_keeps_its_own_adjustments() {
        let mut tuning = Tuning::default();
        let mut comet = tuning.apply(&Live::default(), Pattern::Comet);
        assert_eq!((comet.speed, comet.style), (100, Style::default()));
        comet.speed = 250;
        comet.style.mirror = true;
        tuning.remember(&comet);
        let fire = tuning.apply(&comet, Pattern::Fire);
        assert_eq!((fire.speed, fire.style), (100, Style::default()));
        tuning.remember(&fire);
        let saved = ron::to_string(&tuning).unwrap();
        let tuning: Tuning = ron::from_str(&saved).unwrap();
        assert_eq!(tuning.apply(&fire, Pattern::Comet), comet);
    }

    #[test]
    fn saved_colours_are_optional_in_older_settings_and_keep_their_positions() {
        let old = "(settings:(board:(effect:Some(Static),color:(255,128,0)),components:(effect:Some(Static),color:(255,128,0)),asleep:Unchanged),linked:true)";
        let mut state: Remembered = ron::from_str(old).unwrap();
        assert_eq!(state.palette, [None; 8]);
        let original = state.settings.applied();
        state.palette[0] = Some(Rgb(0, 0, 0));
        state.palette[7] = Some(Rgb(52, 101, 204));
        let restored: Remembered = ron::from_str(&ron::to_string(&state).unwrap()).unwrap();
        assert_eq!(restored.palette, state.palette);
        assert!(restored.settings.applied() == original);
    }
}
