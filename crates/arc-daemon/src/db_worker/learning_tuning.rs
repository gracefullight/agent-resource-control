//! The explicit daemon tuning file (Phase 4 contract, wave 1; DEC-020,
//! ADR-004). Read once at startup from `ARC_POLICY_TUNING_FILE` (an
//! absolute path to a JSON subset of `arc_policy::learning::PolicyTuning`)
//! and installed into `arc_storage::learning`. Unset in production: the
//! internal defaults apply. Never a UI or CLI input. An unreadable or
//! invalid file stops startup with an actionable message.
use arc_policy::learning::{PolicyTuning, MAX_TUNING_BYTES, TUNING_FILE_ENV};
use std::{ffi::OsStr, io::Read, path::Path, sync::OnceLock};

/// The startup tuning, parsed once.
pub(crate) fn current() -> Result<PolicyTuning, &'static str> {
    static TUNING: OnceLock<Result<PolicyTuning, &'static str>> = OnceLock::new();
    *TUNING.get_or_init(|| load(std::env::var_os(TUNING_FILE_ENV).as_deref()))
}

/// Parse the tuning and install it for the writer's hooks.
pub(crate) fn install() -> Result<(), &'static str> {
    let tuning = current()?;
    arc_storage::learning::install_tuning(tuning);
    Ok(())
}

fn load(path: Option<&OsStr>) -> Result<PolicyTuning, &'static str> {
    let Some(path) = path else {
        return Ok(PolicyTuning::default());
    };
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(PolicyTuning::INVALID);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take(MAX_TUNING_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|_| PolicyTuning::INVALID)?;
    PolicyTuning::from_json(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_reads_defaults_and_a_relative_or_missing_file_is_refused() {
        assert_eq!(load(None), Ok(PolicyTuning::default()));
        assert_eq!(
            load(Some(OsStr::new("tuning.json"))),
            Err(PolicyTuning::INVALID)
        );
        assert_eq!(
            load(Some(OsStr::new("/nonexistent/arc-tuning.json"))),
            Err(PolicyTuning::INVALID)
        );
    }
}
