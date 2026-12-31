//! The traffic of the network and of the disks.

use std::{
    collections::HashMap,
    ffi::CStr,
    ptr::{self, NonNull},
};

use objc2_core_foundation::{CFDictionary, CFMutableDictionary, CFRetained, CFString};
use objc2_io_kit::{
    IOIteratorNext, IOObjectRelease, IORegistryEntryCreateCFProperty,
    IORegistryEntryGetRegistryEntryID, IOServiceMatching, io_iterator_t, io_registry_entry_t,
    kIOMainPortDefault, kIOReturnSuccess,
};

use crate::properties::{self, Properties};

// The class and the keys from `IOKit/storage/IOBlockStorageDriver.h`.
const DISK_DRIVER: &CStr = c"IOBlockStorageDriver";
const STATISTICS: &str = "Statistics";
const BYTES_READ: &str = "Bytes (Read)";
const BYTES_WRITTEN: &str = "Bytes (Write)";

unsafe extern "C-unwind" {
    /// Finds the drivers and devices with some properties. The function is in
    /// `IOKit/IOKitLib.h`, but the bindings lack it. It takes the ownership of
    /// `matching`.
    fn IOServiceGetMatchingServices(
        main_port: libc::mach_port_t,
        matching: NonNull<CFMutableDictionary>,
        existing: *mut io_iterator_t,
    ) -> libc::kern_return_t;
}

/// The received and sent bytes of each network interface. The counters wrap
/// around.
pub(crate) type NetworkTraffic = HashMap<String, [u32; 2]>;

/// The read and written bytes of each disk since the disk was connected.
pub(crate) type DiskTraffic = HashMap<u64, u64>;

/// Reads the traffic of all network interfaces except the loopback interface.
pub(crate) fn network_traffic() -> Option<NetworkTraffic> {
    let mut first = ptr::null_mut();
    // SAFETY: The pointer refers to a local variable.
    if unsafe { libc::getifaddrs(&raw mut first) } != 0 {
        let error = std::io::Error::last_os_error();
        log::warn!("Cannot read the traffic of the network: {error}");
        return None;
    }
    let mut traffic = NetworkTraffic::new();
    let mut next = first;
    // SAFETY: `getifaddrs` returned the list. Each pointer is valid or null until
    // the call of `freeifaddrs`.
    while let Some(entry) = unsafe { next.as_ref() } {
        next = entry.ifa_next;
        // SAFETY: The address is null or valid.
        let family = unsafe { entry.ifa_addr.as_ref() }.map(|address| address.sa_family);
        let is_link = family.map(i32::from) == Some(libc::AF_LINK);
        let is_loopback = entry.ifa_flags & libc::IFF_LOOPBACK.cast_unsigned() != 0;
        if !is_link || is_loopback {
            continue;
        }
        // SAFETY: The data of an entry with the family `AF_LINK` has this type or
        // is null.
        let Some(data) = (unsafe { entry.ifa_data.cast::<libc::if_data>().as_ref() }) else {
            continue;
        };
        // SAFETY: Each entry has a name.
        let name = unsafe { CStr::from_ptr(entry.ifa_name) };
        traffic.insert(
            name.to_string_lossy().into_owned(),
            [data.ifi_ibytes, data.ifi_obytes],
        );
    }
    // SAFETY: `getifaddrs` returned the list, and no reference to it remains.
    unsafe { libc::freeifaddrs(first) };
    Some(traffic)
}

/// Returns the bytes of the interface with the most traffic between two results.
///
/// The connections of a virtual private network appear in two interfaces, so the
/// sum of all interfaces would count them twice.
pub(crate) fn most_network_bytes(previous: &NetworkTraffic, current: &NetworkTraffic) -> u64 {
    let increase = |(name, now): (&String, &[u32; 2])| {
        let before = previous.get(name)?;
        let bytes = |index: usize| u64::from(now[index].wrapping_sub(before[index]));
        Some(bytes(0) + bytes(1))
    };
    current.iter().filter_map(increase).max().unwrap_or(0)
}

