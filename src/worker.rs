//! Talks to the controller on its own thread, because each message takes a while
//! and the window has to stay responsive.

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

use crate::automation::until_next_minute;
use crate::device::{Controller, Transport};
use crate::lighting::{MAX_HEADERS, Settings, led_levels};
use crate::pattern::Live;
use crate::protocol::{self, Config, DIRECT_BOARD, Layout, MAX_ARGB_LEDS, Packet, Rgb, ZoneKind};
use crate::senses::Senses;
use crate::usage::Reading;
use crate::wiring::Reach;

const MAX_STEP: Duration = Duration::from_millis(100);
/// A frame that hasn't changed is still sent this often, in case one got lost.
const REFRESH: Duration = Duration::from_secs(1);
/// A longer gap than this between frames means the PC was asleep.
const SLEPT: Duration = Duration::from_secs(3);
/// Longer waits than this are for trying again, not for the next frame.
const LONGEST_FRAME: Duration = Duration::from_millis(50);
const RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(30);

type Device = Box<dyn Transport>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ready(Info),
    /// With the lighting that is now stored
    Saved(Info, Settings),
    Failed(String),
}

/// What the controller says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    /// USB product number
    pub product: Option<u16>,
    pub firmware: String,
    pub config: Config,
    pub layout: Layout,
}

impl Info {
    /// Whether these lights have been seen working on a real board.
    pub fn is_tested(&self) -> bool {
        self.firmware.starts_with("AULA3-AR42")
    }
}

/// Where the running patterns are, so that another program can carry on from there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    /// For the board and the components
    phases: [f64; 2],
    /// Seconds since 1970, which every program agrees on
    at: f64,
}

impl Position {
    fn now(phases: [f64; 2]) -> Self {
        let at = SystemTime::now().duration_since(UNIX_EPOCH);
        let at = at.unwrap_or_default().as_secs_f64();
        Self { phases, at }
    }

    /// Where the patterns are by now.
    fn phases(&self, settings: &Settings) -> [f64; 2] {
        // A changed clock must not throw the patterns far off.
        let passed = (Self::now(self.phases).at - self.at).clamp(0.0, 10.0);
        let speeds = [settings.board_live.speed, settings.live.speed];
        std::array::from_fn(|i| self.phases[i] + passed * f64::from(speeds[i]) / 100.0)
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{},{},{}", self.phases[0], self.phases[1], self.at)
    }
}

impl FromStr for Position {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let numbers: Vec<f64> = text.split(',').map(str::parse).collect::<Result<_, _>>()?;
        let [board, components, at] = numbers[..] else {
            anyhow::bail!("expected three numbers");
        };
        anyhow::ensure!(numbers.iter().all(|n| n.is_finite()), "not a position");
        Ok(Self {
            phases: [board, components],
            at,
        })
    }
}

/// An empty request only connects.
#[derive(Clone, Copy, Default)]
struct Request {
    settings: Option<Settings>,
    save: bool,
}

impl Request {
    fn then(self, next: Request) -> Request {
        Request {
            settings: next.settings.or(self.settings),
            save: self.save || next.save,
        }
    }
}

pub struct Worker {
    requests: Option<Sender<Request>>,
    statuses: Receiver<Status>,
    thread: Option<JoinHandle<()>>,
    keep_lights: Arc<AtomicBool>,
    position: Arc<Mutex<Position>>,
}

/// Waits for a request until it is time to draw. Windows rounds waiting on a channel up to
/// steps of 16 ms, which makes movement uneven. Sleeping is precise, and a frame is short
/// enough for a request to wait.
fn receive(inbox: &Receiver<Request>, until: Instant) -> Result<Request, RecvTimeoutError> {
    let wait = until.saturating_duration_since(Instant::now());
    if wait > LONGEST_FRAME {
        return inbox.recv_timeout(wait);
    }
    if let Ok(request) = inbox.try_recv() {
        return Ok(request);
    }
    std::thread::sleep(wait);
    inbox.recv_timeout(Duration::ZERO)
}

