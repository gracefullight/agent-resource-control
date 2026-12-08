//! SAFE-013 for the process Reaper (global-OFF lane): with ARC globally OFF
//! no new TERM or KILL request reaches the fixture wrapper, a pending
//! escalation included, and ON lets the next eligible pass proceed. Uses the
//! shared `reaper_fixture` daemon; registered by the headless-Sweeper
//! contract.
//!
//! The Governor master switch is committed and read back through the
//! daemon's owner socket. Requests are counted at both ends:
//! - every request frame written to a wrapper, decoded as `TERM` or `KILL`,
//!   is appended to the fixture daemon's `requests` log before the write;
//! - the orphan is a production `arcctl exec` wrapper around this test
//!   binary re-run as a child that appends `TERM` to its own log (with an
//!   async-signal-safe write) for every SIGTERM the wrapper delivers, then
//!   either ends by it or keeps running, so even a TERM it survives is
//!   visible; a KILL ends it, seen by the wrapper's consuming wait.
//!
//! While OFF both logs stay unchanged, the child lives and no outcome
//! exists; after ON the expected request, signal and confirmed outcome
//! follow.
use super::{
    cli, protocol,
    reaper_fixture::{isolate, until, Reaper, SESSION_GRACE_MS},
    runtime, support,
};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_ipc::{
    governor::{
        decode_mutation_result, decode_switch_read_result, GetGovernorSwitchRequest,
        GovernorSwitchKey, SetGovernorSwitchRequest, OPERATION_GET_SWITCH, OPERATION_SET_SWITCH,
    },
    jobs::{JobId, Outcome, Phase, StatusRequest, StatusResult, OPERATION_JOB_STATUS},
    Request,
};
use std::{
    fs,
    os::fd::IntoRawFd,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering},
    time::{Duration, Instant},
};

/// Set in the re-run child: `exit` (end by SIGTERM) or `survive`.
const CHILD_MODE: &str = "ARC_TEST_REAPER_CHILD_MODE";
const CHILD_LOG: &str = "ARC_TEST_REAPER_CHILD_LOG";
const CHILD_STOP: &str = "ARC_TEST_REAPER_CHILD_STOP";
const TEST: &str = "reaper_global_off::global_off_blocks_reaper_signals_and_pending_escalation";

static LOG: AtomicI32 = AtomicI32::new(-1);
static EXIT_ON_TERM: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_: libc::c_int) {
    let fd = LOG.load(Ordering::SeqCst);
    // SAFETY: write, signal and raise are async-signal-safe; the buffer is
    // static.
    unsafe {
        libc::write(fd, b"TERM\n".as_ptr().cast(), 5);
        if EXIT_ON_TERM.load(Ordering::SeqCst) {
            libc::signal(libc::SIGTERM, libc::SIG_DFL);
            libc::raise(libc::SIGTERM);
        }
    }
}

/// The wrapped child: record every SIGTERM, then wait for the stop file.
fn signal_child(mode: &str) -> ! {
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::env::var_os(CHILD_LOG).unwrap())
        .unwrap();
    LOG.store(log.into_raw_fd(), Ordering::SeqCst);
    EXIT_ON_TERM.store(mode == "exit", Ordering::SeqCst);
    // SAFETY: the handler only performs async-signal-safe calls.
    unsafe {
        libc::signal(libc::SIGTERM, on_term as *const () as libc::sighandler_t);
    }
    let stop = PathBuf::from(std::env::var_os(CHILD_STOP).unwrap());
    let end = Instant::now() + Duration::from_secs(120);
    while !stop.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    std::process::exit(0)
}

fn rpc(f: &runtime::Fixture, operation: &str, payload: serde_json::Value) -> serde_json::Value {
    let mut request = Request::new("reaper-global-off", operation);
    request.payload = payload;
    let mut session = arc_ipc::client::Session::connect_until(
        &f.socket,
        Instant::now() + Duration::from_secs(60),
        &|| false,
        None,
    )
    .unwrap();
    session.exchange(&request, &|| false).unwrap()
}

