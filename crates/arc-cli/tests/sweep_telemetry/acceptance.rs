use crate::{
    coordination,
    receiver::Receiver,
    support::{
        checked, configured, counter, events, install_id, set, status, switch, wait_queued,
        wait_status, ENDPOINT,
    },
    sweep_daemon::SweepDaemon,
};
use arc_ipc::{
    governor::{GovernorSwitchKey as Key, SetGovernorSwitchRequest, OPERATION_SET_SWITCH},
    sweep::telemetry::TelemetryEvent,
    Request as IpcRequest, STATUS_OK,
};

/// AT-SWP-21 through built `arcctl` and a real daemon: delivery over TLS to
/// the configured loopback endpoint, three queued events, OFF on the switch
/// route, an empty queue, no event created while OFF and zero requests for
/// anything from before or during OFF. Every received body is decoded
/// strictly and scanned for identifying values. The install id is the same
/// across a restart and new for a fresh HOME.
#[test]
fn at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    let mut daemon = configured(&receiver);
    let initial = status(&daemon);
    assert_eq!(initial["enabled"], true, "{initial}");
    assert_eq!(initial["endpoint_configured"], true, "{initial}");
    // The first cadence tick queues app_started and posts it over TLS.
    let first = receiver.wait_requests(1);
    assert!(events(&first, &daemon)
        .iter()
        .any(|event| matches!(event, TelemetryEvent::AppStarted(_))));
    let id = install_id(&first[0], &daemon);
    wait_queued(&daemon, "delivered events leave the queue", |n| n == 0);

    // Three queued events. A refused post would keep them queued, so the
    // count holds even if another tick fired.
    receiver.set_reply(503);
    for value in ["on", "off", "on"] {
        set(&daemon, "sweeper.dependency_dirs", value);
    }
    assert_eq!(status(&daemon)["queued_events"], 3);
    let at_off = receiver.requests().len();
    set(&daemon, "telemetry.enabled", "off");
    let off = status(&daemon);
    assert_eq!(
        (off["enabled"].clone(), off["queued_events"].clone()),
        (false.into(), 0.into())
    );
    // While OFF no event is created.
    set(&daemon, "sweeper.dependency_dirs", "off");
    set(&daemon, "sweeper.docker_named_volumes", "on");
    assert_eq!(status(&daemon)["queued_events"], 0);
    assert_eq!(receiver.requests().len(), at_off, "no request while OFF");

    // Sync point: ON and a restart guarantee one delivery. Delivery is
    // oldest first, so its first event being the ON change proves nothing
    // from before or during OFF was left to send.
    receiver.set_reply(200);
    set(&daemon, "telemetry.enabled", "on");
    assert_eq!(status(&daemon)["queued_events"], 1);
    daemon.stop();
    // The exit report is written once and never over an existing one, so it
    // is set aside like the other restart fixtures do.
    let _ = std::fs::remove_file(daemon.socket());
    std::fs::remove_file(daemon.fixture.root.join("runtime.json")).unwrap();
    let daemon = daemon.start();
    let all = receiver.wait_requests(at_off + 1);
    let later = events(&all[at_off..], &daemon);
    assert_eq!(later[0], switch(Key::TelemetryEnabled, true), "{later:?}");
    assert!(
        later[1..]
            .iter()
            .all(|event| matches!(event, TelemetryEvent::AppStarted(_))),
        "{later:?}"
    );
    for event in &later {
        if let TelemetryEvent::SwitchChanged(change) = event {
            assert_eq!(
                change.key,
                Key::TelemetryEnabled,
                "sent from OFF: {change:?}"
            );
        }
    }
    events(&all, &daemon); // every received body is scanned
    assert_eq!(
        install_id(&all[at_off], &daemon),
        id,
        "stable across restart"
    );
    wait_queued(&daemon, "the ON batch is delivered", |n| n == 0);
    drop(daemon);

    // A fresh HOME (a reinstall) gets a new install id.
    let fresh = configured(&receiver);
    let all = receiver.wait_requests(at_off + 2);
    assert_ne!(
        install_id(&all[at_off + 1], &fresh),
        id,
        "new for a fresh HOME"
    );
}

/// The desktop bridge's `policy.set_switch` request (the payload
/// `sweep_switch_set` sends) turns telemetry OFF: the queue is discarded
/// and no request follows.
#[test]
fn the_bridge_switch_request_turns_telemetry_off_and_discards_the_queue() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    let daemon = configured(&receiver);
    receiver.wait_requests(1);
    wait_queued(&daemon, "app_started delivered", |n| n == 0);
    receiver.set_reply(503);
    for value in ["off", "on", "off"] {
        set(&daemon, "sweeper.build_artifacts", value);
    }
    assert_eq!(status(&daemon)["queued_events"], 3);
    let before = receiver.requests().len();
    let revision = daemon.json(&["switch", "get", "telemetry.enabled"])["revision"]
        .as_u64()
        .unwrap();
    let request = SetGovernorSwitchRequest {
        key: Key::TelemetryEnabled,
        enabled: false,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "b".repeat(32)),
    };
    let mut stream = std::os::unix::net::UnixStream::connect(daemon.socket()).unwrap();
    let mut ipc = IpcRequest::new("bridge-telemetry-off", OPERATION_SET_SWITCH);
    ipc.payload = serde_json::to_value(&request).unwrap();
    let reply = arc_ipc::exchange(&mut stream, &ipc).unwrap();
    assert_eq!(reply.status, STATUS_OK, "{reply:?}");
    let off = status(&daemon);
    assert_eq!(
        (off["enabled"].clone(), off["queued_events"].clone()),
        (false.into(), 0.into())
    );
    set(&daemon, "sweeper.build_artifacts", "on");
    assert_eq!(status(&daemon)["queued_events"], 0);
    assert_eq!(receiver.requests().len(), before);
    for request in receiver.requests() {
        checked(&request, &daemon);
    }
}

/// An endpoint without its CA file is not configured: events stay queued
/// and no socket is ever opened to the endpoint. The negative is asserted
/// only after the daemon's own counters show that delivery attempts ran and
/// finished (the cadence ticks every 50 ms through the retention seam), so
/// "no accept" is not just "nothing happened yet".
#[test]
fn an_endpoint_without_a_ca_file_opens_no_socket_and_keeps_events_queued() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    let mut daemon = SweepDaemon::prepare()
        .with_env(ENDPOINT, receiver.url())
        .observed()
        .start();
    assert_eq!(status(&daemon)["endpoint_configured"], false);
    // The first tick queues app_started; its delivery attempt follows at once.
    wait_queued(&daemon, "app_started queued", |n| n == 1);
    set(&daemon, "sweeper.dependency_dirs", "on");
    set(&daemon, "sweeper.dependency_dirs", "off");
    // Two finished attempts after the three events were queued.
    let base = counter(&status(&daemon), "attempts");
    let seen = wait_status(&daemon, "two more finished delivery attempts", |s| {
        counter(s, "attempts") >= base + 2
    });
    assert_eq!(counter(&seen, "connects"), 0, "{seen}");
    assert_eq!(seen["queued_events"], 3, "{seen}");
    assert_eq!(receiver.accepted(), 0, "no socket was opened");
    assert!(receiver.requests().is_empty());
    daemon.stop();
    assert_eq!(receiver.accepted(), 0, "no socket was opened");
}
