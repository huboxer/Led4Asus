//! What the window looks like: one column when it is narrow, two when it is wide.

use std::time::Duration;

use aura::automation::{Automation, Mix, Mode, Slot};
use aura::effects::{Palette, Style};
use aura::lighting::{Asleep, MAX_HEADERS, Smoothness};
use aura::pattern::{Live, Pattern, built_in_frame};
use aura::protocol::{Effect, MAX_ARGB_LEDS, Rgb, ZoneKind};
use aura::senses;
use aura::uninstall;
use aura::wiring::Reach;
use aura::worker::Status;
use clap::ValueEnum;
use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, DragValue, FontId, Layout, Pos2, Rect, RichText,
    ScrollArea, Sense, TextureOptions, Ui, UiBuilder, pos2, vec2,
};

use crate::check::Checked;
use crate::guide::Guide;
use crate::marks::LookIcon;
use crate::scene::{self, RING_LEDS, Scene};
use crate::theme::{self, INK, PAGE_MARGIN, SUBTLE};
use crate::widgets::{self, Icon, color32, pill, slider, swatch, tile};
use crate::{App, Zone};

const PRESETS: [(&str, Rgb); 8] = [
    ("White", Rgb(255, 255, 255)),
    ("Warm white", Rgb(255, 180, 107)),
    ("Red", Rgb(255, 0, 0)),
    ("Orange", Rgb(255, 128, 0)),
    ("Green", Rgb(0, 255, 0)),
    ("Cyan", Rgb(0, 255, 255)),
    ("Blue", Rgb(0, 0, 255)),
    ("Purple", Rgb(140, 0, 255)),
];

/// Pattern positions for tiles at rest, picked to show each one well.
const RESTING: f64 = 1.35;

fn resting(pattern: Pattern) -> f64 {
    match pattern {
        Pattern::Aurora => 12.2,
        Pattern::Tide => 39.2,
        Pattern::LavaLamp => 28.05,
        Pattern::Plasma => 19.3,
        Pattern::Sunrise => 8.6,
        Pattern::MeteorShower => 30.3,
        Pattern::Orbit => 26.3,
        Pattern::Radar => 21.2,
        Pattern::Fireflies => 27.35,
        Pattern::Raindrops => 14.85,
        Pattern::Storm => 13.15,
        Pattern::Fireworks => 18.6,
        Pattern::Heartbeat => 6.05,
        Pattern::Beacon => 0.5,
        Pattern::Bounce => 26.65,
        Pattern::Stacker => 21.4,
        Pattern::Chomper => 11.85,
        Pattern::PingPong => 33.25,
        Pattern::Comet => 10.0,
        Pattern::Scanner => 0.85,
        Pattern::Twinkle => 0.2,
        Pattern::Fire => 35.9,
        Pattern::DigitalRain => 31.85,
        Pattern::BassBloom => 1.24,
        Pattern::Stardust => 2.85,
        Pattern::Duet => 0.62,
        _ => RESTING,
    }
}

/// From this width on, the effects get a column of their own.
const TWO_COLUMNS: f32 = 800.0;
const BAR: f32 = 64.0;
const SHORT: f32 = 60.0;

/// Give the controls more room on shorter screens. The art is 132 pixels
/// tall and the desk scales in whole pixels, usually by two or three.
fn header_height(body: Rect) -> f32 {
    let desired = if body.width() >= 420. && body.height() >= 650. {
        body.height() * 0.39
    } else {
        body.height() * 0.36
    };
    desired.clamp(174., if body.width() > 600. { 396. } else { 264. })
}

pub fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(SUBTLE).font(theme::body(13.0)));
}

/// A label with its choices at the right. They are laid out from right to left.
fn choose(ui: &mut Ui, label: &str, choices: impl FnOnce(&mut Ui)) {
    let row = vec2(ui.available_width(), 30.0);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        ui.label(RichText::new(label).font(theme::body(13.5)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            choices(ui);
        });
    });
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Draws inside `rect` only.
fn pane<R>(ui: &mut Ui, rect: Rect, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        contents(ui)
    })
    .inner
}

/// Scrolls `contents` between the page margins and returns how far it has scrolled.
fn scroll<R>(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    top: f32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> (f32, R) {
    let output = ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.add_space(top);
            let margin = egui::Margin::symmetric(PAGE_MARGIN as i8, 0);
            let frame = egui::Frame::new().inner_margin(margin);
            let inner = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                contents(ui)
            });
            ui.add_space(10.0);
            inner.inner
        });
    (output.state.clamped_offset().y, output.inner)
}

impl App {
    /// The whole window. Returns true if a look was picked.
    pub fn page(&mut self, ui: &mut Ui) -> bool {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, theme::BACKGROUND);
        let ambient = if self.state.settings.power {
            self.tint()
        } else {
            SUBTLE
        };
        widgets::shade(ui, full, theme::fade(ambient, 0.055), Color32::TRANSPARENT);
        let wide = full.width() >= TWO_COLUMNS;
        let mut main = full;
        if wide {
            main.set_width((full.width() * 0.44).clamp(380.0, 720.0).round());
        }
        let bar = main.with_min_y(main.bottom() - BAR);
        let body = main.with_max_y(bar.top());

        let mut picked = false;
        let setting_up = self.setting_up;
        let offset = pane(ui, body, |ui| {
            let id = ("main", setting_up && !wide);
            let (offset, ()) = scroll(ui, id, header_height(body) + 2.0, |ui| {
                if setting_up && !wide {
                    self.setup(ui);
                    return;
                }
                if self.checking.is_some() {
                    let help = "The questions are at the right. The picture shows what your lights \
                                should do.";
                    note(ui, help);
                    return;
                }
                if self.guide.is_some() && !setting_up {
                    self.guide_page(ui);
                    return;
                }
                self.check_offer(ui);
                self.zones(ui);
                picked |= self.settings(ui);
                if wide {
                    if !self.counting && self.state.settings.power {
                        let available =
                            body.height() - header_height(body) - 2. - ui.min_rect().height();
                        self.zone_preview(ui, available);
                    }
                } else {
                    picked |= self.gallery(ui);
                }
            });
            offset
        });
        pane(ui, body, |ui| self.header(ui, body, offset, wide));

