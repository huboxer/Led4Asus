//! Details of the motherboard to send along when its lights don't work.

use crate::device;
use crate::wiring::Wiring;
use crate::worker::Info;

/// The motherboard's model, such as "TUF GAMING B550M-PLUS".
pub fn board_name() -> Option<String> {
    let name = os::board_name()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Holds nothing about the person or their files, so it is safe to post.
pub fn details(info: Option<&Info>, wiring: &Wiring, problem: Option<&str>) -> String {
    let mut lines = vec![
        format!("Led4Asus {}", env!("CARGO_PKG_VERSION")),
        format!(
            "Motherboard: {}",
            board_name().as_deref().unwrap_or("unknown")
        ),
    ];
    match info {
        Some(info) => {
            let id = info
                .product
                .map_or("unknown".into(), |p| format!("{p:04X}"));
            let l = &info.layout;
            lines.push(format!("Controller: {id}, firmware {}", info.firmware));
            lines.push(format!(
                "Lights: {} onboard, {} RGB headers, {} ARGB headers",
                l.onboard_leds, l.rgb_headers, l.argb_headers
            ));
            lines.push("Configuration:".into());
            for row in info.config.chunks(12) {
                let row: Vec<_> = row.iter().map(|b| format!("{b:02X}")).collect();
                lines.push(format!("  {}", row.join(" ")));
            }
        }
        None => {
            lines.push("Controller: not found".into());
            lines.push("Other ASUS USB devices:".into());
            lines.extend(device::asus_devices().iter().map(|d| format!("  {d}")));
        }
    }
    lines.push(format!("Light check: {wiring:?}"));
    lines.extend(problem.map(|p| format!("Problem: {p}")));
    lines.join("\n")
}

#[cfg(windows)]
mod os {
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

    pub fn board_name() -> Option<String> {
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
        let key = wide(r"HARDWARE\DESCRIPTION\System\BIOS");
        let value = wide("BaseBoardProduct");
        let mut text = [0u16; 128];
        let mut bytes = size_of_val(&text) as u32;
        // SAFETY: the strings are null-terminated, and `bytes` is the size of `text`.
        let error = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                text.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        let end = text.iter().position(|c| *c == 0)?;
        (error == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..end]))
    }
}

#[cfg(not(windows))]
mod os {
    pub fn board_name() -> Option<String> {
        std::fs::read_to_string("/sys/class/dmi/id/board_name").ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{Controller, Simulated};

    #[test]
    fn details_name_the_controller_and_the_problem() {
        let info = Controller::connect(Simulated::default()).unwrap().info();
        let text = details(Some(&info), &Wiring::default(), Some("no light"));
        for part in ["firmware SIMULATED", "3 onboard", "1E 9F 01", "no light"] {
            assert!(text.contains(part), "{part} missing in\n{text}");
        }
        assert!(details(None, &Wiring::default(), None).contains("not found"));
    }
}
