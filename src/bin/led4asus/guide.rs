//! A few short pages for new users. The last one asks them to set up their lights.

use aura::pattern::{Live, Pattern};
use aura::protocol::{Effect, Rgb};
use eframe::egui::{RichText, Sense, Ui, vec2};

use crate::App;
use crate::check::Checked;
use crate::marks::LookIcon;
use crate::theme::{self, INK, SUBTLE};
use crate::view::note;
use crate::widgets::{self, Icon, pill};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Effects,
    Adjust,
    Close,
    Setup,
}

const PAGES: [Page; 4] = [Page::Effects, Page::Adjust, Page::Close, Page::Setup];

pub struct Guide {
    page: usize,
    /// The picture plays an effect of its own. It stops once the user picks a real one.
    pub playing: bool,
}

/// What stands before a line of the guide.
enum Mark {
    Look(LookIcon),
    Zones,
    Button(Icon),
}

impl Guide {
    pub fn new() -> Self {
        Self {
            page: 0,
            playing: true,
        }
    }

    /// What the picture shows. The real lights don't change.
    pub fn picture(&self) -> Option<Live> {
        let pattern = match PAGES[self.page] {
            Page::Effects => Pattern::Aurora,
            Page::Adjust => Pattern::Plasma,
            Page::Close => Pattern::LavaLamp,
            Page::Setup => Pattern::Tide,
        };
        self.playing.then(|| Live {
            pattern: Some(pattern),
            ..Live::default()
        })
    }
}

fn line(ui: &mut Ui, mark: Mark, title: &str, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (area, _) = ui.allocate_exact_size(vec2(24.0, 36.0), Sense::hover());
        let (painter, spot) = (ui.painter(), area.center());
        match mark {
            Mark::Look(icon) => icon.paint(painter, spot, theme::GOLD, 1.0),
            Mark::Zones => widgets::zone_icon(painter, spot, 0, INK),
            Mark::Button(icon) => widgets::icon(painter, spot, icon, INK),
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).color(INK).font(theme::body(14.5)));
            note(ui, text);
        });
    });
}

impl App {
    /// The current page of the guide, in place of the controls.
    pub fn guide_page(&mut self, ui: &mut Ui) {
        let Some(guide) = &mut self.guide else {
            return;
        };
        let page = PAGES[guide.page];
        let last = PAGES.len() - 1;
        let ready = self.info.is_some();
        let [r, g, b] = self.tint.map(|v| v as u8);
        let tint = eframe::egui::Color32::from_rgb(r, g, b);
        let mut go = guide.page;
        let mut setup = None;
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let title = match page {
                Page::Effects => "Pick an effect",
                Page::Adjust => "Make it yours",
                Page::Close => "Then close it",
                Page::Setup => "Set up your lights",
            };
            ui.label(RichText::new(title).font(theme::title(24.0)));
            match page {
                Page::Effects => {
                    line(
                        ui,
                        Mark::Look(LookIcon::Live(Pattern::Aurora)),
                        "Live effects",
                        "Drawn by your PC. These have the most to customize, for very little CPU.",
                    );
                    line(
                        ui,
                        Mark::Look(LookIcon::BuiltIn(Some(Effect::Rainbow))),
                        "Built-in effects",
                        "Run by the motherboard itself. They use no CPU at all.",
                    );
                    if guide.playing {
                        note(
                            ui,
                            "The picture above is only a preview. Your lights change when you pick \
                         an effect.",
                        );
                    }
                }
                Page::Adjust => {
                    line(
                        ui,
                        Mark::Zones,
                        "All lights, or one part",
                        "Give the motherboard and the components the same effect, or one each.",
                    );
                    line(
                        ui,
                        Mark::Look(LookIcon::Live(Pattern::Plasma)),
                        "Colours, speed and more",
                        "Each live effect has its own adjustments and remembers them.",
                    );
                }
                Page::Close => {
                    line(
                        ui,
                        Mark::Look(LookIcon::Live(Pattern::LavaLamp)),
                        "Nothing to save",
                        "Your choice is kept, and your lights carry on after you close the \
                         window.",
                    );
                    line(
                        ui,
                        Mark::Button(Icon::Settings),
                        "Settings are at the top right",
                        "For smoothness, starting with Windows, and lights while the PC is off.",
                    );
                }
                Page::Setup => {
                    say_setup(ui);
                    if !ready {
                        note(ui, "Waiting for the LED controller...");
                    }
                }
            }
            ui.horizontal(|ui| {
                if page == Page::Setup {
                    if ready && pill(ui, "Start setup", true, tint).clicked() {
                        setup = Some(true);
                    }
                    if pill(ui, "Later", false, tint).clicked() {
                        setup = Some(false);
                    }
                } else {
                    if pill(ui, "Next", true, tint).clicked() {
                        go += 1;
                    }
                    if pill(ui, "Skip", false, tint).clicked() {
                        go = last;
                    }
                }
                if go > 0 && go == guide.page && pill(ui, "Back", false, tint).clicked() {
                    go -= 1;
                }
                // How far along this is.
                let size = vec2(ui.available_width(), 30.0);
                let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                for i in 0..PAGES.len() {
                    let left = 13.0 * (last - i) as f32 + 5.0;
                    let spot = area.right_center() - vec2(left, 0.0);
                    let color = if i == guide.page {
                        tint
                    } else {
                        theme::fade(SUBTLE, 0.4)
                    };
                    ui.painter().circle_filled(spot, 3.5, color);
                }
            });
        });
        guide.page = go;
        match setup {
            Some(true) => {
                self.guide = None;
                self.start_check();
            }
            Some(false) => {
                self.guide = None;
                if self.state.checked == Checked::New {
                    self.state.checked = Checked::Skipped;
                }
            }
            None => {}
        }
    }

    /// Stops the preview, because the user has picked a real effect.
    pub fn guide_picked(&mut self) {
        if let Some(guide) = &mut self.guide {
            guide.playing = false;
        }
    }
}

fn say_setup(ui: &mut Ui) {
    ui.label(
        RichText::new(
            "Please do this once. It takes about a minute, and you only have to look at your \
             lights and answer.",
        )
        .font(theme::body(14.5)),
    );
    line(
        ui,
        Mark::Look(LookIcon::BuiltIn(Some(Effect::Static))),
        "Find your lights",
        "Checks how your motherboard and its ARGB headers respond.",
    );
    line(
        ui,
        Mark::Look(LookIcon::Live(Pattern::Comet)),
        "Count your LEDs",
        "Live effects need the right number to move smoothly from end to end.",
    );
}

/// The colour that fits the picture.
pub fn tint(live: &Live) -> Rgb {
    live.colors(Rgb(255, 255, 255)).at(0.25)
}