        if wide {
            let side = full.with_min_x(main.right());
            let line = egui::Stroke::new(1.0, theme::edge());
            ui.painter().vline(main.right(), full.y_range(), line);
            pane(ui, side, |ui| {
                scroll(ui, ("side", setting_up), 14.0, |ui| {
                    if setting_up {
                        if self.checking.is_none() {
                            ui.label(RichText::new("Settings").font(theme::title(28.0)));
                        }
                        self.setup(ui);
                    } else {
                        picked |= self.gallery(ui);
                    }
                })
            });
        }
        pane(ui, bar, |ui| self.bar(ui, bar));
        self.notice(ui, bar);
        picked
    }

    /// The desk, which gives way to a strip of light as the page scrolls.
    fn header(&mut self, ui: &mut Ui, body: Rect, offset: f32, wide: bool) {
        let tall = header_height(body);
        let shrunk = (offset / (tall - SHORT)).clamp(0.0, 1.0);
        let rect = body.with_max_y(body.top() + tall - (tall - SHORT) * shrunk);
        // Keeps clicks away from what has scrolled underneath.
        ui.interact(rect, ui.scope_id().with("header"), Sense::CLICK);
        let ambient = if self.state.settings.power {
            self.tint()
        } else {
            SUBTLE
        };
        let base = theme::blend(
            theme::BACKGROUND,
            ambient,
            0.055 * (1. - rect.height() / (body.height() + BAR)),
        );
        ui.painter().rect_filled(rect, 0.0, base);
        let below = Rect::from_min_size(rect.left_bottom(), vec2(rect.width(), 12.0));
        let clear = Color32::TRANSPARENT;
        widgets::shade(ui, below, theme::fade(base, shrunk), clear);

        let art = 1.0 - smooth(0.25, 0.9, shrunk);
        if art > 0.0 {
            pane(ui, rect, |ui| self.desk(ui, body, shrunk, art, base));
        }

        let editing = self.state.editing();
        let strip = smooth(0.6, 1.0, shrunk);
        if strip > 0.0 {
            let leds = Rect::from_min_max(
                pos2(rect.left() + PAGE_MARGIN, rect.bottom() - 17.0),
                pos2(rect.right() - 62.0, rect.bottom() - 9.0),
            );
            widgets::light(ui.painter(), leds, &self.seen(editing), strip);
        }

        let name = if self.checking.is_some() {
            "Light check"
        } else if self.setting_up && !wide {
            "Settings"
        } else if self.picture().is_some() {
            "Welcome"
        } else if !self.state.settings.power {
            "Off"
        } else {
            self.state.name(editing)
        };
        // A new name slides up into place.
        let id = ui.scope_id().with("name");
        let last: Option<&'static str> = ui.data(|d| d.get_temp(id));
        if last != Some(name) {
            ui.data_mut(|d| d.insert_temp(id, name));
            ui.ctx().animate_value_with_time(id, 0.0, 0.0);
        }
        let arrive = theme::ease_out(ui.ctx().animate_value_with_time(id, 1.0, 0.34));
        let slide = 9.0 * (1.0 - arrive);
        let ink = theme::blend(INK, self.tint(), 0.25);
        let write = |spot: Pos2, font: FontId, shown: f32| {
            let shadow = theme::fade(Color32::BLACK, 0.55 * shown);
            for (y, color) in [(2.0, shadow), (0.0, theme::fade(ink, shown))] {
                let spot = spot + vec2(0.0, y);
                ui.painter()
                    .text(spot, Align2::LEFT_BOTTOM, name, font.clone(), color);
            }
        };
        let left = rect.left() + PAGE_MARGIN;
        let large = arrive * (1.0 - smooth(0.35, 0.75, shrunk));
        if large > 0.0 {
            let spot = pos2(left, rect.bottom() - 5.0 + slide);
            write(
                spot,
                theme::title(if body.height() < 550. { 32. } else { 40. }),
                large,
            );
        }
        let small = arrive * smooth(0.7, 1.0, shrunk);
        if small > 0.0 {
            let spot = pos2(left, rect.bottom() - 23.0 + slide);
            write(spot, theme::title(21.0), small);
        }

        let gear = Rect::from_center_size(
            pos2(rect.right() - 34.0, rect.top() + 32.0 - 2.0 * shrunk),
            vec2(36.0, 36.0),
        );
        let (icon, hint) = if self.setting_up {
            (Icon::Close, "Close settings")
        } else {
            (Icon::Settings, "Settings")
        };
        let button = widgets::round(ui, gear, icon, hint, self.setting_up, self.tint());
        if button.clicked() {
            if self.setting_up {
                self.close_setup();
            } else {
                self.setting_up = true;
            }
        }
    }

    /// The pixel art, lit by the lights as they are now.
    fn desk(&mut self, ui: &mut Ui, body: Rect, shrunk: f32, visible: f32, base: Color32) {
        let mut board = [Rgb(0, 0, 0); scene::BOARD_LEDS];
        board.copy_from_slice(&self.seen(Zone::Board));
        let ring = resample::<RING_LEDS>(&self.seen(Zone::Components));
        let time = ui.input(|i| i.time);
        let image = self.scene.draw(&board, &ring, time);
        self.texture.set(image, TextureOptions::NEAREST);
        self.bloom
            .set(Scene::bloom(&board, &ring), TextureOptions::LINEAR);

        // Whole screen pixels per scene pixel keep the art crisp.
        let density = ui.ctx().pixels_per_point();
        let (width, height) = (scene::WIDTH as f32, scene::HEIGHT as f32);
        let mut zoom = (body.width() * density / scene::SAFE_WIDTH as f32)
            .floor()
            .max(1.0);
        while zoom * width < body.width() * density
            || zoom * height < header_height(body) * density - zoom
        {
            zoom += 1.0;
        }
        let scale = zoom / density;
        // Narrow windows crop the left side, because the PC is on the right.
        let visible_width = body.width() / scale;
        let left = ((width - visible_width) / 2.0)
            .max(scene::PC_RIGHT - visible_width)
            .min(width - visible_width);
        let top = ((height - header_height(body) / scale) * 0.4).max(0.0) + 26.0 * shrunk;
        let snap = |v: f32| (v * density).round() / density;
        let corner = body.min - vec2(snap(left * scale), snap(top * scale));
        let place = |x: f32, y: f32| corner + vec2(x, y) * scale;
        let picture = Rect::from_min_max(place(0.0, 0.0), place(width, height));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        for texture in [&self.texture, &self.bloom] {
            let tint = Color32::WHITE.gamma_multiply(visible);
            ui.painter().image(texture.id(), picture, uv, tint);
        }

        let mut fade = ui.clip_rect();
        fade.set_top(fade.bottom() - 92.0);
        widgets::shade(ui, fade, Color32::TRANSPARENT, base);

        // Clicking a part of the PC picks its zone.
        if self.state.linked || self.setting_up || shrunk > 0.3 {
            return;
        }
        for (zone, area) in [(Zone::Components, scene::FANS), (Zone::Board, scene::BOARD)] {
            let area = Rect::from_min_max(place(area[0], area[1]), place(area[2], area[3]));
            let id = ui.scope_id().with(("scene", zone as u8));
            let response = ui
                .interact(area, id, Sense::CLICK)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                self.state.zone = zone;
            }
        }
    }

    /// Which lights are being changed: all of them, or one part.
    fn zones(&mut self, ui: &mut Ui) {
        if self.info.as_ref().is_some_and(|i| {
            let has = |kind| i.layout.zones.iter().any(|z| z.kind == kind);
            !has(ZoneKind::Board) || !has(ZoneKind::Argb)
        }) {
            // Only one part exists, so there is nothing to choose.
            self.state.linked = true;
            return;
        }
        let selected = match (self.state.linked, self.state.zone) {
            (true, _) => 0,
            (false, Zone::Board) => 1,
            (false, Zone::Components) => 2,
        };
        let labels = ["All lights", "Motherboard", "Components"];
        match widgets::tabs(ui, &labels, selected, self.tint()) {
            Some(0) if !self.state.linked => {
                if self.state.zone == Zone::Board {
                    // Spread the look that is on screen.
                    let s = &mut self.state.settings;
                    s.components = s.board;
                    s.live = Live {
                        leds: s.live.leds,
                        ..s.board_live
                    };
                }
                self.state.linked = true;
            }
            Some(tab @ 1..) => {
                // Separates the two and keeps both as they are.
                self.state.linked = false;
                self.state.zone = if tab == 1 {
                    Zone::Board
                } else {
                    Zone::Components
                };
            }
            _ => {}
        }
    }

    /// Colours and speed of the selected lights. Returns true if a colour was picked.
    fn settings(&mut self, ui: &mut Ui) -> bool {
        let tint = self.tint();
        let editing = self.state.editing();
        let mut split = self.state.settings.split;
        let mut palette = self.state.palette;
        let mut follow_games = self.state.settings.setup.follow_games;
        let mut display = self.state.settings.setup.display;
        let (look, live) = self.state.parts_mut();
        let mut picked = false;
        let own_color = match live.palette() {
            Some(palette) => {
                palette == Palette::Mine && live.pattern.is_some_and(Pattern::takes_colors)
            }
            None => look.effect.is_some_and(Effect::takes_color),
        };
        if live.pattern.is_some_and(Pattern::takes_colors) {
            picked |= widgets::palettes(ui, live, look.color, tint);
        }
        if own_color {
            picked |= colors(ui, "first", &mut look.color, &mut palette);
        }
        if let Some(pattern) = live.pattern {
            if own_color && pattern.takes_second_color() {
                picked |= colors(ui, "second", &mut live.second, &mut palette);
            }
            if pattern.sense().is_some()
                && let Some(trouble) = senses::trouble()
            {
                note(ui, &trouble);
            }
            if pattern.has_speed() {
                widgets::speed(ui, &mut live.speed, tint);
            }
            picked |= adjust(ui, pattern, live, &mut palette, tint);
            if pattern == Pattern::ScreenColors {
                let selected = match display {
                    None => "Auto  ·  Main display".to_owned(),
                    Some(_) => self
                        .displays
                        .selected(display)
                        .map_or_else(|| "Disconnected".to_owned(), |d| d.label()),
                };
                choose(ui, "Display", |ui| {
                    ComboBox::from_id_salt("screen display")
                        .width(220.)
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut display, None, "Auto  ·  Main display");
                            for d in self.displays.connected() {
                                ui.selectable_value(&mut display, Some(d.id), d.label());
                            }
                        });
                });
                choose(ui, "Full-screen games", |ui| {
                    for (follow, label) in [(true, "Follow"), (false, "Pause")] {
                        if pill(ui, label, follow_games == follow, tint).clicked() {
                            follow_games = follow;
                        }
                    }
                });
                note(
                    ui,
                    if follow_games {
                        "This may turn G-Sync or FreeSync off, or cost some frames."
                    } else {
                        "Pauses for games on the main or chosen display. Films still work."
                    },
                );
            }
        } else if !own_color {
            note(
                ui,
                if look.effect.is_none() {
                    "These lights are off. Pick an effect to turn them on."
                } else {
                    "The motherboard picks the colours and speed of this effect."
                },
            );
        } else if editing == Zone::Board {
            if split.on {
                for (i, color) in split.others.iter_mut().enumerate() {
                    picked |= colors(ui, i, color, &mut palette);
                }
            }
            if pill(ui, "A colour for each LED", split.on, tint).clicked() {
                split.on = !split.on;
            }
        }
        self.state.settings.split = split;
        self.state.settings.setup.follow_games = follow_games;
        self.state.settings.setup.display = display;
        self.state.palette = palette;
        picked
    }

    /// Sliders for the number of LEDs on each header.
    pub fn led_counts(&mut self, ui: &mut Ui, checking: bool) {
        let tint = self.tint();
        // Before the controller answers, assume one header, like most boards have.
        let headers = self.info.as_ref().map_or(1, |i| i.layout.argb_headers);
        let headers = headers.min(MAX_HEADERS);
        widgets::card(ui, |ui| {
            if headers == 0 {
                note(ui, "This motherboard has no ARGB headers.");
                return;
            }
            for header in 0..headers {
                let label = if headers == 1 {
                    "ARGB header".to_owned()
                } else {
                    format!("ARGB header {}", header + 1)
                };
                let before = u16::from(self.state.settings.header_leds(header));
                let mut leds = before;
                slider(
                    ui,
                    &label,
                    &mut leds,
                    1..=MAX_ARGB_LEDS as u16,
                    " LEDs",
                    tint,
                );
                if leds != before {
                    self.state.settings.setup.header_leds[header] = leds as u8;
                }
            }
            if !checking && pill(ui, "Find the last LED", self.counting, tint).clicked() {
                self.counting = !self.counting;
            }
            note(
                ui,
                if self.counting {
                    "Move the slider until the red light is on the very last LED. Every \
                     tenth one is blue. The arrow keys move one at a time."
                } else {
                    "Light up the strip to check where it ends."
                },
            );
        });
    }

    /// What depends on the PC rather than on taste.
    fn setup(&mut self, ui: &mut Ui) {
        if self.checking.is_some() {
            self.check_page(ui);
            return;
        }
        let tint = self.tint();
        widgets::heading(ui, "LED counts", "One setting per ARGB header");
        self.led_counts(ui, false);

        ui.add_space(6.0);
        widgets::heading(ui, "Smoothness", "Live effects only");
        let live = self.state.settings.applied().is_live();
        let measuring = live && !self.counting && self.connected();
        widgets::card(ui, |ui| {
            let chosen = &mut self.state.settings.setup.smoothness;
            ui.columns(3, |columns| {
                let choices = [
                    (Smoothness::Light, "Light"),
                    (Smoothness::Balanced, "Balanced"),
                    (Smoothness::Smooth, "Smooth"),
                ];
                for (ui, (value, label)) in columns.iter_mut().zip(choices) {
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        if pill(ui, label, *chosen == value, tint).clicked() {
                            *chosen = value;
                        }
                        note(ui, &format!("{} fps", value.frames_per_second()));
                        let current = *chosen == value;
                        let cost = self.costs.percent[value as usize].filter(|_| live);
                        let text = match cost {
                            Some(percent) => format!("{percent:.2}% CPU"),
                            None if current && measuring => "measuring...".to_owned(),
                            None => "-".to_owned(),
                        };
                        let color = if current && measuring { tint } else { SUBTLE };
                        ui.label(RichText::new(text).color(color).font(theme::body(13.5)));
                    });
                }
            });
            note(
                ui,
                if live {
                    "CPU use per core, excluding this window. Select another setting \
                     to compare."
                } else {
                    "Choose a live effect to measure CPU use and \
                     compare settings."
                },
            );
        });

        ui.add_space(6.0);
        widgets::heading(ui, "Power & startup", "");
        widgets::card(ui, |ui| {
            choose(ui, "Keep live effects on close", |ui| {
                for (value, label) in [(false, "Off"), (true, "On")] {
                    if pill(ui, label, self.state.background == value, tint).clicked() {
                        self.state.background = value;
                    }
                }
            });
            note(
                ui,
                "This also starts them with Windows, and lets mixes change by themselves. Built-in effects run on the motherboard.",
            );
            ui.separator();
            let asleep = &mut self.state.settings.asleep;
            choose(ui, "Sleep or off", |ui| {
                for (value, label) in [
                    (Asleep::Off, "Off"),
                    (Asleep::SameAsOn, "Stay on"),
                    (Asleep::Unchanged, "Don't change"),
                ] {
                    if pill(ui, label, *asleep == value, tint).clicked() {
                        *asleep = value;
                    }
                }
            });
            note(
                ui,
                "Controls the motherboard lights while the PC is asleep or off.",
            );
        });

        ui.add_space(6.0);
        widgets::heading(ui, "Diagnostics", "Motherboard");
        widgets::card(ui, |ui| {
            if let Some(info) = &self.info {
                let (support, color) = match self.state.checked {
                    _ if info.is_tested() => ("Tested", theme::GOOD),
                    Checked::Fully => ("Experimental, but your check passed", theme::GOOD),
                    Checked::Partly => ("Experimental, partly works", theme::GOLD),
                    _ => ("Experimental, not checked yet", theme::GOLD),
                };
                widgets::row(ui, "Support", support, color);
                ui.collapsing("Controller details", |ui| {
                    let layout = &info.layout;
                    for (label, value) in [
                        ("Firmware", info.firmware.clone()),
                        ("Onboard LEDs", layout.onboard_leds.to_string()),
                        ("RGB headers (4-pin)", layout.rgb_headers.to_string()),
                        ("ARGB headers (3-pin)", layout.argb_headers.to_string()),
                    ] {
                        widgets::row(ui, label, &value, SUBTLE);
                    }
                });
            } else {
                note(ui, "No LED controller has answered yet.");
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if self.info.is_some() && pill(ui, "Check my lights", false, tint).clicked() {
                    self.start_check();
                }
                self.copy_details(ui);
                if pill(ui, "Show the guide", false, tint).clicked() {
                    self.close_setup();
                    self.guide = Some(Guide::new());
                }
            });
            note(
                ui,
                "The details only describe the hardware, so they are safe to share.",
            );
        });

        if let Some(program) = uninstall::program() {
            ui.add_space(6.0);
            widgets::heading(ui, "Remove Led4Asus", "");
            widgets::card(ui, |ui| {
                note(
                    ui,
                    "Deletes the programs, your settings and the startup entry. Your lights go \
                     back to the last built-in effect. It asks first.",
                );
                // It closes this window itself once the user has said yes.
                if pill(ui, "Remove...", false, tint).clicked()
                    && let Err(error) = std::process::Command::new(program).spawn()
                {
                    let text = format!("could not start the uninstaller: {error}");
                    self.status = Some(Status::Failed(text));
                }
            });
        }

        ui.add_space(2.0);
        note(
            ui,
            concat!(
                "Led4Asus ",
                env!("CARGO_PKG_VERSION"),
                ". Unofficial: not made or supported by ASUS."
            ),
        );
        ui.add_space(8.0);
    }

    /// A larger view of the same simulated LEDs as the computer, for the empty
    /// part of the controls column. Never start a separate animation timer.
    fn zone_preview(&self, ui: &mut Ui, available: f32) {
        let zones = [
            (Zone::Board, ZoneKind::Board, "Motherboard"),
            (Zone::Components, ZoneKind::Argb, "Components"),
        ]
        .into_iter()
        .filter(|&(_, kind, _)| {
            self.info
                .as_ref()
                .is_none_or(|i| i.layout.zones.iter().any(|z| z.kind == kind))
        });
        // Reserve room for the heading, card margins and each complete strip.
        let count = zones.clone().count();
        if count == 0 || available < 90. + 64. * count as f32 {
            return;
        }
        let status = if count == 1 {
            ""
        } else if self.state.linked {
            "Linked"
        } else {
            "Independent"
        };
        ui.add_space(10.);
        widgets::heading(ui, "Zone preview", status);
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 7.;
            for (zone, _, name) in zones {
                widgets::row(ui, name, self.state.name(zone), self.state.tint(zone));
                let (area, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
                let strip = Rect::from_center_size(area.center(), vec2(area.width() - 14., 8.));
                widgets::light(ui.painter(), strip, &self.seen(zone), 1.);
            }
        });
    }

    /// Every effect as a tile. Returns true if one was picked.
    fn gallery(&mut self, ui: &mut Ui) -> bool {
        let tint = self.tint();
        let editing = self.state.editing();
        let (linked, power) = (self.state.linked, self.state.settings.power);
        let phase = self.phases[editing as usize];
        let wiring = self.state.settings.setup.wiring;
        let limits = match editing {
            _ if linked => vec![wiring.board_reach, wiring.headers_reach],
            Zone::Board => vec![wiring.board_reach],
            Zone::Components => vec![wiring.headers_reach],
        };
        let background = self.state.background;
        let (look, live) = self.state.parts_mut();
        let size = ui.ctx().content_rect().size();
        let gap = if size.y < 600. { 5. } else { 8. };
        let columns = if ui.available_width() > 730. { 3 } else { 2 };
        let tile_height = if size.x >= TWO_COLUMNS {
            let rows = if columns == 3 { 8. } else { 12. };
            ((size.y - 110.) / rows - gap).clamp(41., 95.)
        } else if size.y < 600. {
            33.
        } else if size.y < 650. {
            38.
        } else {
            45.
        };
        let width = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let mut picked = false;

        // LED counts belong to the PC, not to a mix.
        let current = (*look, Live { leds: 0, ..*live });
        let saved = self.mixes.iter().position(|m| (m.look, m.live) == current);
        widgets::heading(ui, "Your mixes", "Effect, colours and speed");
        for row in self.mixes.chunks(columns) {
            ui.horizontal(|ui| {
                for Mix {
                    name,
                    look: mix_look,
                    live: mix,
                    ..
                } in row
                {
                    let icon = mix
                        .pattern
                        .map_or(LookIcon::BuiltIn(mix_look.effect), LookIcon::Live);
                    let leds = |awake| match mix.pattern {
                        Some(p) => Live { leds: 12, ..*mix }
                            .frame(if awake { phase } else { resting(p) }, mix_look.color),
                        None if awake => built_in_frame(mix_look.effect, phase, 12, mix_look.color),
                        None => resting_preview(mix_look.effect, mix_look.color),
                    };
                    let selected = power && (*mix_look, *mix) == current;
                    let size = vec2(width, tile_height);
                    if tile(ui, name, size, power, icon, selected, tint, leds).clicked() {
                        *look = *mix_look;
                        *live = Live {
                            leds: live.leds,
                            ..*mix
                        };
                        picked = true;
                    }
                }
            });
        }
        ui.horizontal(|ui| match saved {
            Some(i) => {
                let field = egui::TextEdit::singleline(&mut self.mixes[i].name)
                    .hint_text("Name this mix")
                    .char_limit(18)
                    .font(theme::body(13.5))
                    .margin(vec2(10.0, 6.0))
                    .desired_width(150.0);
                ui.add(field);
                if pill(ui, "Remove this mix", false, tint).clicked() {
                    let gone = self.mixes.remove(i).id;
                    self.automation.slots.retain(|s| s.mix != Some(gone));
                }
            }
            None => {
                if pill(ui, "Save this mix", false, tint).clicked() {
                    let (look, live) = current;
                    self.mixes.push(Mix {
                        id: self.mixes.iter().map(|m| m.id + 1).max().unwrap_or(1),
                        name: String::new(),
                        look,
                        live,
                    });
                }
            }
        });
        if !self.mixes.is_empty() {
            automatic(ui, &mut self.automation, &self.mixes, background, tint);
        }
        ui.add_space(6.0);
        widgets::group(ui, "Music and screen", "PC  ·  Nothing is recorded");
        if limits.contains(&Reach::BuiltInOnly) {
            note(ui, "Some of these lights don't react to live effects.");
        }
        let patterns: Vec<_> = Pattern::value_variants()
            .iter()
            .copied()
            .filter(|p| !p.is_tool())
            .collect();
        let (senses, patterns): (Vec<_>, Vec<_>) =
            patterns.into_iter().partition(|p| p.sense().is_some());
        for row in senses.chunks(columns).chain(patterns.chunks(columns)) {
            if row[0] == patterns[0] {
                ui.add_space(6.0);
                widgets::group(ui, "Live", "PC  ·  Low CPU use");
            }
            ui.horizontal(|ui| {
                for &p in row {
                    let tuned = self.tuning.apply(live, p);
                    let sample = Live { leds: 12, ..tuned };
                    let leds =
                        |awake| sample.frame(if awake { phase } else { resting(p) }, look.color);
                    let selected = power && live.pattern == Some(p);
                    if tile(
                        ui,
                        "",
                        vec2(width, tile_height),
                        power,
                        LookIcon::Live(p),
                        selected,
                        tint,
                        leds,
                    )
                    .clicked()
                    {
                        *live = tuned;
                        picked = true;
                    }
                }
            });
        }

        ui.add_space(6.0);
        widgets::group(ui, "Built in", "Motherboard  ·  No CPU use");
        if limits.contains(&Reach::LiveOnly) {
            note(ui, "Some of these lights only react to Static here.");
        }
        let effects = Effect::value_variants().iter().copied().map(Some);
        // With both parts together, the power button turns them off.
        let off = (!linked).then_some(None);
        let effects: Vec<_> = off.into_iter().chain(effects).collect();
        for row in effects.chunks(columns) {
            ui.horizontal(|ui| {
                for &e in row {
                    let leds = |awake| {
                        if awake {
                            built_in_frame(e, phase, 12, look.color)
                        } else {
                            resting_preview(e, look.color)
                        }
                    };
                    let selected = power && live.pattern.is_none() && look.effect == e;
                    if tile(
                        ui,
                        "",
                        vec2(width, tile_height),
                        power,
                        LookIcon::BuiltIn(e),
                        selected,
                        tint,
                        leds,
                    )
                    .clicked()
                    {
                        look.effect = e;
                        live.pattern = None;
                        picked = true;
                    }
                }
            });
        }
        self.state.settings.power |= picked;
        picked
    }

    /// Power and brightness, or what went wrong.
    fn bar(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_rgb(18, 21, 34));
        let line = egui::Stroke::new(1.0, theme::edge());
        ui.painter().hline(rect.x_range(), rect.top(), line);
        let tint = self.tint();
        let inside = rect.shrink2(vec2(PAGE_MARGIN, 0.0));
        let y = rect.center().y;
        if let Some(Status::Failed(error)) = &self.status {
            let error = error.clone();
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(inside)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    if pill(ui, "Try again", true, tint).clicked() {
                        self.status = None;
                        self.worker.connect();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let message = if error.starts_with("no ASUS Aura") {
                            "No ASUS Aura LED controller found on this PC."
                        } else if error.starts_with("found the LED controller") {
                            "The LED controller is busy. Close Armoury Crate and try again."
                        } else if error.starts_with("could not start HID") {
                            "Could not start USB access for the lights."
                        } else if error.starts_with("could not send")
                            || error.starts_with("could not read")
                        {
                            "The LED controller is not responding."
                        } else {
                            "Could not update the lights."
                        };
                        let text = RichText::new(message).color(theme::BAD);
                        ui.add(egui::Label::new(text.font(theme::body(13.0))).wrap())
                            .on_hover_text(error);
                    });
                },
            );
            return;
        }

        if let Some(check) = &self.checking {
            let layout = Layout::left_to_right(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(inside).layout(layout), |ui| {
                note(
                    ui,
                    if check.finished() {
                        "Your lighting has been restored."
                    } else {
                        "Your own effect comes back after the check."
                    },
                );
            });
            return;
        }

        let on = self.state.settings.power;
        let button = Rect::from_center_size(pos2(inside.left() + 22.0, y), vec2(44.0, 44.0));
        let hint = if on {
            "Turn the lights off"
        } else {
            "Turn the lights on"
        };
        if widgets::round(ui, button, Icon::Power, hint, on, tint).clicked() {
            self.state.settings.power = !on;
        }

        ui.painter()
            .vline(button.right() + 17., (y - 12.)..=(y + 12.), line);
        let left = button.right() + 34.0;
        let can_dim = self.state.can_dim(Zone::Board) || self.state.can_dim(Zone::Components);
        if !on || !can_dim {
            let text = if on {
                "The motherboard picks these colours, so this effect can't be dimmed."
            } else {
                "The lights are off"
            };
            let place = Rect::from_min_max(pos2(left, rect.top()), inside.right_bottom());
            let layout = Layout::left_to_right(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(place).layout(layout), |ui| {
                let text = RichText::new(text).color(SUBTLE).font(theme::body(13.0));
                ui.add(egui::Label::new(text).wrap());
            });
            return;
        }
        widgets::icon(ui.painter(), pos2(left + 8.0, y), Icon::Sun, INK);
        ui.painter().text(
            pos2(left + 25., y),
            Align2::LEFT_CENTER,
            "Brightness",
            theme::body(14.),
            INK,
        );
        let rail = Rect::from_min_max(
            pos2(left + 117.0, y - 2.0),
            pos2(inside.right() - 62.0, y + 2.0),
        );
        let id = ui.scope_id().with("brightness");
        let response = ui.interact(rail.expand2(vec2(12.0, 16.0)), id, Sense::click_and_drag());
        let mut brightness = u16::from(self.state.settings.brightness);
        widgets::slide(
            ui,
            response,
            rail,
            "Brightness",
            &mut brightness,
            5..=100,
            1.0,
            tint,
        );
        self.state.settings.brightness = brightness as u8;
        ui.painter().text(
            pos2(inside.right(), y),
            Align2::RIGHT_CENTER,
            format!("{brightness}%"),
            theme::body(13.5),
            tint,
        );
    }

    /// A short message above the bar, which leaves by itself.
    fn notice(&self, ui: &mut Ui, bar: Rect) {
        const STAY: f32 = 2.4;
        let (text, shown) = match (&self.status, self.saved_at) {
            (None, _) => ("Connecting...", 1.0),
            (Some(Status::Saved(..)), Some(at)) if at.elapsed().as_secs_f32() < STAY => {
                let age = at.elapsed().as_secs_f32();
                let wait = if age < 0.25 || age > STAY - 0.4 {
                    0.02
                } else {
                    STAY - 0.4 - age
                };
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f32(wait));
                let shown = smooth(0.0, 0.25, age) * (1.0 - smooth(STAY - 0.4, STAY, age));
                ("Saved to the motherboard", shown)
            }
            _ => return,
        };
        let ink = theme::fade(INK, shown);
        let text = ui
            .painter()
            .layout_no_wrap(text.to_owned(), theme::body(13.0), ink);
        let center = pos2(bar.center().x, bar.top() - 26.0 + 6.0 * (1.0 - shown));
        let rect = Rect::from_center_size(center, text.size() + vec2(28.0, 13.0));
        ui.painter().rect(
            rect,
            rect.height() / 2.0,
            theme::fade(Color32::from_rgb(18, 24, 36), 0.96 * shown),
            egui::Stroke::new(1.0, theme::fade(theme::GOOD, 0.45 * shown)),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .galley(rect.center() - text.size() / 2.0, text, ink);
    }
}