impl Worker {
    /// `notify` runs after each new status.
    pub fn start(
        open: impl Fn() -> Result<Device> + Send + 'static,
        notify: impl Fn() + Send + 'static,
    ) -> Self {
        let (requests, inbox) = channel::<Request>();
        let (outbox, statuses) = channel();
        let keep_lights = Arc::new(AtomicBool::new(false));
        let keep = keep_lights.clone();
        let position = Arc::new(Mutex::new(Position::default()));
        let drawn = position.clone();
        let work = move || {
            let mut session = Session::new(open);
            session.position = drawn;
            let mut next_frame = Instant::now();
            let mut failing = false;
            loop {
                let received = if session.animating() {
                    receive(&inbox, next_frame)
                } else {
                    inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };
                let status = match received {
                    Ok(first) => {
                        // Dragging in the colour picker queues many requests; only the last
                        // matters.
                        let request = inbox.try_iter().fold(first, Request::then);
                        Some(session.handle(request))
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        let drawn = session.draw();
                        next_frame = if drawn.is_ok() {
                            session.next_frame(next_frame)
                        } else {
                            Instant::now() + RETRY
                        };
                        // Only news is worth telling, not every frame.
                        (drawn.is_err() != failing).then(|| drawn.and_then(|()| session.ready()))
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if let Some(status) = status {
                    failing = status.is_err();
                    let status = status.unwrap_or_else(|e| Status::Failed(format!("{e:#}")));
                    if outbox.send(status).is_err() {
                        break;
                    }
                    notify();
                }
            }
            if !keep.load(Ordering::Relaxed) {
                session.finish();
            }
        };
        let thread = std::thread::Builder::new()
            .name("lights".into())
            .spawn(work)
            .expect("Windows could not start a thread");
        let worker = Self {
            requests: Some(requests),
            statuses,
            thread: Some(thread),
            keep_lights,
            position,
        };
        worker.connect();
        worker
    }

    pub fn connect(&self) {
        self.request(Request::default());
    }

    pub fn show(&self, settings: Settings) {
        self.request(Request {
            settings: Some(settings),
            save: false,
        });
    }

    /// Shows the settings and stores them in the controller.
    pub fn save(&self, settings: Settings) {
        self.request(Request {
            settings: Some(settings),
            save: true,
        });
    }

    /// Processor time used for the lights alone, without the window.
    pub fn usage(&self) -> Option<Reading> {
        Reading::of(self.thread.as_ref()?)
    }

    pub fn position(&self) -> Position {
        *self.position.lock().unwrap()
    }

    pub fn latest_status(&self) -> Option<Status> {
        self.statuses.try_iter().last()
    }

    fn request(&self, request: Request) {
        if let Some(requests) = &self.requests {
            // Fails only if the thread is gone, and then there is nobody left to tell.
            let _ = requests.send(request);
        }
    }
}

impl Worker {
    /// Finishes queued changes, so closing the window right after a click still applies
    /// it. With `keep_lights` a live pattern stops where it is, for another program to
    /// take over; otherwise the controller's own effect returns.
    pub fn close(&mut self, keep_lights: bool) {
        self.keep_lights.store(keep_lights, Ordering::Relaxed);
        self.requests = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.close(false);
        }
    }
}

/// Shows what `lights` returns and draws its live patterns until `pause` returns true.
/// `lights` is asked before each frame, and `pause` sleeps for the given time. Keeps trying
/// if the controller isn't there.
///
/// With a `position`, another program may still be drawing. Once connected, `take_over`
/// tells it to stop and returns whether it was there; if so, the lights carry on without
/// being set up again.
pub fn run_live(
    open: impl Fn() -> Result<Device>,
    mut lights: impl FnMut() -> Settings,
    position: Option<Position>,
    take_over: impl FnOnce() -> bool,
    mut pause: impl FnMut(Duration) -> bool,
) {
    let mut session = Session::new(open);
    if let Some(position) = position {
        let settings = lights();
        session.wanted = Some(settings);
        // After an error the loop below starts from scratch.
        let _ = session.join(position, settings, take_over);
    }
    let mut retry = RETRY;
    let mut next = Instant::now();
    loop {
        // After sleep the controller may be back on its stored effect, so start over.
        if next.elapsed() > SLEPT {
            session.link = None;
        }
        if session.step(lights()).is_err() {
            next = Instant::now() + retry;
            retry = (retry * 2).min(MAX_RETRY);
        } else {
            retry = RETRY;
            next = if session.animating() {
                session.next_frame(next.min(Instant::now()))
            } else {
                Instant::now() + until_next_minute()
            };
        }
        if pause(next.saturating_duration_since(Instant::now())) {
            break;
        }
    }
}

/// Ends live patterns that another program drew before it stopped, so that the controller's
/// own effects show again.
pub fn give_back(open: impl Fn() -> Result<Device>, settings: Settings) -> Result<()> {
    let mut session = Session::new(&open);
    session.link = Some(Link {
        controller: Controller::connect(open()?)?,
        shown: Some(settings),
    });
    session.finish();
    Ok(())
}

struct Link {
    controller: Controller<Device>,
    shown: Option<Settings>,
}

impl Link {
    fn info(&self) -> Info {
        self.controller.info()
    }
}

struct Session<F> {
    open: F,
    link: Option<Link>,
    wanted: Option<Settings>,
    /// Positions in the running patterns, for the board and the components
    phases: [f64; 2],
    last_draw: Instant,
    /// LEDs on each header that may still be lit, so a shorter strip setting turns the
    /// rest off
    lit: [usize; MAX_HEADERS],
    /// The last frame of each zone, and when it was sent
    sent: Vec<Option<(Vec<Packet>, Instant)>>,
    /// Updated with every frame
    position: Arc<Mutex<Position>>,
    senses: Senses,
}

impl<F: Fn() -> Result<Device>> Session<F> {
    fn new(open: F) -> Self {
        Self {
            open,
            link: None,
            wanted: None,
            phases: [0.0; 2],
            last_draw: Instant::now(),
            lit: [MAX_ARGB_LEDS; MAX_HEADERS],
            sent: Vec::new(),
            position: Arc::default(),
            senses: Senses::default(),
        }
    }

