//! Switch-catalogue Lane A (SRS 15.5 L2129-L2131): the
//! `traffic.detect_build` / `traffic.detect_test` / `traffic.detect_lint`
//! gate on the FINAL client classification, after
//! `classify::workspace::refine` and `exec::metadata::classify`.
//!
//! - `arcctl classify` (`classify::run`) calls [`apply`] and reports the
//!   switch reason itself.
//! - `arcctl exec`, `arcctl hook-exec` and so the installed vendor hooks
//!   send their final classification unchanged and open no extra
//!   connection: the daemon applies the same switch in the enqueue's own
//!   transaction (`arc_storage::jobs::traffic::catalogue_switch`), answers
//!   BYPASSED (reason UNKNOWN) and writes nothing; `exec::governor` then
//!   registers [`Classification::detection_disabled`] through the managed
//!   lifecycle (`exec::lifecycle`, endpoint-aware operation).
//!
//! With the class's switch committed OFF, the command is recorded as
//! UNKNOWN/OBSERVE with reason `DETECTION_DISABLED_BY_SWITCH`, without any
//! queue or permit, and runs once, unchanged. Other classes are untouched.
//! Build covers BUILD; Test covers TEST; Lint & Typecheck covers LINT and
//! TYPECHECK. Remote CI and mixed records have no switch.
//!
//! `arcctl classify` reads the switch through one bounded
//! `policy.get_switch` request, only from the daemon holding the negotiated
//! traffic-scheduling advertisement, whose authenticated peer must be that
//! holder; a missing or older daemon costs no connect. An unreadable switch
//! keeps the classification (today's detection, the SRS 15.5 default ON).
use arc_detector::{Classification, JobClass};
use arc_ipc::{
    client::{advertisement, Continuity, Session},
    governor::{
        decode_switch_read_result, GetGovernorSwitchRequest, GovernorSwitchKey,
        OPERATION_GET_SWITCH,
    },
    Request,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// The bound on the one switch read, connect included.
const READ_BUDGET: Duration = Duration::from_millis(250);

/// The classification every entry route uses from here on.
pub(crate) fn apply(socket: &Path, classification: Classification) -> Classification {
    gate(classification, |key| read(socket, key))
}

/// The `traffic.detect_*` key that governs detection of `class`, if any.
fn key(class: JobClass) -> Option<GovernorSwitchKey> {
    match class {
        JobClass::Build => Some(GovernorSwitchKey::DetectBuild),
        JobClass::Test => Some(GovernorSwitchKey::DetectTest),
        JobClass::Lint | JobClass::Typecheck => Some(GovernorSwitchKey::DetectLint),
        _ => None,
    }
}

/// Only a switch read as OFF changes the record; nothing is read for a
/// class without a switch.
fn gate(
    classification: Classification,
    enabled: impl FnOnce(GovernorSwitchKey) -> Option<bool>,
) -> Classification {
    match key(classification.classification) {
        Some(key) if enabled(key) == Some(false) => Classification::detection_disabled(),
        _ => classification,
    }
}

/// The committed switch, or `None` when it cannot be read from the
/// advertising daemon within [`READ_BUDGET`].
fn read(socket: &Path, key: GovernorSwitchKey) -> Option<bool> {
    let holder = advertisement::holder(socket, arc_ipc::traffic::scheduling::ADVERTISEMENT)?;
    let deadline = Instant::now() + READ_BUDGET;
    let continuity = Continuity::default();
    let mut session =
        Session::connect_until(socket, deadline, &|| false, Some(&continuity)).ok()?;
    if continuity.identity()?.pid != holder {
        return None;
    }
    let query = GetGovernorSwitchRequest {
        key,
        mutation_id: None,
    };
    let mut request = Request::new(crate::request_id(), OPERATION_GET_SWITCH);
    request.payload = serde_json::to_value(&query).ok()?;
    let value = session.exchange(&request, &|| false).ok()?;
    decode_switch_read_result(&value, &query)
        .ok()
        .map(|result| result.switch.enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_detector::{Locality, Reason, Uncertainty};

    fn record(classification: JobClass, reason: Reason) -> Classification {
        Classification {
            classification,
            locality: Locality::HostLocal,
            reason,
            uncertainty: Uncertainty::None,
        }
    }

    #[test]
    fn only_the_class_whose_switch_reads_off_is_recorded_unknown_observe() {
        let cases = [
            (
                JobClass::Build,
                Reason::CargoBuild,
                GovernorSwitchKey::DetectBuild,
            ),
            (
                JobClass::Test,
                Reason::CargoTest,
                GovernorSwitchKey::DetectTest,
            ),
            (
                JobClass::Lint,
                Reason::CargoClippy,
                GovernorSwitchKey::DetectLint,
            ),
            (
                JobClass::Typecheck,
                Reason::BunScriptTypecheck,
                GovernorSwitchKey::DetectLint,
            ),
        ];
        for (class, reason, owner) in cases {
            let original = record(class, reason);
            // The read asks for exactly the class's own key.
            let mut asked = None;
            let gated = gate(original, |key| {
                asked = Some(key);
                Some(false)
            });
            assert_eq!(asked, Some(owner), "{class:?}");
            assert_eq!(gated, Classification::detection_disabled(), "{class:?}");
            assert_eq!(gated.classification, JobClass::Unknown);
            assert_eq!(gated.uncertainty, Uncertainty::Observe);
            assert_eq!(gated.reason, Reason::DetectionDisabledBySwitch);
            // ON, or an unreadable switch, keeps today's record.
            for read in [Some(true), None] {
                assert_eq!(gate(original, |_| read), original, "{class:?} {read:?}");
            }
        }
        // A class with no switch is never read and never changed.
        let unresolved = Classification::detection_disabled();
        let unknown = record(JobClass::Unknown, Reason::UnresolvedCommand);
        for original in [unresolved, unknown] {
            assert_eq!(gate(original, |_| panic!("no switch to read")), original);
        }
    }

    #[test]
    fn a_socket_without_the_scheduling_advertisement_is_never_queried() {
        let directory = std::env::temp_dir().join(format!(
            "arc-gate-{}-{}",
            std::process::id(),
            &arc_core::process_identity::random_job_id().unwrap()[..12]
        ));
        std::fs::create_dir(&directory).unwrap();
        let socket = directory.join("s.sock");
        let fits = socket.as_os_str().len() < 100;
        let listener = fits.then(|| {
            let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
            listener.set_nonblocking(true).unwrap();
            listener
        });
        let original = record(JobClass::Build, Reason::CargoBuild);
        assert_eq!(apply(&socket, original), original);
        if let Some(listener) = listener {
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
