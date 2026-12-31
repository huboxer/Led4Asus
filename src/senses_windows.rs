//! Reads the sound and the screen on Windows. Both are polled once per frame by the thread
//! that draws the lights, so they need no threads of their own.

use std::slice;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_SINGLETHREADED,
    D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_ROTATE90, DXGI_MODE_ROTATION_ROTATE180,
    DXGI_MODE_ROTATION_ROTATE270, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_ERROR_WAS_STILL_DRAWING,
    DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication,
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eMultimedia, eRender,
};
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::core::Interface;

use super::{Screen, Sound, screen};
use crate::display::Display;
use crate::screen::LINES;
use crate::sound::Analyzer;

/// Undone when dropped. Has to outlive everything opened after it.
struct Com;

impl Com {
    fn enter() -> Result<Self> {
        // SAFETY: matched by the call in `drop`, on the same thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: `enter` succeeded on this thread.
        unsafe { CoUninitialize() };
    }
}

/// Memory that Windows gave us to free.
struct Given<T>(*mut T);

impl<T> Drop for Given<T> {
    fn drop(&mut self) {
        // SAFETY: allocated by COM for the caller, and freed only here.
        unsafe { CoTaskMemFree(Some(self.0.cast_const().cast())) };
    }
}

/// How samples are laid out in memory.
#[derive(Clone, Copy)]
struct Format {
    float: bool,
    /// Bytes per sample
    width: usize,
    /// Bytes per moment, for all channels together
    stride: usize,
    rate: u32,
}

impl Format {
    /// # Safety
    /// `ptr` must point to a format as `GetMixFormat` returns it.
    unsafe fn read(ptr: *const WAVEFORMATEX) -> Result<Self> {
        // SAFETY: promised by the caller. The struct is packed, so it is copied out.
        let f = unsafe { ptr.read_unaligned() };
        let float = match u32::from(f.wFormatTag) {
            WAVE_FORMAT_PCM => false,
            WAVE_FORMAT_IEEE_FLOAT => true,
            WAVE_FORMAT_EXTENSIBLE if f.cbSize >= 22 => {
                // SAFETY: the tag and size say that the longer struct is there.
                let long = unsafe { ptr.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() };
                let kind = long.SubFormat;
                kind == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
            }
            _ => bail!("unknown sound format"),
        };
        let format = Self {
            float,
            width: usize::from(f.wBitsPerSample / 8),
            stride: f.nBlockAlign.into(),
            rate: f.nSamplesPerSec,
        };
        let known = if float {
            format.width == 4
        } else {
            (2..=4).contains(&format.width)
        };
        ensure!(
            known && format.stride >= format.width && (8000..=384_000).contains(&format.rate),
            "unknown sound format"
        );
        Ok(format)
    }

    fn sample(&self, bytes: &[u8]) -> f32 {
        match *bytes {
            [a, b] => f32::from(i16::from_le_bytes([a, b])) / 32_768.0,
            [a, b, c] => i32::from_le_bytes([0, a, b, c]) as f32 / 2_147_483_648.0,
            [a, b, c, d] if self.float => f32::from_le_bytes([a, b, c, d]),
            [a, b, c, d] => i32::from_le_bytes([a, b, c, d]) as f32 / 2_147_483_648.0,
            _ => 0.0,
        }
    }
}

/// An open recording keeps the PC from going to sleep, so it stops after this many seconds
/// of silence. The volume meter shows when to start again.
const QUIET: f64 = 20.0;
const DEVICE_CHECK: Duration = Duration::from_secs(2);
/// How often to look at the volume meter while the recording is stopped.
const METER_CHECK: Duration = Duration::from_millis(100);

/// Listens to what the PC plays. Never to a microphone.
pub struct Ears {
    reader: IAudioCaptureClient,
    client: IAudioClient,
    meter: IAudioMeterInformation,
    devices: IMMDeviceEnumerator,
    device: Vec<u16>,
    checked: Instant,
    metered: Instant,
    format: Format,
    analyzer: Analyzer,
    running: bool,
    _com: Com,
}

fn speakers(devices: &IMMDeviceEnumerator) -> Result<(IMMDevice, Vec<u16>)> {
    // SAFETY: plain COM calls. The name is copied before it is freed.
    unsafe {
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let name = device.GetId()?;
        let _free = Given(name.0);
        let name = name.as_wide().to_vec();
        Ok((device, name))
    }
}