fn master(f: &runtime::Fixture) -> arc_ipc::governor::GovernorSwitchState {
    let query = GetGovernorSwitchRequest {
        key: GovernorSwitchKey::GovernorEnabled,
        mutation_id: None,
    };
    decode_switch_read_result(
        &rpc(f, OPERATION_GET_SWITCH, serde_json::json!(query)),
        &query,
    )
    .unwrap()
    .switch
}

/// Commit the Governor master switch through the daemon and read it back.
fn governor(f: &runtime::Fixture, enabled: bool) {
    static MUTATION: AtomicU32 = AtomicU32::new(1);
    let base = master(f).revision;
    let request = SetGovernorSwitchRequest {
        key: GovernorSwitchKey::GovernorEnabled,
        enabled,
        expected_revision: base,
        mutation_id: format!("{base}-{:032x}", MUTATION.fetch_add(1, Ordering::Relaxed)),
    };
    let reply = rpc(f, OPERATION_SET_SWITCH, serde_json::json!(request));
    let committed = decode_mutation_result(&reply, &request).unwrap();
    assert_eq!(committed.switch().enabled, enabled, "{reply}");
    assert_eq!(master(f).enabled, enabled, "read back");
}

fn lines(path: &std::path::Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Request frames the daemon wrote to any wrapper, oldest first.
fn requests(reaper: &Reaper) -> Vec<String> {
    lines(&reaper.control.join("requests"))
}

/// One status poll inside an observed-state wait. `job.status` answers
/// DB_BUSY by design when its bounded reconcile loses three times to the
/// wrapper's own concurrent CLAIM/ATTACH writes or misses its deadline; that
/// reply carries no observation, so the wait polls again. Any other error
/// still fails, naming its code.
fn polled(f: &runtime::Fixture, job: &JobId) -> Option<arc_ipc::jobs::JobSnapshot> {
    let reply = protocol::call(
        f,
        OPERATION_JOB_STATUS,
        serde_json::json!(StatusRequest::ById {
            job_id: job.clone()
        }),
    );
    if let Some(error) = &reply.error {
        assert_eq!(error.code, arc_ipc::ERROR_DB_BUSY, "job.status {job:?}");
        return None;
    }
    assert_eq!(reply.status, "ok", "{reply:?}");
    let StatusResult::Found { job } = serde_json::from_value(reply.result.unwrap()).unwrap() else {
        panic!("job.status {job:?}: missing lifecycle");
    };
    Some(*job)
}

/// The most recent job, if any.
fn latest(f: &runtime::Fixture) -> Option<JobId> {
    let reply = protocol::call(
        f,
        OPERATION_JOB_STATUS,
        serde_json::json!(StatusRequest::Recent {}),
    );
    let StatusResult::Recent { jobs, .. } = serde_json::from_value(reply.result?).ok()? else {
        return None;
    };
    jobs.first().map(|job| job.job_id.clone())
}

/// A registered wrapper whose launching session has ended, around the shell
/// child. Its stop file ends the child (and so the wrapper) on every exit
/// path; the test never signals an observed PID.
struct Orphan {
    id: JobId,
    child: ProcessIdentity,
    log: PathBuf,
    _stop: Stop,
}

/// Creates the child's stop file when dropped.
struct Stop(PathBuf);

impl Drop for Stop {
    fn drop(&mut self) {
        let _ = fs::write(&self.0, "");
    }
}

impl Orphan {
    fn start(reaper: &Reaper, tag: &str, mode: &str, earlier: Option<&JobId>) -> Self {
        let dir = reaper.f.root.join(format!("orphan-{tag}"));
        fs::create_dir(&dir).unwrap();
        let (log, stop) = (dir.join("signals"), Stop(dir.join("stop")));
        let home = dir.join("home");
        fs::create_dir(&home).unwrap();
        let mut launcher = Command::new("/bin/sh");
        isolate(&mut launcher, &reaper.f, &dir.join("unused.sock"), &home);
        launcher
            .env(CHILD_MODE, mode)
            .env(CHILD_LOG, &log)
            .env(CHILD_STOP, &stop.0)
            .args([
                "-c",
                r#""$0" exec -- "$1" --exact "$2" --nocapture </dev/null >/dev/null 2>&1 & read _"#,
            ])
            .arg(cli::binary("arcctl"))
            .arg(std::env::current_exe().unwrap())
            .arg(TEST)
            .stdin(Stdio::piped());
        let mut launcher = runtime::OwnedChild::new(launcher.spawn().unwrap());
        let job = until("wrapper running its child", || {
            let id = latest(&reaper.f).filter(|id| Some(id) != earlier)?;
            let job = polled(&reaper.f, &id)?;
            (job.phase == Phase::Running && job.child.is_some()).then_some(job)
        });
        let orphan = Self {
            id: job.job_id.clone(),
            child: job.child.unwrap(),
            log,
            _stop: stop,
        };
        until("verified registration", || {
            (reaper.resource(&orphan.id)? == ("PROVEN".to_owned(), "TRACKED".to_owned()))
                .then_some(())
        });
        // The launching session ends: the wrapper is now an orphan.
        drop(launcher.child.stdin.take());
        cli::wait(&mut launcher.child);
        orphan
    }

    /// SIGTERMs the child received from its wrapper.
    fn terms(&self) -> usize {
        lines(&self.log).len()
    }
}

fn last(reaper: &Reaper, job: &JobId, n: usize) -> Vec<(String, String)> {
    let decisions = reaper.decisions(job);
    decisions[decisions.len().saturating_sub(n)..]
        .iter()
        .map(|(state, reason, _)| (state.clone(), reason.clone()))
        .collect()
}

fn pair(state: &str, reason: &str) -> (String, String) {
    (state.to_owned(), reason.to_owned())
}

fn state(reaper: &Reaper, job: &JobId) -> String {
    reaper.resource(job).unwrap().1
}

/// Nothing new reached the wrapper or its child: the request log and the
/// child's signal log are as before, the child lives, no outcome exists.
fn untouched(reaper: &Reaper, orphan: &Orphan, sent: &[&str], terms: usize) {
    assert_eq!(requests(reaper), sent);
    assert_eq!(orphan.terms(), terms);
    assert_eq!(probe_live(&orphan.child), IdentityStatus::VerifiedMatch);
    assert_eq!(protocol::status(&reaper.f, &orphan.id).outcome, None);
}

fn signaled(reaper: &Reaper, job: &JobId, signal: i32) {
    let outcome = until("outcome from the wrapper's consuming wait", || {
        polled(&reaper.f, job)?.outcome
    });
    assert_eq!(
        outcome,
        Outcome::Signaled {
            signal: signal as u8,
            core_dumped: false
        }
    );
}

fn pass_at(reaper: &mut Reaper, now: u64) {
    reaper.clock(now);
    reaper.pass();
}

/// Hold the pass at `point` after its durable claim, commit and read back
/// OFF, then release it.
fn off_at_barrier(reaper: &mut Reaper, point: &str, now: u64) {
    reaper.arm(point);
    reaper.clock(now);
    reaper.request_pass();
    reaper.reached(point);
    governor(&reaper.f, false);
    reaper.release(point);
    reaper.wait_pass();
}

#[test]
fn global_off_blocks_reaper_signals_and_pending_escalation() {
    if let Ok(mode) = std::env::var(CHILD_MODE) {
        signal_child(&mode);
    }
    let _serial = support::serial();
    let mut reaper = Reaper::start_with_barrier();

    // An orphan that SIGTERM ends.
    let first = Orphan::start(&reaper, "term", "exit", None);
    let id = first.id.clone();
    let ended = 20_000_000;
    pass_at(&mut reaper, ended);
    let eligible = ended + SESSION_GRACE_MS;

    // OFF committed before a new pass: nothing is claimed or requested.
    governor(&reaper.f, false);
    pass_at(&mut reaper, eligible);
    untouched(&reaper, &first, &[], 0);
    assert_eq!(last(&reaper, &id, 1), [pair("BLOCKED", "GOVERNOR_OFF")]);
    assert!(!reaper
        .decisions(&id)
        .iter()
        .any(|(state, _, _)| state == "TERMINATING"));
    assert_eq!(state(&reaper, &id), "TRACKED");

    // OFF committed after the durable claim, before the request write.
    governor(&reaper.f, true);
    off_at_barrier(&mut reaper, "reaper-term", eligible + 1);
    untouched(&reaper, &first, &[], 0);
    assert_eq!(
        last(&reaper, &id, 2),
        [
            pair("TERMINATING", "SIGTERM_REQUESTED"),
            pair("BLOCKED", "GOVERNOR_OFF")
        ]
    );
    // The claim that sent nothing is withdrawn.
    assert_eq!(state(&reaper, &id), "TRACKED");

    // ON: the next eligible pass reaches the wrapper, which signals the child.
    governor(&reaper.f, true);
    pass_at(&mut reaper, eligible + 2);
    signaled(&reaper, &id, libc::SIGTERM);
    assert_eq!(requests(&reaper), ["TERM"]);
    assert_eq!(first.terms(), 1);
    // Already-started work is still confirmed while OFF, and no request
    // is written for it.
    governor(&reaper.f, false);
    pass_at(&mut reaper, eligible + 3);
    assert_eq!(
        last(&reaper, &id, 2),
        [
            pair("TERMINATING", "SIGTERM_REQUESTED"),
            pair("RECLAIMED", "TERMINATION_CONFIRMED")
        ]
    );
    assert_eq!(state(&reaper, &id), "RECLAIMED");
    assert_eq!(requests(&reaper), ["TERM"]);

    // An orphan that survives SIGTERM, so its SIGKILL escalation is pending.
    governor(&reaper.f, true);
    let second = Orphan::start(&reaper, "kill", "survive", Some(&id));
    let id = second.id.clone();
    let ended = 40_000_000;
    pass_at(&mut reaper, ended);
    let eligible = ended + SESSION_GRACE_MS;
    pass_at(&mut reaper, eligible);
    assert_eq!(
        last(&reaper, &id, 1),
        [pair("TERMINATING", "SIGTERM_REQUESTED")]
    );
    // The accepted TERM reached the child, which survived it.
    until("the child saw the accepted TERM", || {
        (second.terms() == 1).then_some(())
    });
    untouched(&reaper, &second, &["TERM", "TERM"], 1);

    // OFF committed before the escalation pass: no SIGKILL, and the earlier
    // accepted SIGTERM stays outstanding.
    governor(&reaper.f, false);
    let due = eligible + 5_000;
    pass_at(&mut reaper, due);
    untouched(&reaper, &second, &["TERM", "TERM"], 1);
    assert_eq!(last(&reaper, &id, 1), [pair("BLOCKED", "GOVERNOR_OFF")]);
    assert_eq!(state(&reaper, &id), "TERMINATING");

    // OFF committed after the escalation's claim, before its request write.
    governor(&reaper.f, true);
    off_at_barrier(&mut reaper, "reaper-kill", due + 1);
    untouched(&reaper, &second, &["TERM", "TERM"], 1);
    assert_eq!(
        last(&reaper, &id, 2),
        [
            pair("TERMINATING", "SIGKILL_REQUESTED"),
            pair("BLOCKED", "GOVERNOR_OFF")
        ]
    );
    assert_eq!(state(&reaper, &id), "TERMINATING");

    // ON: the next eligible pass escalates, and the outcome is confirmed.
    governor(&reaper.f, true);
    pass_at(&mut reaper, due + 2);
    signaled(&reaper, &id, libc::SIGKILL);
    assert_eq!(requests(&reaper), ["TERM", "TERM", "KILL"]);
    assert_eq!(second.terms(), 1);
    pass_at(&mut reaper, due + 3);
    assert_eq!(
        last(&reaper, &id, 2),
        [
            pair("TERMINATING", "SIGKILL_REQUESTED"),
            pair("RECLAIMED", "TERMINATION_CONFIRMED")
        ]
    );
    drop((first, second));
    reaper.stop();
}