    /// Connects next to a program that is drawing the same settings, and takes over.
    fn join(
        &mut self,
        position: Position,
        settings: Settings,
        take_over: impl FnOnce() -> bool,
    ) -> Result<()> {
        let controller = Controller::connect((self.open)()?)?;
        let shown = take_over().then_some(settings);
        self.link = Some(Link { controller, shown });
        self.phases = position.phases(&settings);
        self.attempt(false)?;
        self.last_draw = Instant::now();
        Ok(())
    }

    fn handle(&mut self, request: Request) -> Result<Status> {
        self.wanted = request.settings.or(self.wanted);
        let had_link = self.link.is_some();
        match self.attempt(request.save) {
            // The old handle can die when the PC sleeps, so try once with a new one.
            Err(_) if had_link => self.attempt(request.save),
            result => result,
        }
    }

    /// Shows `settings` if they aren't showing yet, and draws a frame if they are live.
    fn step(&mut self, settings: Settings) -> Result<()> {
        if self.wanted != Some(settings) || (self.link.is_none() && !settings.is_live()) {
            self.handle(Request {
                settings: Some(settings),
                save: false,
            })?;
        }
        if settings.is_live() {
            self.draw()
        } else {
            Ok(())
        }
    }

    fn attempt(&mut self, save: bool) -> Result<Status> {
        // Taken out so that an error drops the link.
        let mut link = match self.link.take() {
            Some(link) => link,
            None => {
                self.lit = [MAX_ARGB_LEDS; MAX_HEADERS];
                self.sent.clear();
                Link {
                    controller: Controller::connect((self.open)()?)?,
                    shown: None,
                }
            }
        };
        if let Some(settings) = self.wanted {
            if save {
                // Only what differs, so that a running effect doesn't jump.
                let stored = settings.built_in();
                let packets = stored.packets(&link.controller.layout, link.shown.as_ref());
                link.controller.send(&packets)?;
                link.controller.send(&[protocol::save()])?;
                link.shown = Some(stored);
            }
            let packets = settings.packets(&link.controller.layout, link.shown.as_ref());
            if !packets.is_empty() {
                link.controller.send(&packets)?;
                self.sent.clear();
                if settings.setup.wiring.headers_reach == Reach::LiveOnly {
                    // Those may have lit whole strips.
                    self.lit = [MAX_ARGB_LEDS; MAX_HEADERS];
                }
            }
            if !settings.is_live() {
                self.senses.close();
            }
            if !link.shown.is_some_and(|s| s.is_live()) {
                self.last_draw = Instant::now();
            }
            link.shown = Some(settings);
        }
        let info = link.info();
        self.link = Some(link);
        Ok(match self.wanted {
            Some(settings) if save => Status::Saved(info, settings.stored()),
            _ => Status::Ready(info),
        })
    }

