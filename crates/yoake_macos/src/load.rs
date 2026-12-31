//! The load of the processors, the network, and the disks.

use std::{
    sync::OnceLock,
    thread::available_parallelism,
    time::{Duration, Instant},
};

use yoake_core::Load;

use crate::traffic::{
    DiskTraffic, NetworkTraffic, disk_traffic, most_disk_bytes, most_network_bytes, network_traffic,
};

/// The shortest time with a useful load. During a shorter time, one short task
/// or one short pause decides about the result.
const SHORTEST_INTERVAL: Duration = Duration::from_secs(1);

/// Measures the load between two calls.
#[derive(Debug, Default)]
pub struct LoadMeter {
    previous: Option<(Instant, Counters)>,
}

/// The counters of macOS at one point in time.
#[derive(Clone, Debug, Default)]
struct Counters {
    ticks: Ticks,
    /// The traffic is empty if macOS does not return it. The processors then
    /// decide alone about the load.
    network: NetworkTraffic,
    disks: DiskTraffic,
}

/// The time that all processors spent in each state since the start of the Mac.
/// The unit is the tick of the kernel. The counters wrap around.
type Ticks = [u32; libc::CPU_STATE_MAX as usize];

impl LoadMeter {
    /// Returns the load since the last result.
    ///
    /// The first call returns `None`, and also a call less than one second after
    /// the last result. The next call then covers the whole time.
    pub fn sample(&mut self) -> Option<Load> {
        // After a failure, the next call covers the time since the last success.
        let counters = Counters {
            ticks: read_ticks()?,
            network: network_traffic().unwrap_or_default(),
            disks: disk_traffic().unwrap_or_default(),
        };
        self.sample_at(Instant::now(), counters)
    }

    fn sample_at(&mut self, now: Instant, counters: Counters) -> Option<Load> {
        if let Some((start, _)) = self.previous
            && now.duration_since(start) < SHORTEST_INTERVAL
        {
            return None;
        }
        let (start, previous) = self.previous.replace((now, counters))?;
        let (_, current) = self.previous.as_ref()?;
        let seconds = now.duration_since(start).as_secs_f64();
        let processors = share_of_busy_time(previous.ticks, current.ticks)?;
        Some(Load {
            processors,
            cores: processors * available_parallelism().map_or(1, |count| count.get()) as f32,
            network: most_network_bytes(&previous.network, &current.network) as f64 / seconds,
            disk: most_disk_bytes(&previous.disks, &current.disks) as f64 / seconds,
        })
    }
}

/// Returns `None` if no time passed.
fn share_of_busy_time(previous: Ticks, current: Ticks) -> Option<f32> {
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
        assert!(load.processors > 0. && load.processors <= 1., "{load:?}");
        // The loop keeps one core busy.
        assert!(load.cores > 0.5, "{load:?}");
        assert!(load.cores <= available_parallelism().unwrap().get() as f32);
        assert!(load.network >= 0. && load.disk >= 0., "{load:?}");
    }

    #[test]
    fn a_short_interval_belongs_to_the_next_result() {
        let mut meter = LoadMeter::default();
        let start = Instant::now();
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        // The order is user, system, idle, and nice.
        let mut processors = |time, ticks| {
            let counters = Counters {
                ticks,
                ..Counters::default()
            };
            meter.sample_at(time, counters).map(|load| load.processors)
        };
        assert_eq!(processors(start, [0; 4]), None);
        assert_eq!(processors(after(1_000), [100, 0, 0, 0]), Some(1.));
        assert_eq!(processors(after(1_999), [100, 0, 50, 0]), None);
        assert_eq!(processors(after(2_000), [150, 0, 50, 0]), Some(0.5));
    }

    #[test]
    fn the_traffic_has_the_unit_bytes_per_second() {
        let counters = |ticks, bytes: u32| Counters {
            ticks: [0, 0, ticks, 0],
            network: [("en0".to_owned(), [bytes, 0])].into(),
            disks: [(1, u64::from(bytes) * 3)].into(),
        };
        let mut meter = LoadMeter::default();
        let start = Instant::now();
        meter.sample_at(start, counters(0, 0));
        let load = meter.sample_at(start + Duration::from_secs(10), counters(1, 500));
        let expected = Load {
            network: 50.,
            disk: 150.,
            ..Load::default()
        };
        assert_eq!(load, Some(expected));
    }

    #[test]
    fn the_load_is_the_share_of_busy_time() {
        // The order is user, system, idle, and nice.
        let previous = [0, u32::MAX, 100, 0];
        assert_eq!(share_of_busy_time(previous, [10, 9, 160, 20]), Some(0.4));
        assert_eq!(share_of_busy_time(previous, previous), None);
    }
}
