//! Talks to the Aura controller over HID.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use hidapi::{HidApi, HidDevice};

use crate::protocol::{self as p, Config, Layout, Packet};
use crate::worker::Info;

const VID: u16 = 0x0B05;
/// On the B550M-PLUS
const TESTED_PID: u16 = 0x1939;
/// The controllers that OpenRGB lists for motherboards. They speak the same language.
const PIDS: [u16; 5] = [TESTED_PID, 0x18F3, 0x19AF, 0x1AA6, 0x1BED];
/// Vendor-defined usage page of the control interface.
const USAGE_PAGE: u16 = 0xFF72;
const REPLY_TIMEOUT: Duration = Duration::from_millis(500);
/// The controller can miss messages sent back to back.
const WRITE_GAP: Duration = Duration::from_millis(20);
/// It needs longer to switch its headers over.
const SWITCH_GAP: Duration = Duration::from_millis(150);

/// Moves raw messages, so the logic below can be tested without hardware.
pub trait Transport {
    fn write(&mut self, packet: &Packet) -> Result<()>;
    /// Returns `None` if nothing arrives in time.
    fn read(&mut self, timeout: Duration) -> Result<Option<Packet>>;
    /// USB product number, if there is one
    fn product(&self) -> Option<u16> {
        None
    }
}

impl Transport for HidDevice {
    fn write(&mut self, packet: &Packet) -> Result<()> {
        HidDevice::write(self, packet).context("could not send to the LED controller")?;
        Ok(())
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        let mut buf = [0; p::PACKET_LEN];
        let n = self
            .read_timeout(&mut buf, timeout.as_millis() as i32)
            .context("could not read from the LED controller")?;
        Ok((n > 0).then_some(buf))
    }

    fn product(&self) -> Option<u16> {
        Some(self.get_device_info().ok()?.product_id())
    }
}

impl Transport for Box<dyn Transport> {
    fn write(&mut self, packet: &Packet) -> Result<()> {
        (**self).write(packet)
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        (**self).read(timeout)
    }

    fn product(&self) -> Option<u16> {
        (**self).product()
    }
}

pub fn open() -> Result<HidDevice> {
    let api = HidApi::new().context("could not start HID access")?;
    let found: Vec<_> = api
        .device_list()
        .filter(|d| d.vendor_id() == VID && PIDS.contains(&d.product_id()))
        .collect();
    let Some(info) = found
        .iter()
        .find(|d| d.usage_page() == USAGE_PAGE)
        // Others can have a second interface that isn't for the lights.
        .or(found.iter().find(|d| d.product_id() == TESTED_PID))
    else {
        bail!("no ASUS Aura LED controller found on this PC");
    };
    info.open_device(&api).context(
        "found the LED controller but could not open it; close Armoury Crate and try again",
    )
}

/// ASUS devices on USB, to find out about controllers that aren't supported yet.
pub fn asus_devices() -> Vec<String> {
    let Ok(api) = HidApi::new() else {
        return Vec::new();
    };
    let describe = |d: &hidapi::DeviceInfo| {
        let name = d.product_string().unwrap_or("unnamed");
        format!("{:04X} page {:04X} {name}", d.product_id(), d.usage_page())
    };
    let asus = api.device_list().filter(|d| d.vendor_id() == VID);
    asus.map(describe).collect()
}

pub struct Controller<T> {
    transport: T,
    pub firmware: String,
    pub config: Config,
    pub layout: Layout,
}

impl<T: Transport> Controller<T> {
    /// Reads the controller's description. Doesn't change the LEDs.
    pub fn connect(mut transport: T) -> Result<Self> {
        let t = &mut transport;
        let firmware = ask(t, p::request_firmware(), p::REPLY_FIRMWARE)?
            .map(|r| p::parse_firmware(&r))
            .context("the LED controller did not report its firmware")?;
        let config = ask(t, p::request_config(), p::REPLY_CONFIG)?
            .map(|r| p::parse_config(&r))
            .context("the LED controller did not report its configuration")?;
        let layout = Layout::decode(&config, &firmware).map_err(anyhow::Error::msg)?;
        Ok(Self {
            transport,
            firmware,
            config,
            layout,
        })
    }

