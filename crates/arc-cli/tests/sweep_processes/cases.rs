//! Bodies of the longer Lane C named tests; each named test in
//! `sweep_processes.rs` calls one function here.
use crate::{
    coordination,
    lab::{self, Held, Lab, Launcher, Unowned, PAST_GRACE_MS, PAST_TERM_GRACE_MS},
};
use serde_json::json;
use std::path::Path;

/// The managed wrapper's fail-open notices (`preparation.rs`): the agent
/// runs unmanaged, so its job never reaches a PROVEN registration.
pub const FAIL_OPEN: [&str; 2] = ["TRACKING_UNCERTAIN", "TRACKING_UNAVAILABLE"];
/// The prefix of a wait that ended because its launch is not managed.
pub const LAUNCH_NOT_MANAGED: &str = "the launch is not managed";

/// A launch's notices, its exit and the daemon's rows for it.
pub fn launch_state(lab: &Lab, dir: &Path, exit: Option<std::process::ExitStatus>) -> String {
    format!(
        "launch exit: {exit:?}; launch.err: {:?}; launch.out: {:?}; jobs: [{}]; resources: [{}]",
        lab::read(&dir.join("launch.err")),
        lab::read(&dir.join("launch.out")),
        lab.sql("SELECT state||':'||job_class FROM jobs ORDER BY created_at"),
        lab.sql("SELECT resource_type||':'||ownership_level||':'||state FROM resource_objects"),
    )
}

/// Wait on a state that only a managed launch can reach. Fails at once,
/// naming the launcher's output, when the launcher reports that it failed
/// open or has exited: neither can ever reach that state, so the watchdog
/// is left only for a registration that is still pending.
pub fn registered<T>(
    lab: &Lab,
    dir: &Path,
    launcher: &mut Launcher,
    mut observe: impl FnMut() -> Option<T>,
) -> T {
    let state = std::cell::RefCell::new(None);
    lab::until_or(
        "agent registered",
        || {
            if let Some(value) = observe() {
                return Some(value);
            }
            let exit = launcher.exited();
            let err = lab::read(&dir.join("launch.err"));
            let failed_open = FAIL_OPEN.iter().any(|notice| err.contains(notice));
            assert!(
                !failed_open && exit.is_none(),
                "{}: {}",
                LAUNCH_NOT_MANAGED,
                launch_state(lab, dir, exit)
            );
            *state.borrow_mut() = exit;
            None
        },
        || launch_state(lab, dir, *state.borrow()),
    )
}

pub fn older_version_on_open_session() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let older = lab.older_agent("older");
    let (agent, burner) = (&older.agent, &older.burner);
    lab::until_or(
        "both children registered",
        || {
            (lab.sql(
                "SELECT count(*) FROM resource_objects WHERE resource_type='MANAGED_PROCESS'
                 AND ownership_level='PROVEN' AND state='TRACKED'",
            ) == "2")
                .then_some(())
        },
        || {
            lab.sql(
                "SELECT resource_identity||'|'||ownership_level||'|'||state FROM resource_objects",
            )
        },
    );
    older.upgrade();
    lab.shift(PAST_GRACE_MS);

    // The registration commits before the daemon holds the capability in
    // memory: wait for the pass that observes both children.
    let result = lab::until_or(
        "a pass observing both children",
        || Some(lab.run()).filter(|result| result["candidates"] == json!(2)),
        || lab.run().to_string(),
    );
    assert_eq!(
        (result["protected"].clone(), result["deleted"].clone()),
        (json!(2), json!(0)),
        "{result}"
    );
    let row = |pid: u32| {
        lab.sql(&format!(
            "SELECT state||'|'||protection_reason||'|'||last_activity_evidence FROM gc_operations
             WHERE ledger_kind_ext='process' AND masked_path LIKE '% · pid {pid}'"
        ))
    };
    assert_eq!(
        row(agent.pid()),
        "DISCOVERED|owner session active|managed exec child; older executable version (ranking only)"
    );
    assert_eq!(
        row(burner.pid()),
        "DISCOVERED|owner session active|managed exec child"
    );
    let decision = lab.sql(&format!(
        "SELECT error_code||'|'||json_extract(ownership_evidence,'$.older_version') FROM gc_operations
         WHERE ledger_kind_ext IS NULL AND json_extract(ownership_evidence,'$.child.pid')={}",
        agent.pid()
    ));
    assert_eq!(
        decision, "SESSION_ACTIVE|1",
        "the version is a ranking signal only"
    );
    assert!(agent.alive() && burner.alive());
    assert!(older.log().is_empty(), "no signal was sent");
    let inventory = lab::stdout(&lab.arcctl(&["sweep", "history", "--kind", "process"]));
    assert!(
        inventory.contains("protected: owner session active"),
        "{inventory}"
    );
}

pub fn unowned_same_name() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let unowned = Unowned::start(&lab.dir("unowned"));
    let owned = lab.orphan("owned", "graceful");
    let attested = lab.orphan("attested", "graceful");
    lab.write(&format!(
        "UPDATE resource_objects SET ownership_level='ATTESTED' WHERE id='{}'",
        attested.resource
    ));
    lab.shift(PAST_GRACE_MS);
    let result = lab.run();
    assert_eq!(
        (
            result["candidates"].clone(),
            result["protected"].clone(),
            result["deleted"].clone()
        ),
        (json!(2), json!(1), json!(1)),
        "{result}"
    );
    lab::ended(&owned.burner);
    assert_eq!(owned.log(), "TERM\n");
    assert_eq!(
        lab.ledger(&attested.resource),
        "DISCOVERED|ownership_unverified"
    );
    assert!(attested.burner.alive() && attested.log().is_empty());
    assert!(unowned.held.alive());
    assert!(lab::read(&lab.dir("unowned").join("burner.log")).is_empty());
    let pid = unowned.held.pid();
    assert_eq!(
        lab.sql(&format!(
            "SELECT (SELECT count(*) FROM resource_births WHERE pid={pid})+
             (SELECT count(*) FROM gc_operations WHERE masked_path LIKE '% · pid {pid}')"
        )),
        "0",
        "an unowned process is never inventoried as owned"
    );
}

