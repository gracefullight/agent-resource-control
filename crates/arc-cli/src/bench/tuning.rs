//! The probe's internal defaults (DEC-020: nothing for the user to tune) and
//! the one explicit override: a JSON configuration file named by
//! [`TUNING_FILE`], `{"probe_interval_ms": 1..=1000, "probe_samples":
//! 1..=2048}` (either key may be omitted). Tests set it; an unreadable or
//! invalid file fails the bench before any workload starts.
use arc_ipc::meter::responsiveness::MAX_BATCH_SAMPLES;
use serde::Deserialize;
use std::{ffi::OsString, fs, io::Read, time::Duration};

pub(super) const TUNING_FILE: &str = "ARC_BENCH_TUNING_FILE";
/// The probe requests a wake this long after each completion.
pub(super) const DEFAULT_INTERVAL_MS: u64 = 10;
/// Samples taken in each arm.
pub(super) const DEFAULT_SAMPLES: u32 = 500;
const MAX_INTERVAL_MS: u64 = 1000;
const MAX_FILE_BYTES: u64 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Tuning {
    pub(super) interval: Duration,
    pub(super) samples: u32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            interval: Duration::from_millis(DEFAULT_INTERVAL_MS),
            samples: DEFAULT_SAMPLES,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    probe_interval_ms: Option<u64>,
    probe_samples: Option<u32>,
}

/// The defaults, or the explicit file's values.
pub(super) fn load() -> Result<Tuning, String> {
    match std::env::var_os(TUNING_FILE) {
        None => Ok(Tuning::default()),
        Some(path) => from_file(&path),
    }
}

fn invalid(path: &OsString) -> String {
    format!(
        "INVALID_CONFIGURATION\n{TUNING_FILE} names {}, which is not a valid bench tuning file. \
         Use a JSON object with probe_interval_ms (1-{MAX_INTERVAL_MS}) and probe_samples \
         (1-{MAX_BATCH_SAMPLES}), or unset {TUNING_FILE} to use the defaults.",
        std::path::Path::new(path).display()
    )
}

fn from_file(path: &OsString) -> Result<Tuning, String> {
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text))
        .map_err(|_| invalid(path))?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(invalid(path));
    }
    parse(&text).ok_or_else(|| invalid(path))
}

fn parse(text: &str) -> Option<Tuning> {
    let file: File = serde_json::from_str(text).ok()?;
    let defaults = Tuning::default();
    let interval = file.probe_interval_ms.unwrap_or(DEFAULT_INTERVAL_MS);
    let samples = file.probe_samples.unwrap_or(defaults.samples);
    ((1..=MAX_INTERVAL_MS).contains(&interval) && (1..=MAX_BATCH_SAMPLES as u32).contains(&samples))
        .then(|| Tuning {
            interval: Duration::from_millis(interval),
            samples,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_overrides_only_within_bounds() {
        assert_eq!(parse("{}"), Some(Tuning::default()));
        assert_eq!(
            parse(r#"{"probe_interval_ms": 2, "probe_samples": 25}"#),
            Some(Tuning {
                interval: Duration::from_millis(2),
                samples: 25
            })
        );
        assert_eq!(parse(r#"{"probe_samples": 0}"#), None);
        assert_eq!(parse(r#"{"probe_samples": 2049}"#), None);
        assert_eq!(parse(r#"{"probe_interval_ms": 0}"#), None);
        assert_eq!(parse(r#"{"runs": 3}"#), None);
        assert_eq!(parse("not json"), None);
    }
}
