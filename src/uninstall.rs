//! Removes everything that Led4Asus has put on a PC, and nothing else.
//!
//! People unpack the app wherever they like, perhaps straight into Downloads. So this only
//! deletes files it knows, and a folder only once it is empty.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::background;
use crate::device::Transport;
use crate::worker;

/// The programs, except the one that removes them. It has to be last.
const PROGRAMS: [&str; 3] = ["Led4Asus.exe", "Led4Asus-live.exe", "Led4Asus-cli.exe"];
const UNINSTALLER: &str = if cfg!(windows) {
    "Led4Asus-uninstall.exe"
} else {
    "Led4Asus-uninstall"
};

/// The uninstaller next to this program, if it is there.
pub fn program() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(UNINSTALLER);
    path.is_file().then_some(path)
}

/// Other files from the download, with something that shows they are ours.
const PAPERS: [(&str, &str); 4] = [
    ("README.txt", "Led4Asus"),
    ("LICENSE.md", "huboxer/Led4Asus"),
    ("licenses/dm-sans-license.txt", "DM Sans"),
    ("licenses/newsreader-license.txt", "Newsreader"),
];

/// Every name the app has kept settings under.
const SETTINGS: [&str; 4] = ["Led4Asus", "Led4Asus demo", "LedControl", "LedControl demo"];

/// Ends the app, gives the lights back to the motherboard and removes everything except the
/// running program. Returns what couldn't be deleted.
pub fn run(folder: &Path, open: impl Fn() -> Result<Box<dyn Transport>>) -> Result<Vec<PathBuf>> {
    // Closing saves the settings and may start the background program, so it goes first.
    if !background::close_window() {
        bail!("Led4Asus is still open. Close it and try again.");
    }
    // Before they are deleted. There are none unless the background program was in use.
    let plan = background::load().ok();
    background::stop();
    if let Some(plan) = plan {
        let settings = plan.lights()();
        // The lights would stay on the last frame. Without a controller there is nothing to
        // give back, so an error doesn't matter.
        let _ = worker::give_back(open, settings);
    }
    background::forget_startup()?;
    let mut left = remove_settings(&background::settings_base()?);
    left.extend(remove_programs(folder));
    Ok(left)
}

/// Whether a folder can go once it is empty. Not if someone unpacked into, say, Downloads.
pub fn is_own_folder(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| {
        name.to_string_lossy()
            .to_lowercase()
            .starts_with("led4asus")
    })
}

fn remove_settings(base: &Path) -> Vec<PathBuf> {
    let mut left = Vec::new();
    for name in SETTINGS {
        let folder = base.join(name);
        for file in ["background.ron", "background.new"] {
            remove(&folder.join(file), &mut left);
        }
        // Only the window's own settings are in here.
        let data = folder.join("data");
        if data.is_dir() && fs::remove_dir_all(&data).is_err() {
            left.push(data);
        }
        let _ = fs::remove_dir(&folder);
    }
    left
}

fn remove_programs(folder: &Path) -> Vec<PathBuf> {
    let mut left = Vec::new();
    for name in PROGRAMS {
        remove(&folder.join(name), &mut left);
    }
    for (name, sign) in PAPERS {
        let path = folder.join(name);
        if fs::read_to_string(&path).is_ok_and(|text| text.contains(sign)) {
            remove(&path, &mut left);
        }
    }
    // Fails if anything else is in there, which is right.
    let _ = fs::remove_dir(folder.join("licenses"));
    left
}

/// Windows can keep a program's file busy for a moment after it ends.
fn remove(path: &Path, left: &mut Vec<PathBuf>) {
    for _ in 0..15 {
        if !path.exists() || fs::remove_file(path).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    left.push(path.to_owned());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        fs::create_dir_all(folder.join("licenses")).unwrap();
        folder
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_download_leaves_only_the_uninstaller() {
        let folder = folder("led4asus-all");
        for name in PROGRAMS.iter().chain([&UNINSTALLER]) {
            fs::write(folder.join(name), "program").unwrap();
        }
        fs::write(folder.join("README.txt"), "Led4Asus 1.0").unwrap();
        // The real ones, so that this fails if their text changes.
        for (from, to) in [
            ("LICENSE.md", "LICENSE.md"),
            (
                "assets/fonts/dm-sans-license.txt",
                "licenses/dm-sans-license.txt",
            ),
            (
                "assets/fonts/newsreader-license.txt",
                "licenses/newsreader-license.txt",
            ),
        ] {
            let from = Path::new(env!("CARGO_MANIFEST_DIR")).join(from);
            fs::copy(from, folder.join(to)).unwrap();
        }
        assert_eq!(remove_programs(&folder), Vec::<PathBuf>::new());
        assert_eq!(names(&folder), [UNINSTALLER]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn other_peoples_files_stay() {
        let folder = folder("my-downloads");
        fs::write(folder.join("README.txt"), "How to bake bread").unwrap();
        fs::write(folder.join("LICENSE.md"), "MIT").unwrap();
        fs::write(folder.join("photo.jpg"), "me").unwrap();
        fs::write(folder.join("licenses/other.txt"), "theirs").unwrap();
        fs::write(folder.join("Led4Asus.exe"), "program").unwrap();
        assert_eq!(remove_programs(&folder), Vec::<PathBuf>::new());
        assert_eq!(
            names(&folder),
            ["LICENSE.md", "README.txt", "licenses", "photo.jpg"]
        );
        assert!(folder.join("licenses/other.txt").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn settings_go_but_unknown_files_beside_them_stay() {
        let base = folder("led4asus-settings");
        for name in SETTINGS {
            fs::create_dir_all(base.join(name).join("data")).unwrap();
            fs::write(base.join(name).join("data/app.ron"), "mine").unwrap();
            fs::write(base.join(name).join("background.ron"), "mine").unwrap();
        }
        fs::write(base.join("LedControl/notes.txt"), "keep").unwrap();
        assert_eq!(remove_settings(&base), Vec::<PathBuf>::new());
        assert_eq!(names(&base), ["LedControl", "licenses"]);
        assert_eq!(names(&base.join("LedControl")), ["notes.txt"]);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn only_folders_named_after_the_app_are_removed() {
        for (folder, own) in [
            ("/home/me/Led4Asus", true),
            ("/home/me/Led4Asus-0.6.1-windows", true),
            ("/home/me/Downloads", false),
            ("/", false),
        ] {
            assert_eq!(is_own_folder(Path::new(folder)), own, "{folder}");
        }
    }
}