    fn ready(&self) -> Result<Status> {
        let link = self.link.as_ref().context("not connected")?;
        Ok(Status::Ready(link.info()))
    }

    /// When to draw after a frame that was due at `due`. Counting from there rather than
    /// from now keeps the average right, because Windows rounds waits up by up to 16 ms.
    fn next_frame(&self, due: Instant) -> Instant {
        let smoothness = self.wanted.map(|s| s.setup.smoothness).unwrap_or_default();
        let interval = Duration::from_secs(1) / smoothness.frames_per_second();
        (due + interval).max(Instant::now())
    }

    fn animating(&self) -> bool {
        self.wanted.is_some_and(|s| s.is_live())
    }

    /// Draws the next frame, connecting first if needed and trying twice.
    fn draw(&mut self) -> Result<()> {
        // After sleep the controller may be back on its stored effect, so start over.
        if self.last_draw.elapsed() > SLEPT {
            self.link = None;
        }
        let result = self.draw_linked().or_else(|_| {
            self.link = None;
            self.draw_linked()
        });
        if result.is_err() {
            self.link = None;
        }
        result
    }

    fn draw_linked(&mut self) -> Result<()> {
        if self.link.is_none() {
            self.attempt(false)?;
        }
        self.draw_once()
    }

    fn draw_once(&mut self) -> Result<()> {
        let Some(Link {
            controller,
            shown: Some(settings),
        }) = &mut self.link
        else {
            return Ok(());
        };
        // Capped so that the patterns don't jump after a pause.
        let elapsed = self.last_draw.elapsed().min(MAX_STEP).as_secs_f64();
        self.last_draw = Instant::now();
        let (board, argb) = (settings.board_live, settings.live);
        for (phase, live) in self.phases.iter_mut().zip([board, argb]) {
            *phase += elapsed * f64::from(live.speed) / 100.0;
        }
        if (board.pattern, board.speed) == (argb.pattern, argb.speed) {
            self.phases[0] = self.phases[1];
        }
        *self.position.lock().unwrap() = Position::now(self.phases);
        let patterns = [board.pattern, argb.pattern];
        let follow_games = settings.setup.follow_games;
        let input = self.senses.read(patterns, follow_games, self.phases[1]);

        let mut headers = 0..MAX_HEADERS;
        self.sent.resize(controller.layout.zones.len(), None);
        for (zone, sent) in controller.layout.zones.clone().iter().zip(&mut self.sent) {
            let header = match zone.kind {
                ZoneKind::Board => None,
                ZoneKind::Argb => match headers.next() {
                    Some(header) => Some(header),
                    None => continue,
                },
            };
            if settings.live(zone.kind).pattern.is_none() {
                continue;
            }
            let (live, phase, color) = match header {
                None => (board, self.phases[0], settings.board.color),
                Some(header) => {
                    let leds = settings.header_leds(header);
                    let live = Live { leds, ..argb };
                    (live, self.phases[1], settings.components.color)
                }
            };
            let mut colors: Vec<Rgb> = live
                .frame_with(phase, color, &input)
                .into_iter()
                .map(|c| led_levels(settings.dim(c)))
                .collect();
            let target = match header {
                None => {
                    // The 4-pin headers come after the onboard LEDs and follow the first one.
                    colors.resize(zone.led_count, colors[0]);
                    DIRECT_BOARD
                }
                Some(header) => {
                    let count = colors.len();
                    colors.resize(count.max(self.lit[header]), Rgb(0, 0, 0));
                    self.lit[header] = count;
                    header as u8
                }
            };
            let frame = protocol::zone_frame(target, &colors, &settings.setup.wiring);
            let fresh =
                |(last, at): &(Vec<Packet>, Instant)| *last == frame && at.elapsed() < REFRESH;
            if !sent.as_ref().is_some_and(fresh) {
                controller.stream(&frame)?;
                *sent = Some((frame, Instant::now()));
            }
        }
        Ok(())
    }

