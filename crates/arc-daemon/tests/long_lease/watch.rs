//! TRF-019 items 12 and 15: the WATCH start-rate hold through the existing
//! bucket (`ARC_TRAFFIC_START_RATE_PER_MINUTE` / `ARC_TRAFFIC_START_BURST`,
//! class `watch`), its reason in SQLite and `arcctl job diagnostics`, its
//! later grant, and cancellation of a held start.
use crate::{
    common::{assert_released_once, jobs, permits, record, Env, Held},
    fixture::{decisions, diagnostics, diagnostics_json, job_of, START_BURST, START_RATE},
    journey::{eventually, output_with_input, queue_state, starts},
    runtime::{child_watchdog, OwnedChild},
};
use std::process::Stdio;

/// One WATCH start at once, then one every 3 s.
const INTERVAL_MS: i64 = 3_000;

/// Spawn a WATCH start that must be held by the bucket and wait until it is
/// QUEUED with the start-rate decision recorded; returns it and its job.
fn held_start(env: &Env, argv: &[&str], name: &str) -> (OwnedChild, String) {
    let mut command = env.exec(argv, "success", &env.marker(name));
    let mut child = OwnedChild::new(command.stderr(Stdio::null()).spawn().unwrap());
    let db = env.db();
    let pid = child.id();
    let mut job = None;
    eventually("the WATCH start-rate hold", || {
        if let Some(status) = child.try_wait().unwrap() {
            panic!("{name} ended before it was observed held: {status:?}");
        }
        if queue_state(&db, pid).as_deref() != Some("QUEUED") {
            return false;
        }
        let id = job_of(&db, pid);
        let held = decisions(&db, &id)
            .last()
            .is_some_and(|(kind, reason, _, key)| {
                (kind.as_str(), reason.as_str()) == ("wait", "fifo")
                    && key.starts_with("[\"start_rate\"")
                    && key.contains("\"WATCH\"")
            });
        job = Some(id);
        held
    });
    (child, job.unwrap())
}

pub fn beyond_the_burst_is_queued_then_granted_and_cancel_starts_nothing() {
    let env = Env::start(
        &[(START_RATE, "watch=20"), (START_BURST, "watch=1")],
        &["tsc", "cargo"],
    );
    let db = env.db();

    // The first watcher takes the only token and keeps running.
    let first = Held::spawn(
        env.exec(&["tsc", "--watch"], "tty", &env.marker("first")),
        env.marker("first"),
        "first watcher started",
    );
    let granted = permits(&db, "WATCH");
    assert_eq!(granted.len(), 1, "{granted:?}");
    let token_at = granted[0].2 + INTERVAL_MS;

    // The next start finds its window free but no token: QUEUED, no permit,
    // no child, and the start-rate reason readable in SQLite.
    let (mut second, job) = held_start(&env, &["tsc", "-w"], "second");
    assert_eq!(permits(&db, "WATCH").len(), 1, "a held start has no permit");
    assert_eq!(starts(&env.marker("second")), 0);
    let stored = jobs(&db, "WATCH");
    assert_eq!(stored[1].1, record("WATCH", "TSC_WATCH"), "{stored:?}");

    // `arcctl job diagnostics`: the exact WATCH record, QUEUED without a
    // permit, the raw start-rate reason and the token time from daemon state.
    let document = diagnostics_json(&env.f, &env.s, &job);
    assert_eq!(
        document["classification"]["classification"], "WATCH",
        "{document}"
    );
    assert_eq!(document["admission"]["state"], "QUEUED", "{document}");
    assert_eq!(document["admission"]["permit_active"], false, "{document}");
    let history = &document["decision_history"];
    let last = history["decisions"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&last["kind"], &last["reason"]),
        (&"wait".into(), &"start_rate".into())
    );
    assert_eq!(history["expected_schedule_ms"], token_at, "{document}");
    let text = diagnostics(&env.f, &env.s, &job, false);
    assert!(text.contains("Classification: WATCH\n"), "{text}");
    assert!(text.contains("wait start_rate"), "{text}");

    // A BUILD is granted and runs while the watcher start is held.
    assert_eq!(queue_state(&db, second.id()).as_deref(), Some("QUEUED"));
    let built = output_with_input(
        &mut env.exec(&["cargo", "build"], "success", &env.marker("build")),
        b"",
        "build beside a held watcher",
    );
    assert!(built.status.success(), "{built:?}");
    let build_permit = permits(&db, "BUILD")[0].clone();

    // Its own poll is granted once the token is due: one permit, one start.
    let status = child_watchdog::wait_child(&mut second.child, "held watcher").unwrap();
    assert!(status.success(), "{status:?}");
    assert_eq!(starts(&env.marker("second")), 1, "the held start ran once");
    let watch = permits(&db, "WATCH");
    assert_eq!(watch.len(), 2, "{watch:?}");
    assert_eq!(watch[1].0, job);
    assert!(
        watch[1].2 >= token_at,
        "granted before its token: {watch:?}"
    );
    assert!(
        build_permit.2 < watch[1].2,
        "the build did not wait for the watcher"
    );
    let held = decisions(&db, &job)
        .iter()
        .filter(|(_, _, _, key)| key.starts_with("[\"start_rate\""))
        .count();
    assert_eq!(held, 1, "repeated polls of one hold record it once");

    // A third start is held behind the second one's token; its caller
    // cancels it: it never starts and never takes a permit.
    let (mut third, cancelled) = held_start(&env, &["tsc", "--watch"], "third");
    let pid = third.id();
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGINT) }, 0);
    let status = child_watchdog::wait_child(&mut third.child, "cancelled watcher").unwrap();
    assert!(!status.success(), "{status:?}");
    eventually("the held start cancelled", || {
        queue_state(&db, pid).as_deref() == Some("CANCELLED")
    });
    assert_eq!(
        starts(&env.marker("third")),
        0,
        "a cancelled start never runs"
    );
    assert!(
        permits(&db, "WATCH")
            .iter()
            .all(|permit| permit.0 != cancelled),
        "a cancelled start writes no permit"
    );

    first.release("first watcher");
    eventually("every WATCH lease released", || {
        permits(&db, "WATCH")
            .iter()
            .all(|permit| permit.1 == "RELEASED")
    });
    assert_released_once(&db, "WATCH", 2);
    assert_released_once(&db, "BUILD", 1);
    drop(db);
    env.finish();
}
