//! Keeps live patterns running while the window is closed, using a small separate program.
//!
//! The program only exists while a live pattern needs it. With a built-in effect nothing
//! runs and nothing is registered to start with Windows.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::automation::Plan;
use crate::lighting::Settings;
use crate::worker::Position;

pub use os::{
    Turn, claim_window, close_window, forget_startup, hide_window, lower_priority, stop, take_over,
};

/// The window's title, the folder for settings and the startup entry.
pub const NAME: &str = "Led4Asus";
/// What it was called before version 0.4.
const OLD_NAME: &str = "LedControl";

const RESUME: &str = "--resume=";

const PROGRAM: &str = if cfg!(windows) {
    "Led4Asus-live.exe"
} else {
    "Led4Asus-live"
};

fn program() -> Result<PathBuf> {
    let path = std::env::current_exe()?.with_file_name(PROGRAM);
    anyhow::ensure!(path.is_file(), "{PROGRAM} is missing next to {NAME}");
    Ok(path)
}

/// The folder that holds every program's settings.
pub(crate) fn settings_base() -> Result<PathBuf> {
    let home = || std::env::home_dir().map(|h| h.join(".local/share"));
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(home)
    };
    base.context("could not find the folder for settings")
}

fn settings_file() -> Result<PathBuf> {
    Ok(settings_base()?.join(NAME).join("background.ron"))
}

/// Takes over the settings from before the name changed, if there are none yet.
pub fn adopt_old_settings() {
    if let Ok(base) = settings_base() {
        adopt(&base);
    }
}

fn adopt(base: &Path) {
    let (old, new) = (base.join(OLD_NAME), base.join(NAME));
    if old.is_dir() && !new.exists() {
        // If it fails, the app starts with its defaults, which is no reason to stop.
        let _ = fs::rename(old, new);
    }
}

/// What the background program should show.
pub fn load() -> Result<Plan> {
    parse(&fs::read_to_string(settings_file()?)?)
}

fn parse(text: &str) -> Result<Plan> {
    // Before version 0.7 there was nothing but the lights.
    ron::from_str(text)
        .or_else(|error| {
            ron::from_str::<Settings>(text)
                .map(Plan::new)
                .map_err(|_| error)
        })
        .context("the settings for the background program are damaged")
}

/// Registers the background program to start with Windows if `plan` needs it, and removes
/// it if not. Returns whether it is needed.
pub fn sync(plan: &Plan, enabled: bool) -> Result<bool> {
    let needed = enabled && plan.needs_program();
    let file = settings_file()?;
    if needed {
        let program = program()?;
        fs::create_dir_all(file.parent().context("no settings folder")?)?;
        // Written aside first, so a crash can't leave half a file.
        let draft = file.with_extension("new");
        fs::write(&draft, ron::to_string(plan)?)?;
        fs::rename(&draft, &file)?;
        os::set_startup(Some(&program))?;
    } else {
        os::set_startup(None)?;
        if file.exists() {
            fs::remove_file(&file)?;
        }
    }
    Ok(needed)
}

/// Starts the background program next to this one and waits until it has taken over the
/// lights. Keep drawing meanwhile. If it returns false, nothing took over.
pub fn hand_over(position: Position) -> bool {
    program().is_ok_and(|program| os::hand_over(&program, &format!("{RESUME}{position}")))
}

/// What the background program was told by [`hand_over`].
pub fn position() -> Option<Position> {
    std::env::args().find_map(|a| a.strip_prefix(RESUME)?.parse().ok())
}

#[cfg(windows)]
mod os {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null;
    use std::time::{Duration, Instant};

