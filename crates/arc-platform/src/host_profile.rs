//! This host's profile for POL-014 item 2: logical cores and physical
//! memory bytes, read from the OS with the existing `libc` dependency
//! (sysctl `hw.logicalcpu` and `hw.memsize` on macOS); no crate is added.
//!
//! The daemon reads it once at startup (`db_worker::learning_tuning`) and
//! installs it into `arc_storage::learning`; the explicit tuning file's
//! `host_logical_cores` / `host_memory_bytes` override it in tests.

/// `(logical_cores, memory_bytes)`, or `None` when it cannot be read.
pub fn read() -> Option<(u32, u64)> {
    #[cfg(target_os = "macos")]
    {
        super::macos::host_profile()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn this_host_reports_at_least_one_core_and_some_memory() {
        let (cores, memory) = super::read().expect("sysctl hw.logicalcpu and hw.memsize");
        assert!(cores >= 1, "{cores}");
        assert!(memory >= 1 << 20, "{memory}");
        // The same logical CPU count the Meter's CPU counters report.
        let mut source = crate::SystemSource::new(std::time::Instant::now());
        let sample = crate::NativeSource::sample(&mut source);
        if let arc_core::meter::Reading::Available { value } = sample.host_cpu {
            assert_eq!(value.logical_cpu_count, cores);
        }
    }
}