impl Ears {
    pub fn open() -> Result<Self> {
        let com = Com::enter()?;
        // SAFETY: plain COM calls, with a format that lives until after `Initialize`.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let (device, name) = speakers(&devices)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let mix = Given(client.GetMixFormat()?);
            ensure!(!mix.0.is_null(), "no sound format");
            let format = Format::read(mix.0)?;
            // Half a second of room, in case a frame comes late.
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                5_000_000,
                0,
                mix.0,
                None,
            )?;
            let reader = client.GetService()?;
            let meter = device.Activate(CLSCTX_ALL, None)?;
            client.Start()?;
            Ok(Self {
                reader,
                client,
                meter,
                devices,
                device: name,
                checked: Instant::now(),
                metered: Instant::now(),
                format,
                analyzer: Analyzer::new(format.rate),
                running: true,
                _com: com,
            })
        }
    }

    pub fn read(&mut self, dt: f64, _time: f64) -> Result<Sound> {
        if self.checked.elapsed() > DEVICE_CHECK {
            self.checked = Instant::now();
            // The user switched from speakers to headphones, for example.
            ensure!(speakers(&self.devices)?.1 == self.device, "other speakers");
        }
        // SAFETY: plain COM calls on a client that this value keeps open.
        unsafe {
            if self.running && self.analyzer.quiet() > QUIET {
                self.client.Stop()?;
                self.client.Reset()?;
                self.running = false;
            } else if !self.running && self.metered.elapsed() > METER_CHECK {
                self.metered = Instant::now();
                if self.meter.GetPeakValue()? > crate::sound::AUDIBLE as f32 {
                    self.client.Start()?;
                    self.running = true;
                    self.analyzer = Analyzer::new(self.format.rate);
                }
            }
        }
        if self.running {
            self.drain()?;
        }
        Ok(self.analyzer.next(dt))
    }

    /// Takes in everything that was played since the last frame.
    fn drain(&mut self) -> Result<()> {
        // SAFETY: the buffer belongs to us from `GetBuffer` until `ReleaseBuffer`, and holds
        // `frames` blocks of `stride` bytes.
        unsafe {
            while self.reader.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.reader
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if silent || data.is_null() {
                    self.analyzer.hear_nothing(frames as usize);
                } else {
                    let Format { width, stride, .. } = self.format;
                    let bytes = slice::from_raw_parts(data, frames as usize * stride);
                    for block in bytes.chunks_exact(stride) {
                        let channels = block.chunks_exact(width);
                        let count = channels.len().min(2);
                        let sum: f32 = channels.take(2).map(|s| self.format.sample(s)).sum();
                        self.analyzer.hear(sum / count as f32);
                    }
                }
                self.reader.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        // SAFETY: stopping a stopped client does nothing.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Looking more often than this costs more and can't be seen in the lights, because they fade
/// from one picture to the next.
const LOOK: Duration = Duration::from_millis(66);
/// How long to wait for a new picture after giving the last one back. Until then Windows has
/// to keep a copy up to date for us, so a moment here saves work. It must stay far below the
/// time of one frame.
const HANDOVER_MS: u32 = 6;

/// Watches one screen. It only copies a few thin lines of the picture, about 200 kB, and
/// never the whole picture.
///
/// Windows copies every new picture of the desktop for us, unless we hold on to the last one.
/// So a picture is kept until just before the next one is due.
pub struct Eyes {
    /// A picture is ours at the moment
    held: bool,
    screen: IDXGIOutputDuplication,
    context: ID3D11DeviceContext,
    lines: ID3D11Texture2D,
    size: (u32, u32),
    /// Quarter turns of the screen
    turned: u8,
    /// `lines` was filled, but not read yet
    waiting: bool,
    /// A picture that isn't black has been read. The first one often is.
    started: bool,
    looked: Instant,
}

/// Match the Windows device name across all graphics cards, regardless of enumeration order.
fn screen_output(display: Display) -> Result<(IDXGIAdapter1, IDXGIOutput1)> {
    // SAFETY: plain COM calls. Both loops end when Windows runs out of items.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for card in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(card) else {
                break;
            };
            for index in 0.. {
                let Ok(output) = adapter.EnumOutputs(index) else {
                    break;
                };
                let Ok(desc) = output.GetDesc() else { continue };
                if desc.AttachedToDesktop.as_bool() && desc.DeviceName == display.name {
                    return Ok((adapter, output.cast()?));
                }
            }
        }
    }
    bail!("display unavailable")
}

