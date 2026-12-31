//! Finds out whether a game fills the main or captured screen, to stay out of its way.
//!
//! This only looks at windows from the outside: their place, their style and the name of
//! their class. It never opens the game's process, which anti-cheat software might mind.

use std::time::{Duration, Instant};

/// Left, top, right and bottom.
type Area = [i32; 4];

/// Windows of browsers and video players. People want their lights to follow a film. Matched
/// at the start.
#[cfg(any(windows, test))]
const VIDEO: [&str; 7] = [
    "Chrome_WidgetWin",
    "MozillaWindowClass",
    "mpv",
    "MediaPlayerClassic",
    "PotPlayer",
    // VLC
    "Qt5",
    "Qt6",
];
/// Parts of Windows that also fill the screen: the desktop, the task view, the Start menu, and
/// NVIDIA's invisible overlay.
#[cfg(any(windows, test))]
const DESKTOP: [&str; 9] = [
    "#32769",
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
    "Windows.UI.Core.CoreWindow",
    "CEF-OSC-WIDGET",
];

#[cfg(any(windows, test))]
struct Seen<'a> {
    class: &'a str,
    area: Area,
    /// An ordinary window that was maximized. With a hidden taskbar it covers everything too.
    maximized: bool,
}

#[cfg(any(windows, test))]
fn is_game(window: &Seen, screen: Area) -> bool {
    // Rounded when Windows scales the screen, so allow for a little less.
    let [left, top, right, bottom] = window.area;
    let fills = left <= screen[0] + 2
        && top <= screen[1] + 2
        && right >= screen[2] - 2
        && bottom >= screen[3] - 2;
    let named = |names: &[&str]| names.iter().any(|n| window.class.starts_with(n));
    fills && !window.maximized && !named(&VIDEO) && !named(&DESKTOP)
}

/// Looks now and then whether a game fills the screen.
pub struct Games {
    checked: Option<Instant>,
    /// Checks in a row without one. A loading screen or a notification is no reason to start.
    clear: u8,
}

impl Games {
    const EVERY: Duration = Duration::from_secs(1);

    pub fn new() -> Self {
        Self {
            checked: None,
            clear: 2,
        }
    }

    /// Whether one is running. Cheap enough to ask with every frame.
    pub fn playing(&mut self) -> bool {
        self.playing_on(None)
    }

    /// Keep protecting the main screen even when capturing another display.
    pub(crate) fn playing_on(&mut self, secondary: Option<Area>) -> bool {
        self.check(|| {
            game_on_screen(None) || secondary.is_some_and(|area| game_on_screen(Some(area)))
        })
    }

    fn check(&mut self, look: impl FnOnce() -> bool) -> bool {
        if self.checked.is_none_or(|at| at.elapsed() >= Self::EVERY) {
            self.checked = Some(Instant::now());
            self.clear = if look() { 0 } else { (self.clear + 1).min(2) };
        }
        self.clear < 2
    }
}

impl Default for Games {
    fn default() -> Self {
        Self::new()
    }
}

use os::game_on_screen;

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GWL_STYLE, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowLongW,
        GetWindowRect, IsWindowVisible, IsZoomed, WS_CAPTION, WindowFromPoint,
    };

    use super::{Area, Seen, is_game};

    fn area(r: RECT) -> Area {
        [r.left, r.top, r.right, r.bottom]
    }

    /// Takes a few microseconds, but once a second is plenty.
    pub fn game_on_screen(selected: Option<Area>) -> bool {
        const NOWHERE: RECT = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: every struct is valid for writing and has its size set where needed. All of
        // these accept windows that have just closed, and then return zero.
        unsafe {
            let screen = if let Some(area) = selected {
                area
            } else {
                let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    return false;
                }
                area(info.rcMonitor)
            };
            let game = |window: HWND| {
                if window.is_null() || IsWindowVisible(window) == 0 {
                    return false;
                }
                let mut place = NOWHERE;
                if GetWindowRect(window, &mut place) == 0 {
                    return false;
                }
                let mut name = [0u16; 64];
                let length = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32);
                let class = String::from_utf16_lossy(&name[..length.max(0) as usize]);
                let framed = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
                let seen = Seen {
                    class: &class,
                    area: area(place),
                    maximized: framed && IsZoomed(window) != 0,
                };
                is_game(&seen, screen)
            };
            let middle = POINT {
                x: (screen[0] + screen[2]) / 2,
                y: (screen[1] + screen[3]) / 2,
            };
            // Also when the user is busy on a second screen while the game runs on this one.
            game(GetForegroundWindow()) || game(GetAncestor(WindowFromPoint(middle), GA_ROOT))
        }
    }
}

#[cfg(not(windows))]
mod os {
    pub fn game_on_screen(_: Option<super::Area>) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_games_that_fill_the_screen_count() {
        let screen = [0, 0, 2560, 1440];
        let game = |class, area, maximized| {
            let window = Seen {
                class,
                area,
                maximized,
            };
            is_game(&window, screen)
        };
        assert!(game("UnrealWindow", screen, false));
        assert!(game("UnityWndClass", [-1, -1, 2561, 1441], false));
        assert!(game("SDL_app", [0, 0, 2559, 1439], false), "rounded");
        assert!(
            !game("UnrealWindow", [100, 100, 1380, 820], false),
            "in a window"
        );
        assert!(
            !game("Notepad", [-8, -8, 2568, 1448], true),
            "taskbar hidden"
        );
        assert!(
            !game("UnrealWindow", [2560, 0, 5120, 1440], false),
            "second screen"
        );
        for film in [
            "Chrome_WidgetWin_1",
            "MozillaWindowClass",
            "Qt5152QWindowIcon",
        ] {
            assert!(!game(film, screen, false), "{film}");
        }
        for system in DESKTOP {
            assert!(!game(system, screen, false), "{system}");
        }
    }

    #[test]
    fn asking_the_system_works() {
        game_on_screen(None);
    }

    #[test]
    fn a_game_on_a_portrait_display_left_of_main_is_detected() {
        let area = [-1440, -350, 0, 2210];
        let game = Seen {
            area,
            class: "UnityWndClass",
            maximized: false,
        };
        assert!(is_game(&game, area));
        assert!(!is_game(&game, [0, 0, 1920, 1080]));
    }

    #[test]
    fn a_game_pauses_at_once_and_resumes_when_it_is_really_gone() {
        let mut games = Games::new();
        let mut look = |now| {
            games.checked = None;
            games.check(|| now)
        };
        assert!(!look(false));
        assert!(look(true));
        assert!(look(false), "perhaps only a loading screen");
        assert!(!look(false));
        games.check(|| panic!("only once a second"));
    }
}
