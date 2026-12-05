use crate::{
    child_watchdog, coordination, instrumentation,
    receiver::Receiver,
    support::{counter, events, set, status, switch, wait_queued, wait_status, wired, INTERVAL},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::{
    governor::{
        GovernorMutationResult, GovernorSwitchKey as Key, SetGovernorSwitchRequest,
        OPERATION_SET_SWITCH,
    },
    sweep::telemetry::TelemetryEvent,
    Request as IpcRequest, STATUS_OK,
};
use std::{
    os::unix::net::UnixStream,
    process::{Command, Stdio},
};

/// A read-only query of the daemon's database, one row per line.
fn sql(daemon: &SweepDaemon, query: &str) -> String {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", "/usr/bin:/bin")
        .arg("-readonly")
        .arg(&daemon.fixture.database)
        .arg(query)
        .stdin(Stdio::null());
    instrumentation::forward(&mut command);
    let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// One sweep switch the producer loop flips on the real switch route.
struct Flip {
    key: Key,
    enabled: bool,
    revision: u64,
}

/// The bridge's `policy.set_switch` request on a fresh connection: a real
/// producer that spawns no process. Every request is a committed change.
fn flip(daemon: &SweepDaemon, state: &mut Flip, n: u64) {
    let request = SetGovernorSwitchRequest {
        key: state.key,
        enabled: !state.enabled,
        expected_revision: state.revision,
        mutation_id: format!("{}-{n:032x}", state.revision),
    };
    let mut stream = UnixStream::connect(daemon.socket()).unwrap();
    let mut ipc = IpcRequest::new(format!("cap-{n}"), OPERATION_SET_SWITCH);
    ipc.payload = serde_json::to_value(&request).unwrap();
    let reply = arc_ipc::exchange(&mut stream, &ipc).unwrap();
    assert_eq!(reply.status, STATUS_OK, "{reply:?}");
    let result: GovernorMutationResult = serde_json::from_value(reply.result.unwrap()).unwrap();
    assert!(
        matches!(
            result,
            GovernorMutationResult::Committed { changed: true, .. }
        ),
        "{result:?}"
    );
    state.enabled = !state.enabled;
    state.revision += 1;
}

fn start_flip(daemon: &SweepDaemon, key: Key) -> Flip {
    let read = daemon.json(&["switch", "get", key.as_str()]);
    Flip {
        key,
        enabled: read["enabled"].as_bool().unwrap(),
        revision: read["revision"].as_u64().unwrap(),
    }
}

/// With no endpoint the queue holds at most 256 events: past the cap, driven
/// by real committed switch changes, the oldest are evicted first and the
/// survivors are exactly the newest 256, in order. Each committed change
/// also writes exactly one `policy.changed` row, and for
/// `telemetry.enabled` a no-op set writes none.
#[test]
fn the_queue_evicts_the_oldest_first_and_each_telemetry_change_is_one_audit_row() {
    let _serial = coordination::serial();
    // A cadence that never ticks: only the producers below create events.
    let daemon = SweepDaemon::prepare().with_env(INTERVAL, "3600000").start();
    let idle = status(&daemon);
    assert_eq!(idle["endpoint_configured"], false, "{idle}");
    assert_eq!(idle["queued_events"], 0, "{idle}");

    let mut flips = [
        Key::SweeperDependencyDirs,
        Key::SweeperBuildArtifacts,
        Key::SweeperDocker,
    ]
    .map(|key| start_flip(&daemon, key));
    let total: u64 = 256 + 20;
    let mut expected = Vec::new();
    for n in 0..total {
        let state = &mut flips[n as usize % 3];
        flip(&daemon, state, n);
        expected.push(switch(state.key, state.enabled));
    }
    let full = status(&daemon);
    assert_eq!(full["queued_events"], 256, "{full}");
    // The storage read behind the status: ids ascend without a gap, and the
    // rows are the newest 256 events in the order they were produced.
    let ids = sql(
        &daemon,
        "SELECT min(id)||' '||max(id)||' '||count(*) FROM telemetry_queue",
    );
    let (low, high, count): (u64, u64, u64) = {
        let parts: Vec<u64> = ids.split_whitespace().map(|p| p.parse().unwrap()).collect();
        (parts[0], parts[1], parts[2])
    };
    assert_eq!((count, high - low + 1), (256, 256), "contiguous: {ids}");
    let rows = sql(
        &daemon,
        "SELECT props_json FROM telemetry_queue ORDER BY id",
    );
    let queued: Vec<TelemetryEvent> = rows
        .lines()
        .map(|line| {
            let props = serde_json::from_str(line).unwrap();
            TelemetryEvent::decode("switch_changed", &props).unwrap()
        })
        .collect();
    assert_eq!(
        queued,
        expected[expected.len() - 256..],
        "oldest evicted first"
    );
    assert_eq!(queued[0], expected[20], "the first 20 events were evicted");
    // One audit row per committed change.
    assert_eq!(
        sql(
            &daemon,
            "SELECT count(*) FROM audit_events WHERE event_type='policy.changed' AND entity_id LIKE 'sweeper.%'"
        ),
        format!("{total}\n")
    );

    // `telemetry.enabled`: one row per committed change, none for a no-op.
    let audit = |daemon: &SweepDaemon| {
        sql(
            daemon,
            "SELECT json_extract(payload_redacted_json,'$.after.enabled') FROM audit_events
             WHERE event_type='policy.changed' AND entity_id='telemetry.enabled' ORDER BY rowid",
        )
    };
    assert_eq!(audit(&daemon), "");
    set(&daemon, "telemetry.enabled", "off");
    assert_eq!(audit(&daemon), "0\n");
    assert_eq!(
        status(&daemon)["queued_events"],
        0,
        "OFF discards the queue"
    );
    set(&daemon, "telemetry.enabled", "off");
    assert_eq!(audit(&daemon), "0\n", "a no-op set writes no row");
    set(&daemon, "telemetry.enabled", "on");
    assert_eq!(audit(&daemon), "0\n1\n");
    assert_eq!(
        status(&daemon)["queued_events"],
        1,
        "the ON change is queued"
    );
    set(&daemon, "telemetry.enabled", "off");
    set(&daemon, "telemetry.enabled", "on");
    set(&daemon, "telemetry.enabled", "on");
    assert_eq!(audit(&daemon), "0\n1\n0\n1\n");
    let rows = sql(
        &daemon,
        "SELECT props_json FROM telemetry_queue ORDER BY id",
    );
    let props = serde_json::from_str(rows.trim()).unwrap();
    assert_eq!(
        TelemetryEvent::decode("switch_changed", &props),
        Some(switch(Key::TelemetryEnabled, true)),
        "{rows}"
    );
}

/// OFF committed while a send is staged. The receiver accepts the daemon's
/// connection and holds it unserved, so the daemon has read its batch and
/// connected but has written nothing. OFF commits through `arcctl`, the
/// receiver is released, and the daemon's own counters show the staged send
/// was cancelled (one finished attempt, one cancellation, no accepted
/// event): the receiver got no request, the connection ended without a
/// request head, the queue is empty, and nothing follows through further
/// attempts, until ON. A second staged send survives an OFF and an ON in
/// between only as the newest event: the stale batch is never written.
#[test]
fn off_while_a_send_is_staged_cancels_it_before_any_byte_is_written() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    receiver.hold();
    let daemon = wired(&receiver).observed().start();

    // Staged: connected and held; app_started is read into the batch.
    receiver.wait_until("the daemon connects", |_, accepted, _| accepted >= 1);
    let staged = status(&daemon);
    assert_eq!(staged["queued_events"], 1, "{staged}");
    assert_eq!(
        [
            ("attempts", 0),
            ("connects", 1),
            ("sent_events", 0),
            ("cancelled", 0)
        ]
        .map(|(name, value)| counter(&staged, name) == value),
        [true; 4],
        "{staged}"
    );
    set(&daemon, "telemetry.enabled", "off");
    assert_eq!(status(&daemon)["queued_events"], 0);
    receiver.release();

    // The opportunity occurred: the daemon looked again and dropped the send.
    let dropped = wait_status(&daemon, "the staged send is cancelled", |s| {
        counter(s, "cancelled") >= 1 && counter(s, "attempts") >= 1
    });
    assert_eq!(counter(&dropped, "connects"), 1, "{dropped}");
    assert_eq!(counter(&dropped, "sent_events"), 0, "{dropped}");
    receiver.wait_until("the cancelled connection ends", |_, _, aborted| {
        aborted >= 1
    });
    assert!(receiver.requests().is_empty(), "no request, no body");

    // And nothing follows: more finished attempts while OFF, no new event.
    set(&daemon, "sweeper.dependency_dirs", "on");
    let base = counter(&dropped, "attempts");
    let quiet = wait_status(&daemon, "three more attempts while OFF", |s| {
        counter(s, "attempts") >= base + 3
    });
    assert_eq!(quiet["queued_events"], 0, "{quiet}");
    assert_eq!(counter(&quiet, "connects"), 1, "{quiet}");
    assert_eq!(receiver.accepted(), 1, "no second connection");
    assert!(receiver.requests().is_empty());

    // A second staged send, with OFF and ON committed while it is held.
    receiver.hold();
    set(&daemon, "telemetry.enabled", "on");
    receiver.wait_until("the ON event is staged", |_, accepted, _| accepted >= 2);
    set(&daemon, "telemetry.enabled", "off");
    set(&daemon, "telemetry.enabled", "on");
    assert_eq!(status(&daemon)["queued_events"], 1, "only the newest ON");
    receiver.release();
    receiver.wait_until("the newest event arrives", |requests, _, _| {
        !requests.is_empty()
    });
    wait_queued(&daemon, "delivered", |n| n == 0);
    let base = counter(&status(&daemon), "attempts");
    let after = wait_status(&daemon, "three more attempts after delivery", |s| {
        counter(s, "attempts") >= base + 3
    });
    let requests = receiver.requests();
    assert_eq!(requests.len(), 1, "the stale batch was not written");
    assert_eq!(
        events(&requests, &daemon),
        [switch(Key::TelemetryEnabled, true)]
    );
    assert_eq!(counter(&after, "cancelled"), 2, "{after}");
    assert_eq!(counter(&after, "sent_events"), 1, "{after}");
}
