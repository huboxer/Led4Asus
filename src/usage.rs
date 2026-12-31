//! Measures how much processor time a thread uses.

use std::thread::JoinHandle;

/// Time a thread has used and time that has passed, in the same unit.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    used: u64,
    passed: u64,
}

impl Reading {
    pub fn of(thread: &JoinHandle<()>) -> Option<Self> {
        let (used, passed) = os::read(thread)?;
        Some(Self { used, passed })
    }

    /// Percent of one processor core used since `earlier`.
    pub fn percent_since(&self, earlier: &Reading) -> f32 {
        let used = self.used.saturating_sub(earlier.used) as f64;
        let passed = self.passed.saturating_sub(earlier.passed).max(1) as f64;
        (used / passed * 100.0) as f32
    }
}

/// Counts processor cycles. The usual thread times only move in steps of 16 ms, which is
/// far too coarse for a thread that works for microseconds at a time.
#[cfg(windows)]
mod os {
    use std::arch::x86_64::_rdtsc;
    use std::os::windows::io::AsRawHandle;
    use std::thread::JoinHandle;

    use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;

    pub fn read(thread: &JoinHandle<()>) -> Option<(u64, u64)> {
        let mut used = 0;
        // SAFETY: the handle is open as long as `thread`, and `used` outlives the call.
        // Every x86-64 processor has the cycle counter, which Windows also uses here.
        unsafe {
            (QueryThreadCycleTime(thread.as_raw_handle(), &mut used) != 0).then(|| (used, _rdtsc()))
        }
    }
}

/// Only for development, so it can find the thread the slow way.
#[cfg(not(windows))]
mod os {
    use std::fs;
    use std::sync::LazyLock;
    use std::thread::JoinHandle;
    use std::time::Instant;

    static START: LazyLock<Instant> = LazyLock::new(Instant::now);

    pub fn read(thread: &JoinHandle<()>) -> Option<(u64, u64)> {
        let name = thread.thread().name()?;
        let task = fs::read_dir("/proc/self/task")
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                fs::read_to_string(path.join("comm")).is_ok_and(|comm| comm.trim() == name)
            })?;
        let stat = fs::read_to_string(task.join("schedstat")).ok()?;
        let used = stat.split_whitespace().next()?.parse().ok()?;
        Some((used, START.elapsed().as_nanos() as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn tells_a_busy_thread_from_an_idle_one() {
        let run = |name: &str, busy: bool| {
            let work = move || {
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(400) {
                    if !busy {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            };
            let thread = std::thread::Builder::new().name(name.into()).spawn(work);
            let thread = thread.unwrap();
            std::thread::sleep(Duration::from_millis(50));
            let first = Reading::of(&thread).unwrap();
            std::thread::sleep(Duration::from_millis(250));
            let percent = Reading::of(&thread).unwrap().percent_since(&first);
            thread.join().unwrap();
            percent
        };
        let (busy, idle) = (run("busy-test", true), run("idle-test", false));
        assert!(busy > 40.0 && busy < 110.0, "busy: {busy}");
        assert!(idle < 5.0, "idle: {idle}");
    }
}
