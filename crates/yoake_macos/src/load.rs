//! The load of the processors.

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

/// The shortest time with a useful load. During a shorter time, one short task
/// or one short pause decides about the result.
const SHORTEST_INTERVAL: Duration = Duration::from_secs(1);

/// Measures the load between two calls.
#[derive(Debug, Default)]
pub struct LoadMeter {
    previous: Option<(Instant, Ticks)>,
}

/// The time that all processors spent in each state since the start of the Mac.
/// The unit is the tick of the kernel. The counters wrap around.
type Ticks = [u32; libc::CPU_STATE_MAX as usize];

impl LoadMeter {
    /// Returns the load of all processors since the last result, from 0 to 1.
    ///
    /// The first call returns `None`, and also a call less than one second after
    /// the last result. The next call then covers the whole time.
    pub fn sample(&mut self) -> Option<f32> {
        // After a failure, the next call covers the time since the last success.
        let ticks = read_ticks()?;
        self.sample_at(Instant::now(), ticks)
    }

    fn sample_at(&mut self, now: Instant, ticks: Ticks) -> Option<f32> {
        if let Some((start, _)) = self.previous
            && now.duration_since(start) < SHORTEST_INTERVAL
        {
            return None;
        }
        let (_, previous) = self.previous.replace((now, ticks))?;
        load_between(previous, ticks)
    }
}

/// Returns `None` if no time passed.
fn load_between(previous: Ticks, current: Ticks) -> Option<f32> {
    let ticks = |state: usize| u64::from(current[state].wrapping_sub(previous[state]));
    let total: u64 = (0..current.len()).map(ticks).sum();
    let idle = ticks(libc::CPU_STATE_IDLE as usize);
    (total > 0).then(|| (total - idle) as f32 / total as f32)
}

fn read_ticks() -> Option<Ticks> {
    // Each call of `mach_host_self` adds a reference to the port, so the app
    // calls it once.
    static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
    #[expect(deprecated, reason = "one function does not need another crate")]
    // SAFETY: The function has no preconditions.
    let host = *HOST.get_or_init(|| unsafe { libc::mach_host_self() });

    let mut ticks = Ticks::default();
    let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
    // SAFETY: The array has room for `count` integers.
    let status = unsafe {
        libc::host_statistics(
            host,
            libc::HOST_CPU_LOAD_INFO,
            ticks.as_mut_ptr().cast(),
            &raw mut count,
        )
    };
    if status != libc::KERN_SUCCESS {
        log::warn!("Cannot read the load of the processors (error {status})");
        return None;
    }
    Some(ticks)
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;

    use super::*;

    #[test]
    fn measures_the_time_between_two_calls() {
        let mut meter = LoadMeter::default();
        assert_eq!(meter.sample(), None);
        let start = Instant::now();
        while start.elapsed() < SHORTEST_INTERVAL {
            black_box(0);
        }
        let load = meter.sample().unwrap();
        assert!(load > 0. && load <= 1., "{load}");
    }

    #[test]
    fn a_short_interval_belongs_to_the_next_result() {
        let mut meter = LoadMeter::default();
        let start = Instant::now();
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        // The order is user, system, idle, and nice.
        assert_eq!(meter.sample_at(start, [0; 4]), None);
        assert_eq!(meter.sample_at(after(1_000), [100, 0, 0, 0]), Some(1.));
        assert_eq!(meter.sample_at(after(1_999), [100, 0, 50, 0]), None);
        assert_eq!(meter.sample_at(after(2_000), [150, 0, 50, 0]), Some(0.5));
    }

    #[test]
    fn the_load_is_the_share_of_busy_time() {
        // The order is user, system, idle, and nice.
        let previous = [0, u32::MAX, 100, 0];
        assert_eq!(load_between(previous, [10, 9, 160, 20]), Some(0.4));
        assert_eq!(load_between(previous, previous), None);
    }
}
