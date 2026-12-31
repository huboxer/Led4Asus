//! Asks once, then removes Led4Asus from this PC. `--yes` doesn't ask or report.
// The name people see.
#![allow(non_snake_case)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use aura::device::{self, Transport};
    use aura::uninstall;

    let quiet = std::env::args().any(|a| a == "--yes");
    let question = "Remove Led4Asus from this PC?\n\n\
                    This deletes the programs, your settings and saved colours, and the startup \
                    entry. It can't be undone.\n\n\
                    Your lights go back to the last built-in effect.";
    if !quiet && !dialog::ask(question) {
        return;
    }
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let Some(folder) = program.parent() else {
        return;
    };
    let open = || -> anyhow::Result<Box<dyn Transport>> { Ok(Box::new(device::open()?)) };
    match uninstall::run(folder, open) {
        Ok(left) => {
            if !quiet {
                if left.is_empty() {
                    dialog::tell("Led4Asus has been removed. Thank you for trying it.");
                } else {
                    let left: Vec<_> = left.iter().map(|p| p.display().to_string()).collect();
                    dialog::tell(&format!(
                        "Led4Asus has been removed, except for these. Windows is still using \
                         them, so delete them yourself after a restart:\n\n{}",
                        left.join("\n")
                    ));
                }
            }
            remove_self(&program, uninstall::is_own_folder(folder).then_some(folder));
        }
        Err(error) => {
            if !quiet {
                dialog::tell(&format!("Nothing was deleted yet.\n\n{error:#}"));
            }
            std::process::exit(1);
        }
    }
}

/// A running program can't delete its own file, so a hidden command does it right after.
#[cfg(windows)]
fn remove_self(program: &std::path::Path, folder: Option<&std::path::Path>) {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Some(windows) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
        return;
    };
    let system = windows.join("System32");
    // The paths are passed as variables, so no character in them can be read as a command.
    // Waiting comes first each time, and `rmdir` leaves a folder that isn't empty alone.
    let folder_step = if folder.is_some() {
        "rmdir \"%LED4ASUS_FOLDER%\" 2>nul & "
    } else {
        ""
    };
    let script = format!(
        "/d /s /c \"for /l %i in (1,1,20) do @(\"%LED4ASUS_PING%\" -n 2 127.0.0.1 >nul & \
         del /f /q \"%LED4ASUS_PROGRAM%\" 2>nul & \
         if not exist \"%LED4ASUS_PROGRAM%\" ({folder_step}exit))\""
    );
    let mut command = std::process::Command::new(system.join("cmd.exe"));
    command
        .raw_arg(script)
        .env("LED4ASUS_PING", system.join("ping.exe"))
        .env("LED4ASUS_PROGRAM", program)
        // A program running in a folder keeps it from being deleted.
        .current_dir(&system)
        .creation_flags(CREATE_NO_WINDOW);
    if let Some(folder) = folder {
        command.env("LED4ASUS_FOLDER", folder);
    }
    let _ = command.spawn();
}

#[cfg(windows)]
mod dialog {
    use std::ptr::null_mut;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO,
        MessageBoxW,
    };

    fn show(text: &str, style: u32) -> i32 {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (text, title) = (wide(text), wide("Remove Led4Asus"));
        // SAFETY: both strings are null-terminated and outlive the call.
        unsafe {
            MessageBoxW(
                null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                style | MB_SETFOREGROUND,
            )
        }
    }

    pub fn ask(text: &str) -> bool {
        show(text, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES
    }

    pub fn tell(text: &str) {
        show(text, MB_ICONINFORMATION);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Led4Asus is for Windows, so there is nothing to remove here.");
}
