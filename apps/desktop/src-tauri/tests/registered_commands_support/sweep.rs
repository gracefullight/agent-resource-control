//! Phase 3 Project Sweep roots through the registered `sweep_roots` command
//! (SWP-026 item 7): the `sweep.v1` negotiation against fake peers, and the
//! add / list / pause / resume / remove cycle against a real daemon.
use super::sweep_daemon::{call, switch_get, SweepDaemon};
use super::*;
use arc_ipc::sweep::project::{RootState, RootsResult};

type Frames = Arc<Mutex<Vec<(String, Value)>>>;

fn empty_roots() -> Value {
    json!({"roots":[],"project_roots_enabled":false,"changed":false})
}

/// A peer that records every frame. `advertised` answers `sweep.capabilities`
/// (`None`: an older daemon, `UNSUPPORTED_CAPABILITY`); `sweep.roots` is
/// answered with an empty, valid reply.
fn advertising_peer(count: usize, advertised: Option<Value>) -> (Peer, Frames) {
    let frames = Frames::default();
    let log = frames.clone();
    let peer = Peer::new(count, move |stream, request| {
        let operation = request.operation.clone();
        log.lock()
            .unwrap()
            .push((operation.clone(), request.payload.clone()));
        let response = match (operation.as_str(), &advertised) {
            ("sweep.capabilities", Some(value)) => Response::ok(request.request_id, value.clone()),
            ("sweep.capabilities", None) => {
                Response::error(request.request_id, arc_ipc::ERROR_UNSUPPORTED_CAPABILITY)
            }
            ("sweep.roots", _) => Response::ok(request.request_id, empty_roots()),
            _ => panic!("unexpected operation {operation}"),
        };
        arc_ipc::write_response(stream, &response).unwrap();
    });
    (peer, frames)
}

fn operations(frames: &Frames) -> Vec<String> {
    frames
        .lock()
        .unwrap()
        .iter()
        .map(|(operation, _)| operation.clone())
        .collect()
}

/// Every roots action is preceded by `sweep.capabilities` on its own
/// connection; the roots request that follows is exactly the typed request.
#[test]
fn sweep_roots_registered_command_negotiates_sweep_v1_before_every_sweep_roots_request() {
    let path = "/fixture/project";
    for request in [
        json!({"action":"list"}),
        json!({"action":"add","path":path}),
        json!({"action":"pause","path":path}),
        json!({"action":"resume","path":path}),
        json!({"action":"remove","path":path}),
    ] {
        let (peer, frames) = advertising_peer(2, Some(json!({"capability":"sweep.v1"})));
        let reply = App::new(peer.bridge())
            .invoke("sweep_roots", json!({"request": request}))
            .unwrap();
        assert_eq!(
            reply,
            json!({"data": empty_roots(), "received_at_ms": RECEIVED}),
            "{request}"
        );
        assert_eq!(
            *frames.lock().unwrap(),
            [
                ("sweep.capabilities".to_owned(), Value::Null),
                ("sweep.roots".to_owned(), request.clone())
            ],
            "{request}"
        );
        assert_eq!(peer.requests.load(Ordering::Relaxed), 2);
    }
}

/// A daemon that does not advertise exactly `sweep.v1` never receives a
/// `sweep.roots` frame, for a read and for a mutation alike. Nothing was
/// sent, so even the mutation is not `uncertain`.
#[test]
fn sweep_roots_registered_command_sends_no_sweep_roots_unless_the_daemon_advertises_sweep_v1() {
    let cases = [
        ("older daemon, UNSUPPORTED_CAPABILITY", None, "unsupported"),
        (
            "another capability version",
            Some(json!({"capability":"sweep.v2"})),
            "unsupported",
        ),
        ("empty advertisement", Some(json!({})), "invalid_reply"),
        (
            "unknown field",
            Some(json!({"capability":"sweep.v1","extra":true})),
            "invalid_reply",
        ),
        (
            "capability of the wrong type",
            Some(json!({"capability":1})),
            "invalid_reply",
        ),
        (
            "advertisement is not an object",
            Some(json!(["sweep.v1"])),
            "invalid_reply",
        ),
    ];
    for (label, advertised, code) in cases {
        for request in [
            json!({"action":"list"}),
            json!({"action":"add","path":"/fixture/project"}),
        ] {
            let (peer, frames) = advertising_peer(2, advertised.clone());
            let failure = App::new(peer.bridge())
                .invoke("sweep_roots", json!({"request": request}))
                .unwrap_err();
            assert_eq!(failure, error(code, false), "{label}: {request}");
            assert_eq!(operations(&frames), ["sweep.capabilities"], "{label}");
            assert_eq!(peer.requests.load(Ordering::Relaxed), 1, "{label}");
        }
    }
}

/// A request the bridge refuses itself reaches no socket at all, so it is
/// not negotiated either.
#[test]
fn sweep_roots_registered_command_refuses_a_relative_path_before_any_negotiation() {
    let (peer, frames) = advertising_peer(1, Some(json!({"capability":"sweep.v1"})));
    let failure = App::new(peer.bridge())
        .invoke(
            "sweep_roots",
            json!({"request": {"action":"add","path":"relative/project"}}),
        )
        .unwrap_err();
    assert_eq!(failure, error("invalid_request", false));
    assert!(operations(&frames).is_empty());
    assert_eq!(peer.requests.load(Ordering::Relaxed), 0);
}

