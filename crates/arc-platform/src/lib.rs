//! Native observation and owned-child accounting. No scheduling, IPC or history.
#[cfg(unix)]
pub mod child_wait;
#[cfg(unix)]
pub mod cwd;
#[cfg(unix)]
pub mod footprint;
pub mod host_profile;
#[cfg(unix)]
pub mod job_lineage;
#[cfg(unix)]
pub mod launchctl;
#[cfg(unix)]
pub mod open_files;
pub mod power;
#[cfg(unix)]
pub mod process_scan;
#[cfg(unix)]
pub mod process_tree;
#[cfg(unix)]
pub mod reaper_identity;
use arc_core::meter::{FilesystemIdentity, MemoryPressure, Reading};

mod source;
pub use source::SystemSource;
#[cfg(target_os = "macos")]
mod macos;

/// Cumulative host CPU ticks. Native providers declare the actual counter width;
/// conversion, reset/wrap decisions and normalization belong to arc-meter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuCounters {
    pub user: u64,
    pub system: u64,
    pub nice: u64,
    pub idle: u64,
    pub counter_bits: u8,
    pub logical_cpu_count: u32,
}

/// Cumulative host disk I/O counters summed over every
/// `IOBlockStorageDriver` statistics dictionary (TRF-012; Phase 4
/// traffic-polish contract). Monotonic per boot; rates, reset handling and
/// the pressure classification belong to the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskIoCounters {
    pub bytes_read: u64,
    pub bytes_written: u64,
    pub operations_read: u64,
    pub operations_written: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeFilesystem {
    pub identity: Option<FilesystemIdentity>,
    pub capacity_bytes: Reading<u64>,
    pub free_bytes: Reading<u64>,
    pub available_bytes: Reading<u64>,
}

/// One finite native pass. UTC can be unavailable independently of the readings.
/// monotonic_ms uses the owning sampler's epoch and never a process-wide clock
/// value that another sampler or restarted daemon could accidentally compare.
#[derive(Debug, Clone, PartialEq)]
pub struct NativeSample {
    pub observed_at_ms: Option<u64>,
    pub monotonic_ms: u64,
    pub host_cpu: Reading<CpuCounters>,
    /// Darwin free + inactive pages, multiplied by native page size. The native
    /// free count already includes speculative pages; never count those twice.
    /// This reclaimable-page estimate excludes compressed and purgeable overlap.
    pub memory_available_bytes: Reading<u64>,
    pub memory_pressure: Reading<MemoryPressure>,
    pub swap_used_bytes: Reading<u64>,
    pub filesystem: NativeFilesystem,
    /// This process's user + system CPU time since process launch, in core-seconds.
    pub daemon_cpu_core_seconds: Reading<f64>,
    pub daemon_rss_bytes: Reading<u64>,
    /// Host disk I/O counters (TRF-012). `Unsupported` until Lane B's
    /// native reader supplies them.
    pub disk_io: Reading<DiskIoCounters>,
}

/// The daemon gives exactly one worker mutable ownership of this source. It may
/// not spawn subprocesses, retain an unbounded native queue or consult GUI state.
/// Partial native failures are per-field readings, never a failed whole sample.
pub trait NativeSource: Send + 'static {
    fn sample(&mut self) -> NativeSample;
    /// The host power state on the same cadence (NFR-028). Every source
    /// declares it explicitly: the daemon's host source calls
    /// [`power::read`], a test source injects its sample, and a source with
    /// no power input returns `PowerReading::UNSUPPORTED`, never a level.
    fn power(&mut self) -> power::PowerReading;
}