/// When the app changes to another mix by itself.
fn automatic(
    ui: &mut Ui,
    automation: &mut Automation,
    mixes: &[Mix],
    background: bool,
    tint: Color32,
) {
    let name = |mix: &Mix| match (mix.name.as_str(), mix.live.pattern) {
        ("", Some(pattern)) => pattern.label().to_owned(),
        ("", None) => mix.look.effect.map_or("Off", Effect::label).to_owned(),
        (name, _) => name.to_owned(),
    };
    widgets::card(ui, |ui| {
        choose(ui, "Change by itself", |ui| {
            for (mode, label) in [
                (Mode::Shuffle, "Shuffle"),
                (Mode::Schedule, "By time"),
                (Mode::Off, "Off"),
            ] {
                if pill(ui, label, automation.mode == mode, tint).clicked() {
                    automation.mode = mode;
                }
            }
        });
        match automation.mode {
            Mode::Off => return,
            Mode::Shuffle => {
                choose(ui, "Minutes between", |ui| {
                    for every in [60, 30, 10, 5, 1] {
                        let on = automation.every == every;
                        if pill(ui, &every.to_string(), on, tint).clicked() {
                            automation.every = every;
                        }
                    }
                });
                if mixes.len() < 2 {
                    note(ui, "Save another mix to have something to change to.");
                }
            }
            Mode::Schedule => {
                let mut gone = None;
                for (i, slot) in automation.slots.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        let (mut hour, mut minute) = (slot.from / 60, slot.from % 60);
                        let two = |n: f64, _| format!("{n:02}");
                        ui.add(
                            DragValue::new(&mut hour)
                                .range(0..=23)
                                .speed(0.1)
                                .custom_formatter(two),
                        );
                        ui.label(":");
                        ui.add(
                            DragValue::new(&mut minute)
                                .range(0..=59)
                                .speed(0.3)
                                .custom_formatter(two),
                        );
                        slot.from = hour * 60 + minute;
                        let chosen = slot.mix.and_then(|id| mixes.iter().find(|m| m.id == id));
                        ComboBox::from_id_salt(("mix", i))
                            .width(140.0)
                            .selected_text(chosen.map_or("Lights off".to_owned(), name))
                            .show_ui(ui, |ui| {
                                for mix in mixes {
                                    ui.selectable_value(&mut slot.mix, Some(mix.id), name(mix));
                                }
                                ui.selectable_value(&mut slot.mix, None, "Lights off");
                            });
                        if pill(ui, "Remove", false, tint).clicked() {
                            gone = Some(i);
                        }
                    });
                }
                if let Some(i) = gone {
                    automation.slots.remove(i);
                }
                if automation.slots.len() < 8 && pill(ui, "Add a time", false, tint).clicked() {
                    // Morning first, then evening, then lights off at night.
                    let (hour, mix) = match automation.slots.len() {
                        0 => (8, mixes.first()),
                        1 => (19, mixes.get(1).or(mixes.first())),
                        _ => (23, None),
                    };
                    automation.slots.push(Slot {
                        from: hour * 60,
                        mix: mix.map(|m| m.id),
                    });
                }
            }
        }
        note(
            ui,
            if background {
                "If you pick something else, it stays until the next change."
            } else {
                "Only while this window is open. To change that, turn on \"Keep live effects on \
                 close\" in Settings."
            },
        );
    });
}