/// Reads the traffic of all disks.
pub(crate) fn disk_traffic() -> Option<DiskTraffic> {
    // SAFETY: The name is a valid text.
    let matching = unsafe { IOServiceMatching(DISK_DRIVER.as_ptr()) }?;
    let mut drivers: io_iterator_t = 0;
    // SAFETY: The function takes the ownership of the dictionary. The pointer
    // refers to a local variable.
    let result = unsafe {
        IOServiceGetMatchingServices(
            kIOMainPortDefault,
            CFRetained::into_raw(matching),
            &raw mut drivers,
        )
    };
    if result != kIOReturnSuccess {
        log::warn!("Cannot read the traffic of the disks (error {result:#010x})");
        return None;
    }
    let mut traffic = DiskTraffic::new();
    loop {
        let driver = IOIteratorNext(drivers);
        if driver == 0 {
            break;
        }
        traffic.extend(bytes_of_disk(driver));
        IOObjectRelease(driver);
    }
    IOObjectRelease(drivers);
    Some(traffic)
}

/// Returns the identifier of a disk and its read and written bytes.
fn bytes_of_disk(driver: io_registry_entry_t) -> Option<(u64, u64)> {
    let mut id = 0;
    // SAFETY: The pointer refers to a local variable.
    let result = unsafe { IORegistryEntryGetRegistryEntryID(driver, &raw mut id) };
    if result != kIOReturnSuccess {
        return None;
    }
    let key = CFString::from_str(STATISTICS);
    // SAFETY: The entry is valid, and null selects the default allocator.
    let statistics = unsafe { IORegistryEntryCreateCFProperty(driver, Some(&key), None, 0) }?;
    let statistics = statistics.downcast::<CFDictionary>().ok()?;
    // SAFETY: The keys of a property list are strings.
    let statistics = unsafe { CFRetained::cast_unchecked::<Properties>(statistics) };
    let bytes = |key| {
        let bytes = properties::large_number(&statistics, key)?;
        u64::try_from(bytes).ok()
    };
    Some((id, bytes(BYTES_READ)? + bytes(BYTES_WRITTEN)?))
}

/// Returns the bytes of the disk with the most traffic between two results.
///
/// The files of a disk image are also on another disk, so the sum of all disks
/// would count them twice.
pub(crate) fn most_disk_bytes(previous: &DiskTraffic, current: &DiskTraffic) -> u64 {
    let increase =
        |(id, now): (&u64, &u64)| previous.get(id).map(|before| now.saturating_sub(*before));
    current.iter().filter_map(increase).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::{fs::File, io::Write as _};

    use super::*;

    #[test]
    fn reads_the_network_without_the_loopback_interface() {
        let traffic = network_traffic().unwrap();
        assert!(!traffic.is_empty());
        assert!(!traffic.contains_key("lo0"));
    }

    #[test]
    fn a_written_file_increases_the_traffic_of_a_disk() {
        const SIZE: usize = 4 << 20;
        let before = disk_traffic().unwrap();
        let path = std::env::temp_dir().join(format!("yoake-test-{}", std::process::id()));
        let mut file = File::create(&path).unwrap();
        file.write_all(&vec![1; SIZE]).unwrap();
        file.sync_all().unwrap();
        let after = disk_traffic().unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(most_disk_bytes(&before, &after) >= SIZE as u64);
    }

    #[test]
    fn only_the_busiest_interface_counts() {
        let traffic = |entries: &[(&str, [u32; 2])]| -> NetworkTraffic {
            let entries = entries
                .iter()
                .map(|(name, bytes)| ((*name).to_owned(), *bytes));
            entries.collect()
        };
        let before = traffic(&[("en0", [u32::MAX, 10]), ("utun1", [0, 0])]);
        // `en1` is new, so its earlier traffic is unknown.
        let after = traffic(&[("en0", [99, 60]), ("utun1", [90, 40]), ("en1", [900, 0])]);
        assert_eq!(most_network_bytes(&before, &after), 150);
        assert_eq!(most_network_bytes(&before, &traffic(&[])), 0);
    }

    #[test]
    fn only_the_busiest_disk_counts() {
        let before = DiskTraffic::from([(1, 100), (2, 50)]);
        let after = DiskTraffic::from([(1, 400), (2, 340), (3, 9_000)]);
        assert_eq!(most_disk_bytes(&before, &after), 300);
        assert_eq!(most_disk_bytes(&before, &DiskTraffic::new()), 0);
    }
}