    use anyhow::{Result, ensure};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GetLastError,
        HANDLE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows_sys::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, CreateEventW, CreateMutexW, CreateProcessW,
        EVENT_MODIFY_STATE, GetCurrentProcess, OpenEventW, OpenMutexW, PROCESS_INFORMATION,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, ResetEvent,
        STARTF_FORCEOFFFEEDBACK, STARTUPINFOW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
        SetPriorityClass, SetProcessInformation, WaitForMultipleObjects, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsWindowVisible, PostMessageW, SW_HIDE, SW_RESTORE, SetForegroundWindow,
        ShowWindow, WM_CLOSE,
    };

    use super::{NAME, OLD_NAME};

    const STARTUP_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const STARTUP_SWITCH: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    // These keep the app's first name. Nobody sees them, and this way a copy from before the
    // name changed can still be found and stopped.
    const RUNNING: &str = r"Local\LedControl.Live.Running";
    const STOP: &str = r"Local\LedControl.Live.Stop";
    const READY: &str = r"Local\LedControl.Live.Ready";
    const WINDOW: &str = r"Local\LedControl.Window";

    fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    /// Closes its handle when dropped.
    struct Owned(HANDLE);

    impl Owned {
        fn new(handle: HANDLE) -> Option<Self> {
            (!handle.is_null()).then_some(Self(handle))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the handle is open and owned by this value.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// A named mutex that shows a program is running. `None` if another copy has it.
    fn claim(name: &str) -> Option<Owned> {
        let name = wide(name);
        // SAFETY: `name` is a null-terminated string that outlives the call.
        let (mutex, error) = unsafe { (CreateMutexW(null(), 0, name.as_ptr()), GetLastError()) };
        let mutex = Owned::new(mutex)?;
        (error != ERROR_ALREADY_EXISTS).then_some(mutex)
    }

    /// The background program's right to run, and how it hears that it should stop.
    pub struct Turn {
        stop: Owned,
        _running: Owned,
    }

    impl Turn {
        pub fn claim() -> Option<Self> {
            let running = claim(RUNNING)?;
            let name = wide(STOP);
            // SAFETY: `name` is null-terminated and outlives the call.
            let stop = Owned::new(unsafe { CreateEventW(null(), 1, 0, name.as_ptr()) })?;
            // SAFETY: the handle was just created. An old request to stop isn't for us.
            unsafe { ResetEvent(stop.0) };
            Some(Self {
                stop,
                _running: running,
            })
        }

        /// Sleeps for `time`. Returns true when the program should stop.
        pub fn wait(&self, time: Duration) -> bool {
            // Waiting for an event is rounded up to steps of 16 ms, which makes movement
            // uneven. Sleeping is precise, so the event is only looked at after each frame.
            let ms = if time <= Duration::from_millis(50) {
                std::thread::sleep(time);
                0
            } else {
                time.as_millis().min(60_000) as u32
            };
            // SAFETY: the handle stays open as long as `self`.
            unsafe { WaitForSingleObject(self.stop.0, ms) != WAIT_TIMEOUT }
        }
    }

    /// Stops the background program and waits until it has let go of the lights.
    pub fn stop() {
        let (stop, running) = (wide(STOP), wide(RUNNING));
        // SAFETY: both names are null-terminated and outlive the calls.
        let Some(event) = Owned::new(unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, stop.as_ptr()) })
        else {
            return;
        };
        // SAFETY: the event handle is open.
        unsafe { SetEvent(event.0) };
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            // SAFETY: as above.
            let handle = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, running.as_ptr()) };
            if Owned::new(handle).is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// See the function of the same name outside this module.
    pub fn hand_over(program: &Path, argument: &str) -> bool {
        let name = wide(READY);
        // SAFETY: `name` is null-terminated and outlives the call.
        let ready = Owned::new(unsafe { CreateEventW(null(), 1, 0, name.as_ptr()) });
        let Some(ready) = ready else {
            return false;
        };
        let mut command = std::ffi::OsString::from("\"");
        command.push(program);
        command.push("\" ");
        command.push(argument);
        let (path, mut command) = (wide(program), wide(command));
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            // Otherwise Windows shows a loading cursor, waiting for a window that never
            // opens.
            dwFlags: STARTF_FORCEOFFFEEDBACK,
            ..Default::default()
        };
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: both strings are null-terminated, `command` is writable as required, and
        // everything outlives the call.
        let started = unsafe {
            CreateProcessW(
                path.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                0,
                null(),
                null(),
                &startup,
                &mut process,
            )
        };
        if started == 0 {
            return false;
        }
        let (process, _thread) = (Owned(process.hProcess), Owned(process.hThread));
        // Also ends early if the program does.
        let handles = [ready.0, process.0];
        // SAFETY: both handles are open.
        let first = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, 5000) };
        if first == WAIT_OBJECT_0 {
            return true;
        }
        // From here on it would find nobody to take over from.
        drop(ready);
        stop();
        false
    }

    /// Tells the program that called [`hand_over`] to let go of the lights. Returns false
    /// if there is none.
    pub fn take_over() -> bool {
        let name = wide(READY);
        // SAFETY: `name` is null-terminated and outlives the call.
        let ready = Owned::new(unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) });
        // SAFETY: the handle is open.
        ready.is_some_and(|ready| unsafe { SetEvent(ready.0) } != 0)
    }

    pub fn set_startup(program: Option<&Path>) -> Result<()> {
        let (key, name) = (wide(STARTUP_KEY), wide(NAME));
        let error = match program {
            Some(program) => {
                let mut command = std::ffi::OsString::from("\"");
                command.push(program);
                command.push("\"");
                let command = wide(command);
                // SAFETY: the strings are null-terminated and the size covers `command`.
                unsafe {
                    RegSetKeyValueW(
                        HKEY_CURRENT_USER,
                        key.as_ptr(),
                        name.as_ptr(),
                        REG_SZ,
                        command.as_ptr().cast(),
                        std::mem::size_of_val(&command[..]) as u32,
                    )
                }
            }
            None => forget(NAME),
        };
        ensure!(
            error == ERROR_SUCCESS,
            "could not change the startup entry (error {error})"
        );
        // Otherwise both would start. Usually it is long gone, so errors don't matter.
        forget(OLD_NAME);
        Ok(())
    }

    /// Removes the startup entry, also one that was turned off in Windows' own settings.
    pub fn forget_startup() -> Result<()> {
        set_startup(None)?;
        // Windows keeps its on or off switch here. Usually there is none.
        let key = wide(STARTUP_SWITCH);
        for name in [NAME, OLD_NAME] {
            let name = wide(name);
            // SAFETY: both strings are null-terminated.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        }
        Ok(())
    }

    /// Returns a Windows error code. A missing entry isn't an error.
    fn forget(name: &str) -> u32 {
        let (key, name) = (wide(STARTUP_KEY), wide(name));
        // SAFETY: both strings are null-terminated.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            error => error,
        }
    }

    /// Lets every other program go first, and asks for efficient CPU speeds.
    pub fn lower_priority() {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        // SAFETY: the pointer and size describe `state`. Both calls are only hints, so a
        // failure is harmless.
        unsafe {
            SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&raw const state).cast(),
                size_of_val(&state) as u32,
            );
        }
    }

    fn find_window(title: &str) -> Option<HWND> {
        // The class of the app's windows. An Explorer window can have the same title, when it
        // shows the folder of the app.
        let (class, title) = (wide("Window Class"), wide(title));
        // SAFETY: both strings are null-terminated and outlive the call.
        let window = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
        (!window.is_null()).then_some(window)
    }

    /// Marks the window as open for as long as the result lives. If it already is, brings
    /// that one to the front and returns `None`: two windows would fight over the lights.
    pub fn claim_window(title: &str) -> Option<impl Sized> {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let claimed = claim(WINDOW);
            if claimed.is_some() || Instant::now() > deadline {
                return claimed;
            }
            // SAFETY: these accept any window handle, even one that has just closed.
            unsafe {
                if let Some(window) = find_window(title).or_else(|| find_window(OLD_NAME))
                    && IsWindowVisible(window) != 0
                {
                    ShowWindow(window, SW_RESTORE);
                    SetForegroundWindow(window);
                    return None;
                }
            }
            // A hidden one is still closing, so wait for it.
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// Makes closing feel instant, while the lights are still being handed over.
    pub fn hide_window(title: &str) {
        if let Some(window) = find_window(title) {
            // SAFETY: accepts any window handle.
            unsafe { ShowWindow(window, SW_HIDE) };
        }
    }

    /// Closes the window as if the user did, and waits until it has saved its settings.
    /// Returns false if it stays open.
    pub fn close_window() -> bool {
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut asked = false;
        while Instant::now() < deadline {
            if claim(WINDOW).is_some() {
                return true;
            }
            if !asked && let Some(window) = find_window(NAME).or_else(|| find_window(OLD_NAME)) {
                // SAFETY: both accept any window handle. A minimized window doesn't answer.
                unsafe {
                    ShowWindow(window, SW_RESTORE);
                    asked = PostMessageW(window, WM_CLOSE, 0, 0) != 0;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

/// Led4Asus is for Windows. This is enough to develop it elsewhere.
#[cfg(not(windows))]
mod os {
    use std::path::Path;
    use std::time::Duration;

    pub struct Turn;

    impl Turn {
        pub fn claim() -> Option<Self> {
            Some(Self)
        }

        pub fn wait(&self, time: Duration) -> bool {
            std::thread::sleep(time);
            false
        }
    }

    pub fn stop() {}

    pub fn hand_over(program: &Path, argument: &str) -> bool {
        std::process::Command::new(program)
            .arg(argument)
            .spawn()
            .is_ok()
    }

    pub fn take_over() -> bool {
        false
    }

    pub fn hide_window(_title: &str) {}

    pub fn set_startup(_program: Option<&Path>) -> anyhow::Result<()> {
        Ok(())
    }

    pub fn forget_startup() -> anyhow::Result<()> {
        Ok(())
    }

    pub fn close_window() -> bool {
        true
    }

    pub fn lower_priority() {}

    pub fn claim_window(_title: &str) -> Option<impl Sized> {
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_before_automatic_changes_still_load() {
        let mut settings = Settings::new(crate::lighting::Look::OFF);
        settings.live.pattern = Some(crate::pattern::Pattern::Comet);
        let old = ron::to_string(&settings).unwrap();
        assert_eq!(parse(&old).unwrap(), Plan::new(settings));
        assert!(parse("(").is_err());
    }

    #[test]
    fn display_choice_is_for_the_background_program_only() {
        let old: crate::lighting::Setup = ron::from_str("(follow_games:true)").unwrap();
        assert!(old.follow_games && old.display.is_none());
        let mut settings = Settings::new(crate::lighting::Look::OFF);
        settings.live.pattern = Some(crate::pattern::Pattern::ScreenColors);
        settings.setup.display = Some(u64::MAX);
        assert_eq!(settings.stored().setup.display, None);
        let plan = Plan::new(settings);
        let loaded = parse(&ron::to_string(&plan).unwrap()).unwrap();
        assert_eq!(loaded.lights()().setup.display, Some(u64::MAX));
    }

    #[test]
    fn old_settings_move_once_and_never_replace_new_ones() {
        let base = std::env::temp_dir().join(format!("led4asus-test-{}", std::process::id()));
        let app = |name: &str| base.join(name).join("data").join("app.ron");
        let write = |name: &str, text: &str| {
            fs::create_dir_all(app(name).parent().unwrap()).unwrap();
            fs::write(app(name), text).unwrap();
        };
        fs::create_dir_all(&base).unwrap();
        adopt(&base);
        assert!(!base.join(NAME).exists());

        write(OLD_NAME, "mine");
        adopt(&base);
        assert_eq!(fs::read_to_string(app(NAME)).unwrap(), "mine");
        assert!(!base.join(OLD_NAME).exists());

        write(OLD_NAME, "older");
        adopt(&base);
        assert_eq!(fs::read_to_string(app(NAME)).unwrap(), "mine");
        fs::remove_dir_all(&base).unwrap();
    }
}