/// Show the pulse across the idle thumbnail. Hovering, focusing or selecting
/// the effect always shows the actual board animation instead.
fn resting_preview(effect: Option<Effect>, color: Rgb) -> Vec<Rgb> {
    let mut sample = built_in_frame(effect, RESTING, 12, color);
    if matches!(effect, Some(Effect::Breathing | Effect::Flashing)) {
        let last = (sample.len() - 1) as f32;
        for (i, led) in sample.iter_mut().enumerate() {
            let intensity = if effect == Some(Effect::Breathing) {
                (std::f32::consts::PI * i as f32 / last).sin().powi(2)
            } else {
                f32::from(i % 4 < 2)
            };
            let dim = |value: u8| (f32::from(value) * intensity).round() as u8;
            *led = Rgb(dim(color.0), dim(color.1), dim(color.2));
        }
    }
    sample
}

/// Fits any number of LEDs onto the fan's ring, keeping bright spots where they are.
fn resample<const N: usize>(leds: &[Rgb]) -> [Rgb; N] {
    std::array::from_fn(|i| {
        let scale = leds.len() as f32 / N as f32;
        let (from, to) = (i as f32 * scale, (i + 1) as f32 * scale);
        let mut sum = [0.0; 3];
        for (k, Rgb(r, g, b)) in leds.iter().enumerate() {
            let share = (to.min(k as f32 + 1.0) - from.max(k as f32)).max(0.0) / scale;
            for (s, v) in sum.iter_mut().zip([r, g, b]) {
                *s += f32::from(*v) * share;
            }
        }
        let [r, g, b] = sum.map(|v| v.round() as u8);
        Rgb(r, g, b)
    })
}