    pub fn info(&self) -> Info {
        Info {
            product: self.transport.product(),
            firmware: self.firmware.clone(),
            config: self.config,
            layout: self.layout.clone(),
        }
    }

    pub fn send(&mut self, packets: &[Packet]) -> Result<()> {
        packets.iter().try_for_each(|p| {
            self.transport.write(p)?;
            std::thread::sleep(if p[1] == p::FIRST_GENERATION {
                SWITCH_GAP
            } else {
                WRITE_GAP
            });
            Ok(())
        })
    }

    /// Sends without pauses. Meant for animation frames, where a lost one doesn't matter.
    pub fn stream(&mut self, packets: &[Packet]) -> Result<()> {
        packets.iter().try_for_each(|p| self.transport.write(p))
    }
}

/// Sends `request` and waits for a reply of type `kind`, ignoring anything else.
fn ask(t: &mut impl Transport, request: Packet, kind: u8) -> Result<Option<Packet>> {
    // Drop replies left over from earlier requests, possibly another program's.
    for _ in 0..64 {
        if t.read(Duration::from_millis(5))?.is_none() {
            break;
        }
    }
    t.write(&request)?;
    let deadline = Instant::now() + REPLY_TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        match t.read(left)? {
            Some(r) if r[0] == p::REPORT_ID && r[1] == kind => return Ok(Some(r)),
            Some(_) => continue,
            None => return Ok(None),
        }
    }
}

/// Stands in for the controller in the demo and the tests, and records what it is sent.
#[derive(Default)]
pub struct Simulated {
    replies: VecDeque<Packet>,
    sent: Arc<Mutex<Vec<Packet>>>,
    extra_headers: u8,
}

impl Simulated {
    /// Appends every message to `sent`.
    pub fn recording(sent: Arc<Mutex<Vec<Packet>>>) -> Self {
        Self {
            sent,
            ..Default::default()
        }
    }

    /// Adds a second addressable header, like many larger boards have.
    pub fn with_second_header(self) -> Self {
        Self {
            extra_headers: 1,
            ..self
        }
    }
}

impl Transport for Simulated {
    fn write(&mut self, packet: &Packet) -> Result<()> {
        self.sent.lock().unwrap().push(*packet);
        let mut reply = [0; p::PACKET_LEN];
        reply[0] = p::REPORT_ID;
        if *packet == p::request_firmware() {
            reply[1] = p::REPLY_FIRMWARE;
            reply[2..11].copy_from_slice(b"SIMULATED");
        } else if *packet == p::request_config() {
            reply[1] = p::REPLY_CONFIG;
            reply[4..64].copy_from_slice(&p::SAMPLE_CONFIG);
            reply[4 + 2] += self.extra_headers;
        } else {
            return Ok(());
        }
        self.replies.push_back(reply);
        Ok(())
    }

    fn read(&mut self, _: Duration) -> Result<Option<Packet>> {
        Ok(self.replies.pop_front())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connecting_ignores_stale_replies_and_only_sends_queries() {
        let mut stale = [0; p::PACKET_LEN];
        stale[..3].copy_from_slice(&[p::REPORT_ID, p::REPLY_FIRMWARE, b'X']);
        let device = Simulated {
            replies: [stale].into(),
            ..Default::default()
        };
        let sent = device.sent.clone();

        let c = Controller::connect(device).unwrap();
        assert_eq!(c.firmware, "SIMULATED");
        assert_eq!(c.config, p::SAMPLE_CONFIG);
        // `info` relies on connecting being harmless: no effect, colour or save messages.
        assert_eq!(
            *sent.lock().unwrap(),
            [p::request_firmware(), p::request_config()]
        );
    }

    #[test]
    fn silent_controller_is_an_error() {
        struct Silent;
        impl Transport for Silent {
            fn write(&mut self, _: &Packet) -> Result<()> {
                Ok(())
            }
            fn read(&mut self, _: Duration) -> Result<Option<Packet>> {
                Ok(None)
            }
        }
        assert!(Controller::connect(Silent).is_err());
    }
}
