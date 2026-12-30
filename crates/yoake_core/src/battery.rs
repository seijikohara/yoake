//! The protection of the battery.

use std::mem;

use serde::{Deserialize, Serialize};

/// The state of the power supply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    /// The current source.
    pub source: PowerSource,
    /// The charge of the battery in percent. A Mac without a battery has none.
    pub charge: Option<u8>,
    /// Whether macOS saves energy.
    pub is_low_power_mode: bool,
}

/// A source of power.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerSource {
    /// A power adapter.
    Adapter,
    /// The battery.
    Battery,
}

/// The conditions in which the Mac can sleep although a session or a rule is
/// active.
///
/// A missing field of the saved settings gets its default value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatteryGuard {
    /// The lowest charge in percent while the Mac uses the battery.
    pub minimum_charge: Option<u8>,
    /// Whether the low power mode allows the Mac to sleep.
    pub respects_low_power_mode: bool,
    /// Whether the Mac stays awake only with a power adapter.
    pub needs_adapter: bool,
}

impl Default for BatteryGuard {
    fn default() -> Self {
        Self {
            minimum_charge: Some(20),
            respects_low_power_mode: false,
            needs_adapter: false,
        }
    }
}

/// The reason why the guard allows the Mac to sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Objection {
    /// The charge of the battery is below the limit. The value is the limit in
    /// percent.
    LowCharge(u8),
    /// macOS saves energy.
    LowPowerMode,
    /// The Mac has no power adapter.
    NoAdapter,
}

impl BatteryGuard {
    /// Returns all reasons why the Mac must be able to sleep. The first one is
    /// the most important for the user.
    pub fn objections(&self, power: Power) -> Vec<Objection> {
        let uses_battery = power.source == PowerSource::Battery;
        let limit = self
            .minimum_charge
            .filter(|minimum| uses_battery && power.charge.is_some_and(|charge| charge < *minimum));
        [
            (self.needs_adapter && uses_battery).then_some(Objection::NoAdapter),
            limit.map(Objection::LowCharge),
            (self.respects_low_power_mode && power.is_low_power_mode)
                .then_some(Objection::LowPowerMode),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

impl Objection {
    /// Returns whether both values belong to the same setting. The limit of the
    /// charge can be different.
    pub(crate) fn has_same_setting(self, other: Self) -> bool {
        mem::discriminant(&self) == mem::discriminant(&other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADAPTER: Power = Power {
        source: PowerSource::Adapter,
        charge: Some(5),
        is_low_power_mode: false,
    };
    const BATTERY: Power = Power {
        source: PowerSource::Battery,
        ..ADAPTER
    };

    #[test]
    fn the_limit_applies_only_to_the_battery() {
        let guard = BatteryGuard::default();
        let charge = |percent| Power {
            charge: Some(percent),
            ..BATTERY
        };
        assert_eq!(
            guard.objections(charge(19)),
            [Objection::LowCharge(20)],
            "the objection contains the limit"
        );
        assert_eq!(guard.objections(charge(20)), []);
        assert_eq!(guard.objections(ADAPTER), []);
        let unknown = Power {
            charge: None,
            ..BATTERY
        };
        assert_eq!(guard.objections(unknown), []);
    }

    #[test]
    fn a_guard_without_conditions_never_objects() {
        let guard = BatteryGuard {
            minimum_charge: None,
            respects_low_power_mode: false,
            needs_adapter: false,
        };
        let power = Power {
            is_low_power_mode: true,
            ..BATTERY
        };
        assert_eq!(guard.objections(power), []);
    }

    #[test]
    fn the_low_power_mode_also_counts_with_an_adapter() {
        let guard = BatteryGuard {
            respects_low_power_mode: true,
            ..BatteryGuard::default()
        };
        let power = Power {
            is_low_power_mode: true,
            ..ADAPTER
        };
        assert_eq!(guard.objections(power), [Objection::LowPowerMode]);
        assert_eq!(guard.objections(ADAPTER), []);
    }

    #[test]
    fn the_guard_returns_every_reason() {
        let guard = BatteryGuard {
            needs_adapter: true,
            respects_low_power_mode: true,
            ..BatteryGuard::default()
        };
        let power = Power {
            is_low_power_mode: true,
            ..BATTERY
        };
        let all = [
            Objection::NoAdapter,
            Objection::LowCharge(20),
            Objection::LowPowerMode,
        ];
        assert_eq!(guard.objections(power), all);
        assert_eq!(guard.objections(BATTERY), all[..2]);
        assert_eq!(guard.objections(ADAPTER), []);
    }
}
