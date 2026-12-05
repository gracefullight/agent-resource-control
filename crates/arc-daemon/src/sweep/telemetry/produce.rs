//! The sweep producers of the usage-statistics events (SRS 17.5, ADR-017),
//! for the cadence and for `sweep.run` alike.
//! - `sweep_completed` (resource kind, deleted count, reclaimed size as a
//!   fixed range): one per finished pass that ran. A pass stopped before it
//!   did anything (Governor, `sweeper.enabled` or `sweeper.docker` OFF, or
//!   Docker unavailable) records nothing; a scan-only pass ran and does.
//! - `sweep_unavailable` (resource kind, approved reason code): when a
//!   configured Docker engine cannot be swept, once per verdict change. The
//!   same reason found again by the next check or `sweep.run` records
//!   nothing; a passing check forgets the verdict, so a later failure is
//!   news again. A daemon with no `ARC_DOCKER_PATH` has no Docker target:
//!   `not_configured` (and the never-checked placeholder) is no error and
//!   records nothing at all.
//!
//! Recording is best effort and never changes a pass's result: the typed
//! event goes through `telemetry_queue::record`, which queues only while
//! `telemetry.enabled` is ON.
use super::super::{db, maintenance};
use crate::db_worker::DbClient;
use arc_ipc::sweep::{
    docker::{UnavailableReason, GATE_SWEEPER_OFF, GATE_SWITCH_OFF, GATE_UNAVAILABLE},
    telemetry::{SweepUnavailable, TelemetryEvent},
    RunResult, SweepKind,
};
use arc_storage::telemetry_queue as queue;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

const RECORD_DEADLINE: Duration = Duration::from_secs(10);
const GATE_GOVERNOR_OFF: &str = "governor off";

/// The last Docker verdict that produced an event (or `None` after a check
/// that was not an error), so a verdict is recorded once, not per check.
struct Verdict(Mutex<Option<UnavailableReason>>);
impl Verdict {
    const fn new() -> Self {
        Self(Mutex::new(None))
    }
    fn is_new(&self, reason: UnavailableReason) -> bool {
        *self.0.lock().unwrap_or_else(|poison| poison.into_inner()) != Some(reason)
    }
    fn remember(&self, reason: Option<UnavailableReason>) {
        *self.0.lock().unwrap_or_else(|poison| poison.into_inner()) = reason;
    }
}
static DOCKER_VERDICT: Verdict = Verdict::new();

/// Whether the pass did anything: not stopped by a master switch before it
/// started (or, if stopped mid-pass, it had already counted something).
fn ran(result: &RunResult) -> bool {
    let stopped = matches!(
        result.gate.as_deref(),
        Some(GATE_GOVERNOR_OFF | GATE_SWEEPER_OFF | GATE_SWITCH_OFF | GATE_UNAVAILABLE)
    );
    !stopped
        || result.repositories
            + result.candidates
            + result.protected
            + result.deleted
            + result.failed
            > 0
}

/// The `sweep_completed` event of a finished pass, if it ran.
pub(super) fn completed_event(kind: SweepKind, result: &RunResult) -> Option<TelemetryEvent> {
    ran(result).then(|| {
        TelemetryEvent::sweep_completed(
            kind,
            u32::try_from(result.deleted).unwrap_or(u32::MAX),
            result.reclaimed_bytes,
        )
    })
}

/// The `sweep_unavailable` event of a failed Docker check, if it is an
/// error rather than the absence of a Docker target.
pub(super) fn unavailable_event(
    kind: SweepKind,
    reason: UnavailableReason,
) -> Option<TelemetryEvent> {
    match reason {
        UnavailableReason::NotConfigured | UnavailableReason::NotChecked => None,
        code => Some(TelemetryEvent::SweepUnavailable(SweepUnavailable {
            kind,
            code,
        })),
    }
}

/// Queue `event`; `true` only when it is in the queue (telemetry ON).
async fn record(client: &DbClient, background: bool, event: Option<TelemetryEvent>) -> bool {
    let Some(event) = event else { return false };
    let work = move |connection: &mut rusqlite::Connection| {
        queue::record(connection, &event, crate::db_worker::jobs::now())
    };
    let deadline = Instant::now() + RECORD_DEADLINE;
    // A busy or failed writer drops the event; the pass result stands.
    let queued = if background {
        maintenance(client, deadline, work).await
    } else {
        db(client, deadline, work).await
    };
    matches!(queued, Ok(Ok(true)))
}

