//! The managed routes' birth observer (owned-resources contract, wave 1;
//! SRS 12.4). Contract-owned; the recognizers are lane-owned.
//!
//! `arcctl exec`, `arcctl hook-exec` (the installed hook route) and
//! `arcctl launch` all run through `run.rs`, which calls [`Observer::spawned`]
//! right after the child is spawned (before it is reaped) and
//! [`Observer::exited`] after its exit status is known. Only when a
//! registered recognizer is interested in the argv are the cwd, UID and the
//! child's executable captured; otherwise nothing is read or sent. Each
//! recognized claim is sent as one `sweep.birth` request on its own bounded
//! connection; an unreachable, older or refusing daemon costs the run nothing
//! (fail-open) and never changes its exit status.
//!
//! Conversation-cache contract: the `conversation` (Lane A) and `cache`
//! (Lane B) recognizers are registered too, and the hook route's record path
//! ([`record`], `hook-exec --arc-record`) becomes `BirthEvent::record_path`;
//! a scoped record path alone makes the run observed.
use arc_ipc::{
    client::Session,
    jobs::{JobId, ProcessIdentity},
    sweep::birth::{self, BirthEvent, BirthReport, BirthSource, Recognizer, OPERATION_BIRTH},
    Request,
};
use std::{
    ffi::OsString,
    os::unix::process::ExitStatusExt,
    path::PathBuf,
    process::ExitStatus,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[path = "births/browser.rs"]
mod browser;
#[path = "births/cache.rs"]
mod cache;
#[path = "births/conversation.rs"]
mod conversation;
#[path = "births/process.rs"]
mod process;
#[path = "births/record.rs"]
pub(super) mod record;
#[path = "births/worktree.rs"]
mod worktree;

/// The owned-resources lanes (Worktree, browser, process), then the
/// conversation-cache lanes (conversation, cache).
static RECOGNIZERS: [&dyn Recognizer; 5] = [
    &worktree::RECOGNIZER,
    &browser::RECOGNIZER,
    &process::RECOGNIZER,
    &conversation::RECOGNIZER,
    &cache::RECOGNIZER,
];

const REPORT_BUDGET: Duration = Duration::from_millis(500);

struct Spawned {
    argv: Vec<OsString>,
    job_id: JobId,
    observer: ProcessIdentity,
    child: Option<ProcessIdentity>,
    cwd: Option<PathBuf>,
    uid: u32,
    executable: Option<PathBuf>,
    source: BirthSource,
    session_key: Option<String>,
    record_path: Option<PathBuf>,
}

/// One run's observation; inert unless a recognizer is interested.
pub(super) struct Observer(Option<Spawned>);

/// The route, from the run's scoped hook and usage fields: a hook event or
/// hook overhead is the hook route; a declared vendor with a session key and
/// no hook overhead is the Managed Launcher; anything else is `arcctl exec`.
fn source(hook_event: bool, usage: Option<&arc_ipc::jobs::usage::UsageFields>) -> BirthSource {
    match usage {
        _ if hook_event => BirthSource::HookExec,
        Some(u) if u.hook_overhead_ms.is_some() => BirthSource::HookExec,
        Some(u) if u.vendor.is_some() && u.session_key.is_some() => BirthSource::Launch,
        _ => BirthSource::Exec,
    }
}

impl Observer {
    pub(super) fn spawned(
        argv: &[OsString],
        job_id: &JobId,
        observer: &ProcessIdentity,
        child: Option<&ProcessIdentity>,
    ) -> Self {
        let record_path = record::scoped();
        if record_path.is_none() && !birth::interested(argv, &RECOGNIZERS) {
            return Self(None);
        }
        let usage = super::usage_fields::scoped();
        let hook_event = super::event_key::scoped().is_some();
        let native = child.and_then(|c| arc_platform::reaper_identity::capture(c).ok());
        Self(Some(Spawned {
            argv: argv.to_vec(),
            job_id: job_id.clone(),
            observer: observer.clone(),
            child: child.cloned(),
            cwd: std::env::current_dir().ok(),
            // SAFETY: getuid has no preconditions and cannot fail.
            uid: native
                .as_ref()
                .map_or_else(|| unsafe { libc::getuid() }, |n| n.real_uid),
            executable: native.map(|n| n.executable),
            source: source(hook_event, usage.as_ref()),
            session_key: usage
                .and_then(|u| u.session_key)
                .map(|key| key.as_str().to_owned()),
            record_path,
        }))
    }

    /// Run the recognizers on the exited command and report each claim.
    pub(super) fn exited(self, status: &ExitStatus) {
        let Some(s) = self.0 else {
            return;
        };
        let event = BirthEvent {
            source: s.source,
            argv: &s.argv,
            cwd: s.cwd.as_deref(),
            exit_code: status.code().filter(|_| status.signal().is_none()),
            process: s.child.as_ref(),
            uid: s.uid,
            executable: s.executable.as_deref(),
            job_id: &s.job_id,
            session_key: s.session_key.as_deref(),
            lease_id: None,
            record_path: s.record_path.as_deref(),
        };
        let observed_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        for (kind, claim) in birth::observe(&event, &RECOGNIZERS) {
            let report = BirthReport {
                kind,
                source: s.source,
                job_id: s.job_id.clone(),
                observer: s.observer.clone(),
                claim,
                uid: s.uid,
                executable: s
                    .executable
                    .as_ref()
                    .and_then(|p| p.to_str().map(str::to_owned)),
                session_key: s.session_key.clone(),
                lease_id: None,
                exit_code: event.exit_code,
                observed_at_ms,
                record_path: s
                    .record_path
                    .as_ref()
                    .filter(|_| kind == arc_ipc::sweep::SweepKind::Conversation)
                    .and_then(|p| p.to_str().map(str::to_owned)),
            };
            send(&report);
        }
    }
}

/// [`Observer::spawned`], the one-line call of `run.rs`.
pub(super) fn spawned(
    argv: &[OsString],
    job_id: &JobId,
    observer: &ProcessIdentity,
    child: Option<&ProcessIdentity>,
) -> Observer {
    Observer::spawned(argv, job_id, observer, child)
}

/// One bounded `sweep.birth` request; every failure is silent.
fn send(report: &BirthReport) {
    if !report.is_valid() {
        return;
    }
    let Ok(socket) = arc_core::socket_path() else {
        return;
    };
    let deadline = Instant::now() + REPORT_BUDGET;
    let Ok(mut session) = Session::connect_until(&socket, deadline, &|| false, None) else {
        return;
    };
    let Ok(payload) = serde_json::to_value(report) else {
        return;
    };
    let mut request = Request::new("arc-birth", OPERATION_BIRTH);
    request.payload = payload;
    let _ = session.exchange(&request, &|| false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::jobs::usage::{SessionKey, UsageFields, Vendor};

    #[test]
    fn the_route_is_named_from_the_scoped_fields() {
        let key = SessionKey::try_from("a".repeat(64)).unwrap();
        let launch = UsageFields {
            vendor: Some(Vendor::Cursor),
            hook_overhead_ms: None,
            project_key: None,
            session_key: Some(key),
        };
        assert_eq!(source(false, Some(&launch)), BirthSource::Launch);
        assert_eq!(source(true, Some(&launch)), BirthSource::HookExec);
        assert_eq!(source(false, None), BirthSource::Exec);
    }
}