pub fn inert_pass() {
    let _serial = coordination::serial();
    let lab = Lab::start_with(true);
    lab::ticks(&lab.ticks, 3);
    let dir = lab.dir("open");
    let script = r#"( trap 'echo TERM >> "$D/burner.log"' TERM; while :; do :; done ) &
echo $! > "$D/burner.tmp"; mv "$D/burner.tmp" "$D/burner.pid"
trap 'echo TERM >> "$D/agent.log"' TERM
wait"#;
    let mut launcher = lab.launch(&dir, "open", Path::new(lab::AGENT_SHELL), &["-c", script]);
    let burner = Held::new(lab::until("burner", || {
        lab::read_pid(&dir.join("burner.pid"))
    }));
    registered(&lab, &dir, &mut launcher, || {
        (lab.sql(
            "SELECT count(*) FROM resource_objects WHERE resource_type='MANAGED_PROCESS'
             AND ownership_level='PROVEN'",
        ) == "1")
            .then_some(())
    });
    lab.shift(PAST_GRACE_MS);
    lab::ticks(&lab.ticks, 5);
    assert_eq!(
        lab.sql(
            "SELECT (SELECT count(*) FROM gc_operations)||'|'||(SELECT count(*) FROM audit_events
             WHERE event_type LIKE 'gc.%' OR event_type IN ('reaper.decision','sweep.process.signal'))"
        ),
        "0|0"
    );
    assert!(burner.alive());
    assert!(lab::read(&dir.join("burner.log")).is_empty());
    assert!(lab::read(&dir.join("agent.log")).is_empty());
    let history = lab::stdout(&lab.arcctl(&["sweep", "history", "--kind", "process"]));
    assert_eq!(history, "No sweep activity recorded.\n");
}

pub fn escalation_withheld() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let changed = lab.orphan("uid-changed", "escalation");
    let gated = lab.orphan("gated", "escalation");
    lab.shift(PAST_GRACE_MS);
    assert_eq!(lab.run()["deleted"], json!(0));
    for orphan in [&changed, &gated] {
        assert_eq!(orphan.log(), "TERM\n");
        assert_eq!(lab.ledger(&orphan.resource), "DELETING|");
    }
    lab.write(&format!(
        "UPDATE resource_births SET uid=uid+1 WHERE resource_id='{}'",
        changed.resource
    ));
    let off = lab.arcctl(&["switch", "set", "sweeper.processes", "off"]);
    assert!(off.status.success(), "{off:?}");

    lab.shift(PAST_GRACE_MS + PAST_TERM_GRACE_MS);
    let result = lab.run();
    assert_eq!(
        (result["deleted"].clone(), result["failed"].clone()),
        (json!(0), json!(2)),
        "{result}"
    );
    assert_eq!(lab.ledger(&changed.resource), "FAILED|identity changed");
    assert_eq!(lab.ledger(&gated.resource), "FAILED|sweeper.processes off");
    for orphan in [&changed, &gated] {
        assert_eq!(lab.signals(&orphan.resource), ["TERM"]);
        assert!(orphan.burner.alive(), "no SIGKILL was sent");
        assert_eq!(orphan.log(), "TERM\n");
    }
}

/// Resumes a stopped daemon on every exit path.
struct Resume(i32);

impl Drop for Resume {
    fn drop(&mut self) {
        // SAFETY: a plain signal to the fixture's own daemon process.
        unsafe { libc::kill(self.0, libc::SIGCONT) };
    }
}

/// The message of a [`registered`] wait that never succeeds.
fn unregistered(lab: &Lab, dir: &Path, launcher: &mut Launcher) -> String {
    let wait = std::panic::AssertUnwindSafe(|| registered(lab, dir, launcher, || None::<()>));
    let panic = std::panic::catch_unwind(wait).expect_err("the wait never succeeds");
    panic.downcast_ref::<String>().cloned().unwrap_or_default()
}

pub fn unmanaged_launch_is_named() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let dir = lab.dir("exited");
    let mut launcher = lab.launch(
        &dir,
        "exited",
        Path::new(lab::AGENT_SHELL),
        &["-c", "exit 3"],
    );
    let message = unregistered(&lab, &dir, &mut launcher);
    assert!(message.starts_with(LAUNCH_NOT_MANAGED), "{message}");
    assert!(message.contains("launch exit: Some("), "{message}");

    // A daemon that answers nothing: the wrapper fails open by design.
    let pid = lab.daemon.process.as_ref().unwrap().child.id() as i32;
    // SAFETY: a plain signal to the fixture's own daemon process.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
    let _resume = Resume(pid);
    let dir = lab.dir("failed-open");
    let script = r#"echo $$ > "$D/agent.tmp"; mv "$D/agent.tmp" "$D/agent.pid"
while :; do sleep 1; done"#;
    let mut launcher = lab.launch(&dir, "open", Path::new(lab::AGENT_SHELL), &["-c", script]);
    let agent = Held::new(lab::until("agent", || {
        lab::read_pid(&dir.join("agent.pid"))
    }));
    let message = unregistered(&lab, &dir, &mut launcher);
    assert!(message.starts_with(LAUNCH_NOT_MANAGED), "{message}");
    assert!(message.contains("TRACKING_UNCERTAIN"), "{message}");
    assert!(agent.alive(), "the failed-open agent still runs");
}
