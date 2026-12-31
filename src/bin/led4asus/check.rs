//! The light check: finds out how to reach the lights of this PC by asking what lit up.

use std::time::{Duration, Instant};

use aura::lighting::Settings;
use aura::protocol::{Rgb, ZoneKind};
use aura::report;
use aura::wiring::{Check, Outcome, Reach, Seen};
use aura::worker::Status;
use eframe::egui::{Color32, RichText, Ui, vec2};
use serde::{Deserialize, Serialize};

use crate::view::note;
use crate::widgets::{self, pill};
use crate::{App, Zone, theme};

/// How far the owner of this PC has got with the light check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Checked {
    /// Not asked yet
    #[default]
    New,
    Skipped,
    /// Something didn't react
    Partly,
    Fully,
}

impl Checked {
    /// For settings from before the check existed, whose lights already worked.
    pub fn before() -> Self {
        Checked::Skipped
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Look,
    Count,
    Done,
}

pub struct Checking {
    check: Check,
    page: Page,
    since: Instant,
    white: bool,
}

impl Checking {
    pub fn finished(&self) -> bool {
        self.page == Page::Done
    }

    /// Which of the two colours it is time for: each gets a second.
    fn is_white(&self) -> bool {
        self.since.elapsed().as_secs() % 2 == 1
    }

    /// Follows the clock.
    pub fn tick(&mut self) {
        self.white = self.is_white();
    }

    /// What the lights should show, unless the page doesn't decide that.
    pub fn settings(&self) -> Option<Settings> {
        (self.page == Page::Look).then(|| self.check.settings(self.white))
    }

    /// The colour of a zone in the picture.
    pub fn color(&self, zone: Zone) -> Option<Rgb> {
        if self.page != Page::Look {
            return None;
        }
        let tested = match self.check.part() {
            Some(ZoneKind::Board) => zone == Zone::Board,
            Some(ZoneKind::Argb) => zone == Zone::Components,
            None => false,
        };
        Some(match (tested, self.white) {
            (false, _) => Rgb(0, 0, 0),
            (true, false) => Rgb(0, 0, 255),
            (true, true) => Rgb(255, 255, 255),
        })
    }
}

fn say(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::body(14.5)));
}

impl App {
    /// Invites new users to the light check.
    pub fn check_offer(&mut self, ui: &mut Ui) {
        let Some(info) = &self.info else {
            return;
        };
        if self.state.checked != Checked::New || self.checking.is_some() {
            return;
        }
        let tested = info.is_tested();
        let tint = self.tint();
        widgets::card(ui, |ui| {
            ui.label(RichText::new("Check your lights").font(theme::title(21.)));
            note(
                ui,
                if tested {
                    "It takes about a minute and finds out how many LEDs you have."
                } else {
                    "This motherboard is untested. A quick check takes \
                     about a minute and shows which effects work."
                },
            );
            ui.horizontal(|ui| {
                if pill(ui, "Check my lights", true, tint).clicked() {
                    self.start_check();
                }
                if pill(ui, "Not now", false, tint).clicked() {
                    self.state.checked = Checked::Skipped;
                }
            });
        });
    }

    pub fn start_check(&mut self) {
        let Some(info) = &self.info else {
            return;
        };
        self.checking = Some(Checking {
            check: Check::new(&info.layout),
            page: Page::Look,
            since: Instant::now(),
            white: false,
        });
        self.setting_up = true;
        self.counting = false;
    }

    /// Leaves the settings, and an unfinished check without its results.
    pub fn close_setup(&mut self) {
        self.setting_up = false;
        self.counting = false;
        self.checking = None;
    }

    pub fn check_page(&mut self, ui: &mut Ui) {
        // Taken out so that the page can use everything else.
        let Some(mut checking) = self.checking.take() else {
            return;
        };
        ui.ctx().request_repaint_after(Duration::from_millis(100));
        let open = match checking.page {
            Page::Look => self.look_page(ui, &mut checking),
            Page::Count => {
                widgets::heading(ui, "How many LEDs are there?", "");
                self.led_counts(ui, true);
                if pill(ui, "Done", true, self.tint()).clicked() {
                    self.counting = false;
                    checking.page = Page::Done;
                }
                true
            }
            Page::Done => self.done_page(ui, &checking),
        };
        if open {
            self.checking = Some(checking);
        } else {
            self.close_setup();
        }
    }