/// Record the outcome of one finished pass and hand its result back
/// unchanged. `background` is the cadence (reserved writer position);
/// otherwise the pass answers `sweep.run`.
pub(crate) async fn record_outcome(
    client: &DbClient,
    kind: SweepKind,
    background: bool,
    outcome: Result<RunResult, &'static str>,
) -> Result<RunResult, &'static str> {
    if let Ok(result) = &outcome {
        if kind == SweepKind::Docker {
            // The engine passed its check: a later failure is news again.
            DOCKER_VERDICT.remember(None);
        }
        record(client, background, completed_event(kind, result)).await;
    }
    outcome
}

/// Record that a configured Docker engine could not be swept, unless that
/// same verdict was already recorded.
pub(crate) async fn record_unavailable(
    client: &DbClient,
    kind: SweepKind,
    background: bool,
    reason: Option<UnavailableReason>,
) {
    let Some(reason) = reason else {
        return DOCKER_VERDICT.remember(None);
    };
    let Some(event) = unavailable_event(kind, reason) else {
        return DOCKER_VERDICT.remember(None);
    };
    if DOCKER_VERDICT.is_new(reason) && record(client, background, Some(event)).await {
        // Remembered only once queued: with telemetry OFF it is still news.
        DOCKER_VERDICT.remember(Some(reason));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::sweep::telemetry::SizeRange;

    fn result(deleted: u64, bytes: u64, gate: Option<&str>) -> RunResult {
        RunResult {
            deleted,
            reclaimed_bytes: bytes,
            gate: gate.map(Into::into),
            ..RunResult::default()
        }
    }

    #[test]
    fn a_pass_that_ran_is_one_completed_event_with_a_fixed_size_range() {
        let event = completed_event(SweepKind::Project, &result(2, 150_000_000, None)).unwrap();
        let TelemetryEvent::SweepCompleted(done) = event else {
            panic!("not a completed event");
        };
        assert_eq!(
            (done.kind, done.count, done.reclaimed),
            (SweepKind::Project, 2, SizeRange::Under1Gb)
        );
        // Scan-only ran: it records its (zero) counts.
        assert!(completed_event(SweepKind::Docker, &result(0, 0, Some("scan only"))).is_some());
    }

    #[test]
    fn a_pass_a_master_switch_stopped_records_nothing() {
        for gate in [GATE_GOVERNOR_OFF, GATE_SWEEPER_OFF, GATE_SWITCH_OFF] {
            assert!(completed_event(SweepKind::Docker, &result(0, 0, Some(gate))).is_none());
        }
        // Stopped mid-pass after deleting: the work still counts.
        assert!(
            completed_event(SweepKind::Project, &result(1, 5, Some(GATE_GOVERNOR_OFF))).is_some()
        );
    }

    #[test]
    fn the_docker_unavailable_gate_is_a_pass_that_did_not_run() {
        let gate = Some(GATE_UNAVAILABLE);
        assert!(completed_event(SweepKind::Docker, &result(0, 0, gate)).is_none());
    }

    #[test]
    fn a_verdict_is_news_once_until_it_changes_or_clears() {
        let verdict = Verdict::new();
        let remote = UnavailableReason::RemoteContext;
        let denied = UnavailableReason::PermissionDenied;
        assert!(verdict.is_new(remote));
        verdict.remember(Some(remote));
        assert!(!verdict.is_new(remote), "the same verdict again");
        assert!(verdict.is_new(denied), "a changed verdict");
        verdict.remember(None);
        assert!(verdict.is_new(remote), "after a passing check");
    }

    #[test]
    fn only_a_configured_engine_that_fails_is_unavailable() {
        for reason in [
            UnavailableReason::NotFound,
            UnavailableReason::RemoteContext,
            UnavailableReason::PermissionDenied,
            UnavailableReason::Incompatible,
        ] {
            let event = unavailable_event(SweepKind::Docker, reason).unwrap();
            assert_eq!(
                event,
                TelemetryEvent::SweepUnavailable(SweepUnavailable {
                    kind: SweepKind::Docker,
                    code: reason
                })
            );
        }
        for reason in [
            UnavailableReason::NotConfigured,
            UnavailableReason::NotChecked,
        ] {
            assert!(unavailable_event(SweepKind::Docker, reason).is_none());
        }
    }
}