    /// Hands the lights back to the controller, so they don't freeze mid-pattern.
    fn finish(&mut self) {
        if let Some(link) = &mut self.link
            && let Some(shown) = link.shown
            && shown.is_live()
        {
            let packets = shown
                .built_in()
                .packets(&link.controller.layout, Some(&shown));
            // Closing anyway, so there is nobody left to tell about an error.
            let _ = link.controller.send(&packets);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Simulated;
    use crate::lighting::{Look, Smoothness};
    use crate::pattern::Pattern;
    use crate::protocol::Effect;
    use anyhow::bail;
    use std::cell::Cell;

    fn settings(red: u8) -> Settings {
        let look = Look {
            effect: Some(Effect::Static),
            color: Rgb(red, 0, 0),
        };
        Settings::new(look)
    }

    #[test]
    fn closing_right_away_still_applies_the_last_change() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let open = move || Ok(Box::new(Simulated::recording(log.clone())) as Device);
        let worker = Worker::start(open, || {});
        for red in 0..=255 {
            worker.show(settings(red));
        }
        worker.save(settings(255));
        drop(worker);

        let sent = sent.lock().unwrap();
        assert_eq!(*sent.last().unwrap(), protocol::save());
        let color = sent.iter().rfind(|p| p[1] == 0x36).unwrap();
        assert_eq!(color[20], 255);
        assert_eq!(sent.iter().filter(|p| p[1] == 0x3F).count(), 1);
    }

    /// Fails on the first lighting message, like a handle that died during sleep.
    struct Dying(Simulated, bool);

    impl Transport for Dying {
        fn write(&mut self, packet: &Packet) -> Result<()> {
            if self.1 && packet[1] == 0x35 {
                bail!("gone");
            }
            self.0.write(packet)
        }
        fn read(&mut self, timeout: Duration) -> Result<Option<Packet>> {
            self.0.read(timeout)
        }
    }

    #[test]
    fn reconnects_once_when_the_link_dies() {
        let opened = Cell::new(0);
        let mut session = Session::new(|| {
            opened.set(opened.get() + 1);
            let dying = opened.get() == 1;
            Ok(Box::new(Dying(Simulated::default(), dying)) as Device)
        });
        session.handle(Request::default()).unwrap();
        let request = Request {
            settings: Some(settings(1)),
            save: false,
        };
        assert!(session.handle(request).is_ok());
        assert_eq!(opened.get(), 2);
    }

    #[test]
    fn live_pattern_streams_then_hands_back() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let open = move || Ok(Box::new(Simulated::recording(log.clone())) as Device);
        let worker = Worker::start(open, || {});
        let mut s = settings(255);
        s.live.pattern = Some(Pattern::Comet);
        s.live.leds = 10;
        worker.show(s);
        std::thread::sleep(Duration::from_millis(400));
        worker.save(s);
        std::thread::sleep(Duration::from_millis(300));
        drop(worker);

        let sent = sent.lock().unwrap();
        let frames: Vec<_> = sent.iter().filter(|p| p[1] == 0x40).collect();
        // The first frame clears all 120 LEDs; later ones only cover the strip.
        assert!(frames[..6].iter().all(|p| p[4] == 20));
        assert_eq!(frames[6][2..5], [0x80, 0, 10]);
        assert!(frames.len() > 10);
        // Direct mode must not be what gets stored, or the components stay dark at boot.
        let save = sent.iter().position(|p| *p == protocol::save()).unwrap();
        let components = |p: &&Packet| p[1] == 0x35 && p[2] == 1;
        assert_eq!(sent[..save].iter().rfind(components).unwrap()[5], 1);
        assert_eq!(sent[save..].iter().find(components).unwrap()[5], 0xFF);
        assert!(sent[save..].iter().any(|p| p[1] == 0x40));
        assert_eq!(sent.iter().rfind(components).unwrap()[5], 1);
    }