/// The reply's roots as sorted `(path, state)` pairs.
fn listed(result: &RootsResult) -> Vec<(String, RootState)> {
    let mut roots: Vec<_> = result
        .roots
        .iter()
        .map(|root| (root.path.clone(), root.state))
        .collect();
    roots.sort_by(|a, b| a.0.cmp(&b.0));
    roots
}

fn roots(app: &App, request: Value) -> RootsResult {
    call(app, "sweep_roots", json!({ "request": request }))
}

fn project_roots_switch(app: &App) -> bool {
    switch_get(app, "sweeper.project_roots").enabled
}

/// SWP-026 item 7 against a real daemon: the registered command registers,
/// lists, pauses, resumes and removes fixture folders. The reply and the
/// derived `sweeper.project_roots` switch agree after every step: ON with
/// the first root, still ON while any root remains (paused included), OFF
/// after the last is removed. The daemon's own advertisement is what the
/// bridge negotiates.
#[test]
fn sweep_roots_registered_command_adds_lists_pauses_resumes_and_removes_through_the_real_daemon() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());
    let (first, second) = (
        daemon.directory("first-root"),
        daemon.directory("second-root"),
    );

    let witness = arc_ipc::exchange(
        &mut daemon.fixture.connect(),
        &Request::new("sweep-capabilities-witness", "sweep.capabilities"),
    )
    .unwrap();
    assert_eq!(witness.status, "ok");
    assert_eq!(
        arc_ipc::sweep::decode_capabilities(witness.result.as_ref().unwrap()),
        Ok(arc_ipc::sweep::SweepCapabilities::supported())
    );

    // Nothing registered: OFF, and a list changes nothing.
    let empty = roots(&app, json!({"action":"list"}));
    assert_eq!(
        (
            empty.roots.len(),
            empty.project_roots_enabled,
            empty.changed
        ),
        (0, false, false)
    );
    assert!(!project_roots_switch(&app));

    // The first root turns the derived switch ON.
    let added = roots(&app, json!({"action":"add","path":first}));
    assert_eq!((added.project_roots_enabled, added.changed), (true, true));
    assert_eq!(listed(&added), [(first.clone(), RootState::Active)]);
    assert!(added.roots[0].registered_at_ms > 0);
    assert!(project_roots_switch(&app));

    // A second root coexists; registering the first again changes nothing.
    let mut both = vec![
        (first.clone(), RootState::Active),
        (second.clone(), RootState::Active),
    ];
    both.sort_by(|a, b| a.0.cmp(&b.0));
    let added = roots(&app, json!({"action":"add","path":second}));
    assert_eq!((listed(&added), added.changed), (both.clone(), true));
    let again = roots(&app, json!({"action":"add","path":first}));
    assert_eq!((listed(&again), again.changed), (both.clone(), false));

    // Pause keeps the root registered; a repeat is a no-op; list agrees.
    let mut paused = vec![
        (first.clone(), RootState::Paused),
        (second.clone(), RootState::Active),
    ];
    paused.sort_by(|a, b| a.0.cmp(&b.0));
    let reply = roots(&app, json!({"action":"pause","path":first}));
    assert_eq!(
        (listed(&reply), reply.project_roots_enabled, reply.changed),
        (paused.clone(), true, true)
    );
    let reply = roots(&app, json!({"action":"pause","path":first}));
    assert_eq!((listed(&reply), reply.changed), (paused.clone(), false));
    let reply = roots(&app, json!({"action":"list"}));
    assert_eq!(
        (listed(&reply), reply.project_roots_enabled, reply.changed),
        (paused, true, false)
    );

    // Resume restores it.
    let reply = roots(&app, json!({"action":"resume","path":first}));
    assert_eq!((listed(&reply), reply.changed), (both, true));

    // Removing one root keeps the switch ON; removing the last turns it OFF.
    let reply = roots(&app, json!({"action":"remove","path":first}));
    assert_eq!(
        (listed(&reply), reply.project_roots_enabled, reply.changed),
        (vec![(second.clone(), RootState::Active)], true, true)
    );
    assert!(project_roots_switch(&app));
    let reply = roots(&app, json!({"action":"remove","path":second}));
    assert_eq!(
        (
            reply.roots.len(),
            reply.project_roots_enabled,
            reply.changed
        ),
        (0, false, true)
    );
    assert!(!project_roots_switch(&app));

    // The derived switch follows the roots only: the switch command refuses it.
    let refused = app.invoke(
        "sweep_switch_set",
        json!({"request": {
            "key": "sweeper.project_roots",
            "enabled": true,
            "expected_revision": 0,
            "mutation_id": format!("0-{}", "a".repeat(32)),
        }}),
    );
    assert_eq!(refused, Err(error("invalid_request", false)));
    assert!(!project_roots_switch(&app));
}
