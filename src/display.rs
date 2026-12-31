//! Connected desktop displays. The picker and the lighting thread use the same
//! identifiers, but only the lighting thread opens a capture session.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub id: u64,
    pub number: u32,
    pub main: bool,
    /// Desktop bounds, including negative positions to the left or above.
    pub area: [i32; 4],
    #[cfg(windows)]
    pub(crate) name: [u16; 32],
}

impl Display {
    pub fn label(&self) -> String {
        let [left, top, right, bottom] = self.area;
        let main = if self.main { "  ·  Main" } else { "" };
        format!(
            "Display {}  ·  {} x {}{main}",
            self.number,
            right - left,
            bottom - top
        )
    }
}

/// Refresh only while Screen colours is in use, never for every frame.
#[derive(Default)]
pub struct Displays {
    list: Vec<Display>,
    checked: Option<Instant>,
}

impl Displays {
    pub fn connected(&mut self) -> &[Display] {
        if self
            .checked
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(2))
        {
            self.list = connected();
            self.list.sort_by_key(|d| d.number);
            self.checked = Some(Instant::now());
        }
        &self.list
    }

    /// An explicit choice must never silently start reading a different screen.
    pub fn selected(&mut self, choice: Option<u64>) -> Option<Display> {
        self.connected()
            .iter()
            .find(|d| choice.map_or(d.main, |id| id == d.id))
            .copied()
    }
}

#[cfg(windows)]
fn connected() -> Vec<Display> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR,
        MONITORINFOEXW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY,
    };

    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: MONITORINFOEXW begins with MONITORINFO and has its extended size set.
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) } == 0 {
            return 1;
        }
        // SAFETY: enumeration is synchronous. The caller owns this list throughout.
        let list = unsafe { &mut *(data as *mut Vec<Display>) };
        let name = info.szDevice;
        let number = String::from_utf16_lossy(&name)
            .trim_end_matches('\0')
            .trim_start_matches(r"\\.\DISPLAY")
            .parse()
            .unwrap_or(list.len() as u32 + 1);
        let mut device = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // The interface path survives changes to the desktop order. Some virtual
        // displays only have a GDI name. Save a stable FNV-1a key, not the path.
        // SAFETY: Windows supplied the terminated name and the buffer has its size set.
        let found = unsafe {
            EnumDisplayDevicesW(name.as_ptr(), 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME)
        };
        let key: &[u16] = if found != 0 && device.DeviceID[0] != 0 {
            &device.DeviceID
        } else {
            &name
        };
        let id = key
            .iter()
            .take_while(|&&c| c != 0)
            .flat_map(|c| c.to_le_bytes())
            .fold(0xcbf29ce484222325_u64, |h, byte| {
                (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        let r = info.monitorInfo.rcMonitor;
        list.push(Display {
            id,
            number,
            name,
            main: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            area: [r.left, r.top, r.right, r.bottom],
        });
        1
    }

    let mut list = Vec::<Display>::new();
    // SAFETY: collect only borrows list inside the synchronous call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            (&raw mut list) as LPARAM,
        )
    };
    list
}

#[cfg(not(windows))]
fn connected() -> Vec<Display> {
    // Two different demo pictures make the choice visible without Windows.
    vec![
        Display {
            id: 1,
            number: 1,
            main: true,
            area: [0, 0, 1920, 1080],
        },
        Display {
            id: 2,
            number: 2,
            main: false,
            area: [-1440, 0, 0, 2560],
        },
    ]
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn only_automatic_selection_moves_with_the_main_display() {
        let mut displays = Displays::default();
        let first = displays.selected(None).unwrap();
        let second = displays.selected(Some(2)).unwrap();
        assert_ne!(first, second);
        assert!(second.label().contains("1440 x 2560"));
        displays.list.reverse();
        for d in &mut displays.list {
            d.main = !d.main;
        }
        assert_eq!(displays.selected(None).unwrap().id, second.id);
        assert_eq!(displays.selected(Some(first.id)).unwrap().id, first.id);
        displays.list.pop();
        assert_eq!(displays.selected(Some(first.id)), None);
    }
}