    #[test]
    fn board_and_components_can_run_together() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let open = move || Ok(Box::new(Simulated::recording(log.clone())) as Device);
        let worker = Worker::start(open, || {});
        let mut s = settings(255);
        s.board_live.pattern = Some(Pattern::RainbowFlow);
        s.live.pattern = Some(Pattern::RainbowFlow);
        s.live.leds = 12;
        worker.show(s);
        std::thread::sleep(Duration::from_millis(400));
        drop(worker);

        let sent = sent.lock().unwrap();
        let frames = |target: u8| {
            let ours = move |p: &&Packet| p[1] == 0x40 && p[2] == 0x80 | target;
            sent.iter().filter(ours).collect::<Vec<_>>()
        };
        let (board, components) = (frames(4), frames(0));
        assert!(board.len() > 3 && components.len() > 3);
        for b in &board {
            assert_eq!(b[4], 5);
            assert_eq!(b[14..17], b[5..8], "headers follow the first LED");
        }
        // Frames that didn't change are skipped, so match them by colour.
        let in_step = |b: &&&Packet| components.iter().any(|c| c[5..8] == b[5..8]);
        assert!(board.iter().filter(in_step).count() + 1 >= board.len());
        let last = |channel| sent.iter().rfind(|p| p[1] == 0x35 && p[2] == channel);
        assert_eq!((last(0).unwrap()[5], last(1).unwrap()[5]), (1, 1));
    }

    fn live(pattern: Pattern) -> Settings {
        let mut s = settings(255);
        s.live.pattern = Some(pattern);
        s.live.leds = 12;
        s
    }

