//! Values in dictionaries of Core Foundation.

use jiff::Timestamp;
use objc2_core_foundation::{CFDate, CFDictionary, CFNumber, CFString, CFType, ConcreteType};

/// A dictionary that describes an object of macOS.
pub(crate) type Properties = CFDictionary<CFString, CFType>;

/// Reads a text. Returns `None` if the value has another type.
pub(crate) fn text(properties: &Properties, key: &str) -> Option<String> {
    read::<CFString, _>(properties, key, |text| Some(text.to_string()))
}

/// Reads a whole number.
pub(crate) fn number(properties: &Properties, key: &str) -> Option<i32> {
    read(properties, key, CFNumber::as_i32)
}

/// Reads a whole number that can need more than 32 bits.
pub(crate) fn large_number(properties: &Properties, key: &str) -> Option<i64> {
    read(properties, key, CFNumber::as_i64)
}

/// Reads a point in time.
pub(crate) fn time(properties: &Properties, key: &str) -> Option<Timestamp> {
    read(properties, key, |date: &CFDate| {
        Timestamp::try_from(date.to_system_time()?).ok()
    })
}

fn read<T: ConcreteType, V>(
    properties: &Properties,
    key: &str,
    convert: impl FnOnce(&T) -> Option<V>,
) -> Option<V> {
    let value = properties.get(&CFString::from_str(key))?;
    convert(value.downcast_ref()?)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    #[test]
    fn reads_only_values_with_the_expected_type() {
        let name = CFString::from_str("name");
        let size = CFString::from_str("size");
        let time_key = CFString::from_str("time");
        let system_time = UNIX_EPOCH + Duration::from_secs(1_767_000_000);
        let date = CFDate::from_system_time(&system_time);
        let properties = Properties::from_slices(
            &[&*name, &*size, &*time_key],
            &[&**name, &**CFNumber::new_i32(5), &**date],
        );
        assert_eq!(text(&properties, "name").as_deref(), Some("name"));
        assert_eq!(number(&properties, "size"), Some(5));
        let expected = Timestamp::constant(1_767_000_000, 0);
        assert_eq!(time(&properties, "time"), Some(expected));
        assert_eq!(number(&properties, "name"), None);
        assert_eq!(text(&properties, "missing"), None);
    }
}