/// What else can be changed about an effect. Folded away in narrow windows, where the
/// gallery needs the room.
fn adjust(
    ui: &mut Ui,
    pattern: Pattern,
    live: &mut Live,
    palette: &mut [Option<Rgb>; 8],
    tint: Color32,
) -> bool {
    let wide = ui.ctx().content_rect().width() >= TWO_COLUMNS;
    let key = ui.scope_id().with("customize");
    let mut open = ui.data(|d| d.get_temp(key)).unwrap_or(false);
    let mut picked = false;
    if (wide || open)
        && let Some(label) = pattern.size_label()
    {
        widgets::size(ui, label, &mut live.style.size, tint);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if !wide {
            let label = if open { "Less" } else { "Customize" };
            if pill(ui, label, open, tint).clicked() {
                open = !open;
            }
        }
        let style = &mut live.style;
        if wide || open {
            if pattern.has_direction() && pill(ui, "Reverse", style.reverse, tint).clicked() {
                style.reverse = !style.reverse;
            }
            if pattern.can_mirror() && pill(ui, "Mirror", style.mirror, tint).clicked() {
                style.mirror = !style.mirror;
            }
            if pattern.has_dark_parts() {
                let on = style.background.is_some();
                if pill(ui, "Background", on, tint).clicked() {
                    style.background = (!on).then_some(Rgb(0, 0, 255));
                }
            }
        }
        let changed = *style != Style::default() || live.speed != 100;
        if changed && pill(ui, "Reset", false, tint).clicked() {
            (live.style, live.speed) = (Style::default(), 100);
            picked = true;
        }
    });
    if (wide || open)
        && let Some(background) = &mut live.style.background
    {
        picked |= colors(ui, "background", background, palette);
    }
    ui.data_mut(|d| d.insert_temp(key, open));
    picked
}