impl Eyes {
    pub fn open(display: Display) -> Result<Self> {
        let (adapter, output) = screen_output(display)?;
        // SAFETY: plain COM calls, with descriptions that live as long as each call.
        unsafe {
            let (mut device, mut context) = (None::<ID3D11Device>, None);
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                // Only this thread ever uses it, which saves some locking.
                D3D11_CREATE_DEVICE_SINGLETHREADED,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.context("no graphics device")?;
            let screen = output.DuplicateOutput(&device)?;
            let desc = screen.GetDesc();
            let (width, height) = (desc.ModeDesc.Width, desc.ModeDesc.Height);
            // The picture itself isn't turned along with the screen.
            let (turned, sideways) = match desc.Rotation {
                DXGI_MODE_ROTATION_ROTATE90 => (1, true),
                DXGI_MODE_ROTATION_ROTATE180 => (2, false),
                DXGI_MODE_ROTATION_ROTATE270 => (3, true),
                _ => (0, false),
            };
            let size = if sideways {
                (height, width)
            } else {
                (width, height)
            };
            ensure!(size.0 > 0 && size.1 > 0, "no picture");
            let desc = D3D11_TEXTURE2D_DESC {
                Width: size.0,
                Height: LINES,
                MipLevels: 1,
                ArraySize: 1,
                // What duplication always delivers, whatever the screen itself uses.
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut lines = None;
            device.CreateTexture2D(&desc, None, Some(&mut lines))?;
            Ok(Self {
                held: false,
                screen,
                context: context.context("no graphics context")?,
                lines: lines.context("no texture")?,
                size,
                turned,
                waiting: false,
                started: false,
                looked: Instant::now() - LOOK,
            })
        }
    }

    /// The new colours, or `None` while nothing on the screen has changed.
    pub fn read(&mut self, _time: f64) -> Result<Option<Screen>> {
        if self.waiting {
            return self.collect();
        }
        if self.looked.elapsed() >= LOOK {
            self.look()?;
        }
        Ok(None)
    }

    /// Copies the lines, if there is a new picture. They are picked up with the next frame, so
    /// that nothing waits for the graphics card while something else keeps it busy.
    fn look(&mut self) -> Result<()> {
        // SAFETY: plain COM calls. A picture is only used while it is held, and `look` isn't
        // called again before the copy from it has finished.
        unsafe {
            let mut patience = 0;
            if self.held {
                self.held = false;
                self.screen.ReleaseFrame()?;
                patience = HANDOVER_MS;
            }
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut frame = None;
            match self
                .screen
                .AcquireNextFrame(patience, &mut info, &mut frame)
            {
                // Nothing new. This asks again with the next frame of the lights.
                Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(()),
                result => result?,
            }
            self.held = true;
            self.looked = Instant::now();
            // Zero when only the mouse moved.
            if info.LastPresentTime == 0 && self.started {
                return Ok(());
            }
            let picture: ID3D11Texture2D = frame.context("no picture")?.cast()?;
            let (width, height) = self.size;
            for (row, line) in (0..).zip(screen::lines(height)) {
                let part = D3D11_BOX {
                    left: 0,
                    top: line,
                    front: 0,
                    right: width,
                    bottom: line + 1,
                    back: 1,
                };
                let part = Some(&raw const part);
                self.context
                    .CopySubresourceRegion(&self.lines, 0, 0, row, 0, &picture, 0, part);
            }
            self.context.Flush();
            self.waiting = true;
        }
        Ok(())
    }

    fn collect(&mut self) -> Result<Option<Screen>> {
        let (width, height) = (self.size.0 as usize, LINES as usize);
        // SAFETY: once mapped, there are `height` rows of `RowPitch` bytes, until it is
        // unmapped.
        unsafe {
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            let flags = D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32;
            match self
                .context
                .Map(&self.lines, 0, D3D11_MAP_READ, flags, Some(&mut map))
            {
                Err(error) if error.code() == DXGI_ERROR_WAS_STILL_DRAWING => return Ok(None),
                result => result?,
            }
            let row = map.RowPitch as usize;
            // The last row doesn't have to be padded.
            let bytes =
                slice::from_raw_parts(map.pData.cast::<u8>(), row * (height - 1) + width * 4);
            let screen = screen::turned_columns(bytes, width, height, row, self.turned);
            self.context.Unmap(&self.lines, 0);
            self.waiting = false;
            self.started |= screen != screen::DARK;
            Ok(Some(screen))
        }
    }
}

impl Drop for Eyes {
    fn drop(&mut self) {
        if self.held {
            // SAFETY: a picture is held. After an error there is nothing left to release.
            let _ = unsafe { self.screen.ReleaseFrame() };
        }
    }
}