    /// Asks what the lights are doing. Returns false to stop.
    fn look_page(&mut self, ui: &mut Ui, checking: &mut Checking) -> bool {
        let tint = self.tint();
        let Some(part) = checking.check.part() else {
            return false;
        };
        let mut seen = None;
        let mut stop = false;
        let (title, place, missing) = match part {
            ZoneKind::Board => (
                "Motherboard lights",
                "Look at the lights on the motherboard itself, and at any strip on a 4-pin RGB \
                 header.",
                "It has no lights",
            ),
            ZoneKind::Argb => (
                "ARGB lights",
                "Look at the fans and strips connected to the 3-pin ARGB headers.",
                "Nothing is connected",
            ),
        };
        widgets::heading(ui, title, "");
        widgets::card(ui, |ui| {
            say(ui, place);
            say(
                ui,
                "They should switch between blue and white every second. What do they do?",
            );
            let (attempt, tries) = checking.check.progress();
            if attempt > 1 {
                note(
                    ui,
                    &format!("Now trying another way: {attempt} of {tries}. Look again."),
                );
            }
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                for (label, answer) in [
                    ("Blue and white", Seen::Both),
                    ("Only blue", Seen::Blue),
                    ("Only white", Seen::White),
                    ("Neither", Seen::Nothing),
                    (missing, Seen::NotThere),
                ] {
                    if pill(ui, label, false, tint).clicked() {
                        seen = Some(answer);
                    }
                }
            });
            note(
                ui,
                "Choose Neither if other lights react instead. Nothing is saved to the \
                 motherboard during the check.",
            );
        });
        if pill(ui, "Stop the check", false, tint).clicked() {
            stop = true;
        }
        if let Some(seen) = seen {
            checking.check.answer(seen);
            checking.since = Instant::now();
            checking.white = false;
            if checking.check.part().is_none() {
                self.finish_looking(checking);
            }
        }
        !stop
    }

    fn finish_looking(&mut self, checking: &mut Checking) {
        let outcomes = checking.check.outcomes();
        self.state.settings.setup.wiring = checking.check.wiring();
        let missing = |(_, o): &(_, Outcome)| {
            matches!(o, Outcome::NotFound)
                || matches!(o, Outcome::Found(reach) if *reach != Reach::Everything)
        };
        self.state.checked = if outcomes.iter().any(missing) {
            Checked::Partly
        } else {
            Checked::Fully
        };
        // Counting needs the app to draw.
        let can_count = outcomes.iter().any(|(part, outcome)| {
            *part == ZoneKind::Argb
                && matches!(outcome, Outcome::Found(r) if *r != Reach::BuiltInOnly)
        });
        checking.page = if can_count { Page::Count } else { Page::Done };
        self.counting = can_count;
    }

    /// Sums up. Returns false once it has been read.
    fn done_page(&mut self, ui: &mut Ui, checking: &Checking) -> bool {
        let tint = self.tint();
        widgets::heading(ui, "Result", "");
        widgets::card(ui, |ui| {
            for (part, outcome) in checking.check.outcomes() {
                let name = match part {
                    ZoneKind::Board => "Motherboard",
                    ZoneKind::Argb => "ARGB lights",
                };
                let (text, color): (_, Color32) = match outcome {
                    Outcome::Found(Reach::Everything) => ("Everything works", theme::GOOD),
                    Outcome::Found(Reach::LiveOnly) => {
                        ("Live effects and plain colours work", theme::GOLD)
                    }
                    Outcome::Found(Reach::BuiltInOnly) => {
                        ("Only built-in effects work", theme::GOLD)
                    }
                    Outcome::NotFound => ("No reaction", theme::BAD),
                    Outcome::NotThere => ("Skipped", theme::SUBTLE),
                };
                widgets::row(ui, name, text, color);
            }
            if self.state.checked == Checked::Partly {
                note(
                    ui,
                    "To help get the rest working, copy the board details and send them to \
                     whoever gave you Led4Asus.",
                );
            }
        });
        if self.state.checked == Checked::Partly {
            self.copy_details(ui);
        }
        !pill(ui, "Finish", true, tint).clicked()
    }

    /// A button for the details of this motherboard.
    pub fn copy_details(&mut self, ui: &mut Ui) {
        const STAY: Duration = Duration::from_secs(2);
        let age = self.copied_at.map(|at| at.elapsed());
        let copied = age.is_some_and(|age| age < STAY);
        let label = if copied {
            ui.ctx().request_repaint_after(STAY);
            "Copied"
        } else {
            "Copy board details"
        };
        if pill(ui, label, copied, self.tint()).clicked() {
            let problem = match &self.status {
                Some(Status::Failed(error)) => Some(error.as_str()),
                _ => None,
            };
            let wiring = &self.state.settings.setup.wiring;
            let details = report::details(self.info.as_ref(), wiring, problem);
            ui.ctx().copy_text(details);
            self.copied_at = Some(Instant::now());
        }
    }
}