/// Saving or clearing a spot is local to the window. Only applying a colour
/// counts as a pick, including reapplying a colour already on screen.
fn colors(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    color: &mut Rgb,
    palette: &mut [Option<Rgb>; 8],
) -> bool {
    let mut picked = false;
    ui.push_id(id, |ui| {
        let key = ui.scope_id().with("colour_editor");
        let mut open = ui.data(|d| d.get_temp(key)).unwrap_or(false);
        let width = if ui.available_width() < 350. {
            62.
        } else {
            116.
        };
        let gap = (ui.available_width() - width - 8. * 28.) / 8.;
        ui.spacing_mut().item_spacing.y = 2.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if widgets::colour_button(ui, *color, open, width).clicked() {
                open = !open;
            }
            for (name, preset) in PRESETS {
                if swatch(ui, name, color32(preset), *color == preset)
                    .on_hover_text(name)
                    .clicked()
                {
                    *color = preset;
                    picked = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let (label, _) = ui.allocate_exact_size(vec2(width, 32.), Sense::hover());
            ui.painter().text(
                label.left_center() + vec2(8., 0.),
                Align2::LEFT_CENTER,
                "Saved",
                theme::body(13.),
                SUBTLE,
            );
            for (i, slot) in palette.iter_mut().enumerate() {
                picked |= widgets::saved_spot(ui, i, slot, color);
            }
        });
        if open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        ui.data_mut(|d| d.insert_temp(key, open));
        if open {
            ui.add_space(6.);
            widgets::colour_editor(ui, color);
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_pulses_are_distinct_and_static_is_unchanged() {
        let orange = Rgb(255, 128, 0);
        let preview = |effect| resting_preview(Some(effect), orange);
        let steady = preview(Effect::Static);
        assert_eq!(steady, vec![orange; 12]);
        let breath = preview(Effect::Breathing);
        let flash = preview(Effect::Flashing);
        assert_ne!(breath, steady);
        assert_ne!(flash, steady);
        assert_ne!(breath, flash);
        assert_eq!(
            preview(Effect::Rainbow),
            built_in_frame(Some(Effect::Rainbow), RESTING, 12, orange)
        );
    }

    #[test]
    fn the_ring_shows_any_number_of_leds() {
        let (red, black) = (Rgb(255, 0, 0), Rgb(0, 0, 0));
        assert_eq!(resample::<3>(&[red, black, red]), [red, black, red]);
        assert_eq!(resample::<2>(&[red, red, black, black]), [red, black]);
        assert_eq!(resample::<4>(&[red, black]), [red, red, black, black]);
    }
}