    #[test]
    fn still_frames_are_not_sent_again() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let open = || Ok(Box::new(Simulated::recording(sent.clone())) as Device);
        let mut frames = 0;
        run_live(
            open,
            || live(Pattern::CountLeds),
            None,
            || false,
            |_| {
                frames += 1;
                frames == 50
            },
        );
        let sent = sent.lock().unwrap();
        // The first frame clears the whole strip and the second is shorter; then silence.
        assert_eq!(sent.iter().filter(|p| p[1] == 0x40).count(), 7);
    }

    #[test]
    fn background_waits_longer_and_longer_for_a_missing_controller() {
        let tries = Cell::new(0);
        let open = || {
            tries.set(tries.get() + 1);
            if tries.get() <= 12 {
                bail!("not there yet");
            }
            Ok(Box::new(Simulated::default()) as Device)
        };
        let mut waits = Vec::new();
        run_live(
            open,
            || live(Pattern::Comet),
            None,
            || false,
            |time| {
                let connected = tries.get() > 12;
                if !connected {
                    waits.push(time);
                }
                connected
            },
        );
        let seconds: Vec<_> = waits.iter().map(|w| w.as_secs_f64().round()).collect();
        assert_eq!(seconds, [1.0, 2.0, 4.0, 8.0, 16.0, 30.0]);
    }

    #[test]
    fn starts_over_after_sleep() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut session =
            Session::new(|| Ok(Box::new(Simulated::recording(sent.clone())) as Device));
        session.wanted = Some(live(Pattern::Comet));
        session.draw().unwrap();
        session.draw().unwrap();
        let direct = || {
            let sent = sent.lock().unwrap();
            sent.iter().filter(|p| p[1] == 0x35 && p[5] == 0xFF).count()
        };
        assert_eq!(direct(), 1);
        session.last_draw = Instant::now().checked_sub(SLEPT * 2).unwrap();
        session.draw().unwrap();
        assert_eq!(direct(), 2);
    }

    #[test]
    fn handing_over_leaves_the_pattern_in_place() {
        for (keep, last_effect) in [(true, 0xFF), (false, 1)] {
            let sent = Arc::new(Mutex::new(Vec::new()));
            let log = sent.clone();
            let open = move || Ok(Box::new(Simulated::recording(log.clone())) as Device);
            let mut worker = Worker::start(open, || {});
            worker.show(live(Pattern::Comet));
            worker.close(keep);
            let sent = sent.lock().unwrap();
            let last = sent.iter().rfind(|p| p[1] == 0x35 && p[2] == 1).unwrap();
            assert_eq!(last[5], last_effect);
        }
    }

    #[test]
    fn each_header_has_its_own_length() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut session = Session::new(|| {
            let device = Simulated::recording(sent.clone()).with_second_header();
            Ok(Box::new(device) as Device)
        });
        let mut s = live(Pattern::Comet);
        // The second one isn't set, so it uses the number from older settings.
        s.setup.header_leds[0] = 7;
        session.wanted = Some(s);
        session.draw().unwrap();
        sent.lock().unwrap().clear();
        std::thread::sleep(Duration::from_millis(50));
        session.draw().unwrap();
        let sent = sent.lock().unwrap();
        let heads: Vec<_> = sent.iter().map(|p| [p[1], p[2], p[3], p[4]]).collect();
        assert_eq!(heads, [[0x40, 0x80, 0, 7], [0x40, 0x81, 0, 12]]);
    }

    #[test]
    fn smoothness_sets_the_average_rate_even_when_waits_run_long() {
        for (smoothness, expected) in [
            (Smoothness::Light, 20.0),
            (Smoothness::Balanced, 30.0),
            (Smoothness::Smooth, 60.0),
        ] {
            let open = || Ok(Box::new(Simulated::default()) as Device);
            let mut s = live(Pattern::Comet);
            s.setup.smoothness = smoothness;
            let start = Instant::now();
            let mut frames = 0;
            run_live(
                open,
                || s,
                None,
                || false,
                |time| {
                    frames += 1;
                    // Windows wakes programs on a 15.6 ms beat.
                    let beat = Duration::from_micros(15_625).as_secs_f64();
                    let end = (start.elapsed() + time).as_secs_f64();
                    let woken = Duration::from_secs_f64((end / beat).ceil() * beat);
                    std::thread::sleep(woken.saturating_sub(start.elapsed()));
                    start.elapsed() > Duration::from_secs(1)
                },
            );
            let rate = f64::from(frames) / start.elapsed().as_secs_f64();
            assert!(
                (rate / expected - 1.0).abs() < 0.12,
                "{rate} not {expected}"
            );
        }
    }

    #[test]
    fn saving_what_is_already_shown_does_not_restart_it() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut session =
            Session::new(|| Ok(Box::new(Simulated::recording(sent.clone())) as Device));
        let request = |save| Request {
            settings: Some(settings(5)),
            save,
        };
        session.handle(request(false)).unwrap();
        sent.lock().unwrap().clear();
        let status = session.handle(request(true)).unwrap();
        assert!(matches!(status, Status::Saved(_, s) if s == settings(5)));
        assert_eq!(*sent.lock().unwrap(), [protocol::save()]);
    }

    #[test]
    fn lights_that_change_by_themselves_are_sent_once_and_never_saved() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let open = || Ok(Box::new(Simulated::recording(sent.clone())) as Device);
        let built_in = |effect| {
            Settings::new(Look {
                effect: Some(effect),
                color: Rgb(255, 0, 0),
            })
        };
        let turn = Cell::new(0);
        let lights = || match turn.get() {
            0..5 => built_in(Effect::Rainbow),
            5..10 => live(Pattern::Comet),
            _ => built_in(Effect::Static),
        };
        let mut count = Vec::new();
        run_live(
            open,
            lights,
            None,
            || false,
            |wait| {
                let live = (5..10).contains(&turn.get());
                assert_eq!(wait < Duration::from_secs(1) && live, live, "{wait:?}");
                count.push(sent.lock().unwrap().len());
                turn.set(turn.get() + 1);
                turn.get() == 15
            },
        );
        assert_eq!(
            count[0], count[4],
            "nothing to do while a built-in effect runs"
        );
        assert!(count[4] < count[5]);
        assert!(
            count[9] < count[10],
            "the next one replaces the live effect"
        );
        assert_eq!(count[10], count[14]);
        assert!(!sent.lock().unwrap().iter().any(|p| p[1] == 0x3F));
    }

    #[test]
    fn giving_the_lights_back_brings_back_the_built_in_effect() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let open = || Ok(Box::new(Simulated::recording(sent.clone())) as Device);
        give_back(open, live(Pattern::Comet)).unwrap();
        let sent = sent.lock().unwrap();
        let mode = |p: &&Packet| p[1] == 0x35;
        assert!(sent.iter().any(|p| mode(&p)), "sets an effect again");
        assert!(sent.iter().filter(mode).all(|p| p[5] != 0xFF), "not direct");
        assert!(!sent.iter().any(|p| p[1] == 0x3F), "nothing is saved");
    }

    #[test]
    fn taking_over_continues_without_a_jump_or_a_restart() {
        for there in [true, false] {
            let sent = Arc::new(Mutex::new(Vec::new()));
            let open = || Ok(Box::new(Simulated::recording(sent.clone())) as Device);
            let mut s = live(Pattern::RainbowFlow);
            s.live.speed = 200;
            let position = Position::now([0.25, 7.5]);
            // As it arrives on the command line.
            let position: Position = position.to_string().parse().unwrap();
            run_live(open, || s, Some(position), || there, |_| true);

            let sent = sent.lock().unwrap();
            let set_up = sent.iter().any(|p| p[1] == 0x35);
            assert_eq!(set_up, !there, "only needed if nobody was drawing");
            let first = sent.iter().find(|p| p[1] == 0x40).unwrap();
            let color = Rgb(first[5], first[6], first[7]);
            let near = |phase: f64| {
                let expected = led_levels(s.live.frame(phase, Rgb(0, 0, 0))[0]);
                let gap = |a: u8, b: u8| a.abs_diff(b) < 40;
                gap(color.0, expected.0) && gap(color.1, expected.1) && gap(color.2, expected.2)
            };
            assert!(near(7.5) && !near(0.0), "{color:?}");
        }
    }

    #[test]
    fn position_follows_the_speed_and_survives_bad_input() {
        let mut position = Position::now([1.0, 2.0]);
        position.at -= 3.0;
        let mut s = live(Pattern::Comet);
        s.live.speed = 200;
        let [board, components] = position.phases(&s);
        assert!((board - 4.0).abs() < 0.1 && (components - 8.0).abs() < 0.1);
        position.at -= 1e6;
        assert!(position.phases(&s)[0] < 12.0);
        for bad in ["", "1,2", "1,2,x", "NaN,1,2", "1,2,3,4"] {
            assert!(bad.parse::<Position>().is_err(), "{bad}");
        }
    }
}
