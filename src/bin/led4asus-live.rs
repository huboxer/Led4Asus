//! Draws the chosen live pattern while the window is closed. Exits right away if there is
//! none. `--stop` ends a running copy; `--demo` runs without the LED controller.
// The name people see.
#![allow(non_snake_case)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use aura::background::{self, Turn};
use aura::device::{self, Simulated, Transport};
use aura::worker::run_live;

fn main() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    if has("--stop") {
        background::stop();
        return;
    }
    let Ok(settings) = background::load() else {
        return;
    };
    if !settings.is_live() {
        return;
    }
    let Some(turn) = Turn::claim() else {
        return;
    };
    let demo = has("--demo");
    let open = || -> anyhow::Result<Box<dyn Transport>> {
        Ok(if demo {
            Box::new(Simulated::default())
        } else {
            Box::new(device::open()?)
        })
    };
    let take_over = || {
        let taken = background::take_over();
        // Only now, so that a busy PC doesn't slow down the handover.
        background::lower_priority();
        taken
    };
    let position = background::position();
    if position.is_none() {
        background::lower_priority();
    }
    run_live(open, settings, position, take_over, |time| turn.wait(time));
}
