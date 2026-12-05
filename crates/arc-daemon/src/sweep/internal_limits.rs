//! Internal Sweeper thresholds (conversation-cache contract, wave 1; SRS
//! 12.2, DEC-020). Compiled defaults, never a UI or CLI input.
//!
//! **Test seam (the explicit daemon configuration file).** With
//! `ARC_SWEEP_LIMITS_FILE` set to an absolute path, [`current`] reads that
//! file on every call: one JSON object whose keys are a subset of the
//! fields below. A missing key keeps its default; an unreadable, invalid or
//! unknown-key file reads as all defaults. Unset in production: nothing is
//! read. Ages still come from fixture timestamps and
//! `ARC_SWEEP_CLOCK_SHIFT_FILE`; this file sets thresholds only.
use serde::Deserialize;

const ENV: &str = "ARC_SWEEP_LIMITS_FILE";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// The internal thresholds of the conversation and cache kinds and the
/// shared safety path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Limits {
    /// Conversation GC TTL since the record's last activity (SRS 12.2: 14 days).
    pub(crate) conversation_ttl_ms: u64,
    /// Cache / Artifact GC inactivity before a rebuildable cache is a candidate.
    pub(crate) cache_inactivity_ms: u64,
    /// Disk Pressure: free bytes of the volume below which an early,
    /// pressure-ordered pass starts (with `sweeper.disk_pressure` ON).
    pub(crate) disk_pressure_free_bytes: u64,
    /// Filesystem entries one background pass may visit or remove before it
    /// stops at its next unit boundary (SWP-019).
    pub(crate) pass_io_budget_entries: u64,
    /// Bound of one configured git or tool child of the safety validator.
    pub(crate) tool_timeout_ms: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            conversation_ttl_ms: 14 * DAY_MS,
            cache_inactivity_ms: 30 * DAY_MS,
            disk_pressure_free_bytes: 10 * 1024 * 1024 * 1024,
            pass_io_budget_entries: 200_000,
            tool_timeout_ms: 30_000,
        }
    }
}

/// The thresholds in force now (see the module docs).
#[allow(dead_code)] // wave 2 (Lanes A, B, C) read it
pub(crate) fn current() -> Limits {
    std::env::var_os(ENV)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_file_keeps_the_other_defaults_and_unknown_keys_are_rejected() {
        let partial: Limits = serde_json::from_str(r#"{"conversation_ttl_ms": 5}"#).unwrap();
        assert_eq!(partial.conversation_ttl_ms, 5);
        assert_eq!(
            partial.disk_pressure_free_bytes,
            Limits::default().disk_pressure_free_bytes
        );
        assert!(serde_json::from_str::<Limits>(r#"{"ttl": 5}"#).is_err());
        assert_eq!(Limits::default().conversation_ttl_ms, 14 * DAY_MS);
    }
}
