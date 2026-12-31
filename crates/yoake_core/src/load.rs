//! The work of the Mac at one point in time.

use std::collections::VecDeque;

use jiff::SignedDuration;

/// The number of busy cores below which the Mac has little work. A program with one
/// busy thread uses one core. The margin covers short waits of the program.
const QUIET_CORES: f32 = 0.8;
/// The load of all processors below which the Mac has little work, from 0 to 1. The
/// value is the lower limit on a Mac with fewer than 8 cores.
const QUIET_PROCESSORS: f32 = 0.1;
/// The network traffic below which the Mac has little work, in bytes per second.
/// Messages and mail need less. A download with 1 Mbit/s needs 125 kB/s.
const QUIET_NETWORK: f64 = 100_000.;
/// The traffic of a disk below which the Mac has little work, in bytes per second.
/// Logs and caches need less. A copy to a slow memory stick needs more.
const QUIET_DISK: f64 = 2_000_000.;
/// The time whose average decides about little work. The app measures the load every
/// 10 seconds, so the average covers 6 measurements. One short peak, for example a
/// synchronization, is then not work.
const AVERAGE_TIME: SignedDuration = SignedDuration::from_mins(1);

/// The work of the Mac between two observations.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    /// The load of all processors, from 0 to 1.
    pub processors: f32,
    /// The number of busy cores, as the sum of the load of each core.
    pub cores: f32,
    /// The bytes per second of the network interface with the most traffic.
    pub network: f64,
    /// The bytes per second of the disk with the most reads and writes.
    pub disk: f64,
}

impl Load {
    /// Returns whether the Mac has little work.
    pub fn is_quiet(&self) -> bool {
        self.processors < QUIET_PROCESSORS
            && self.cores < QUIET_CORES
            && self.network < QUIET_NETWORK
            && self.disk < QUIET_DISK
    }

    /// Describes for the user when the Mac has little work, such as "less than 10%
    /// processor load".
    pub fn quiet_limits() -> String {
        format!(
            "less than {}% processor load, fewer than {QUIET_CORES} busy cores, less than {} kB/s \
             in the network, and less than {} MB/s on each disk",
            QUIET_PROCESSORS * 100.,
            QUIET_NETWORK / 1e3,
            QUIET_DISK / 1e6
        )
    }
}

/// The loads of the last minute.
#[derive(Clone, Debug, Default)]
pub(crate) struct RecentLoads {
    /// The length and the result of each measurement, the oldest first.
    measurements: VecDeque<(SignedDuration, Load)>,
}

impl RecentLoads {
    /// Adds a measurement, and removes the ones before [`AVERAGE_TIME`].
    pub(crate) fn add(&mut self, length: SignedDuration, load: Load) {
        self.measurements.push_back((length, load));
        let mut total: SignedDuration = self.measurements.iter().map(|(length, _)| *length).sum();
        while let Some((oldest, _)) = self.measurements.front()
            && total - *oldest >= AVERAGE_TIME
        {
            total -= *oldest;
            self.measurements.pop_front();
        }
    }

    /// Removes all measurements.
    pub(crate) fn clear(&mut self) {
        self.measurements.clear();
    }

    /// Returns the average load, also before the measurements cover
    /// [`AVERAGE_TIME`]. Without a measurement, the result is `None`.
    pub(crate) fn average(&self) -> Option<Load> {
        let total: f64 = self
            .measurements
            .iter()
            .map(|(length, _)| length.as_secs_f64())
            .sum();
        let average = |value: fn(&Load) -> f64| {
            let sum: f64 = self
                .measurements
                .iter()
                .map(|(length, load)| length.as_secs_f64() * value(load))
                .sum();
            sum / total
        };
        (total > 0.).then(|| Load {
            processors: average(|load| load.processors.into()) as f32,
            cores: average(|load| load.cores.into()) as f32,
            network: average(|load| load.network),
            disk: average(|load| load.disk),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_busy_core_is_work_on_every_mac() {
        for count in [8, 10, 12, 16, 32] {
            let load = |cores: f32| Load {
                processors: cores / count as f32,
                cores,
                ..Load::default()
            };
            assert!(!load(1.).is_quiet(), "{count} cores");
            assert!(load(0.5).is_quiet(), "{count} cores");
        }
    }

    #[test]
    fn a_mac_with_few_cores_has_a_lower_limit() {
        let load = |cores: f32| Load {
            processors: cores / 6.,
            cores,
            ..Load::default()
        };
        assert!(!load(0.7).is_quiet());
        assert!(load(0.5).is_quiet());
    }

    #[test]
    fn a_download_or_a_copy_is_work() {
        let quiet = Load {
            network: 20_000.,
            disk: 500_000.,
            ..Load::default()
        };
        assert!(quiet.is_quiet());
        // A download with 1 Mbit/s, and a copy to a slow memory stick.
        let download = Load {
            network: 125_000.,
            ..quiet
        };
        let copy = Load {
            disk: 4_000_000.,
            ..quiet
        };
        assert!(!download.is_quiet());
        assert!(!copy.is_quiet());
    }

    #[test]
    fn the_average_covers_the_last_minute() {
        let load = |value: f32| Load {
            processors: value,
            cores: value * 8.,
            network: f64::from(value) * 1e6,
            disk: f64::from(value) * 1e7,
        };
        let mut loads = RecentLoads::default();
        assert_eq!(loads.average(), None);
        let seconds = SignedDuration::from_secs;
        loads.add(seconds(10), load(1.));
        assert_eq!(loads.average(), Some(load(1.)));
        // A longer measurement has a larger effect.
        loads.add(seconds(30), load(0.));
        assert_eq!(loads.average(), Some(load(0.25)));
        loads.add(seconds(20), load(0.5));
        loads.add(seconds(10), load(0.5));
        assert_eq!(
            loads.average(),
            Some(load(0.25)),
            "the first one is too old"
        );
        loads.clear();
        assert_eq!(loads.average(), None);
    }

    #[test]
    fn describes_the_limits() {
        assert_eq!(
            Load::quiet_limits(),
            "less than 10% processor load, fewer than 0.8 busy cores, less than 100 kB/s in the \
             network, and less than 2 MB/s on each disk"
        );
    }
}
