//! The roots client negotiates `sweep.capabilities` before it sends any
//! `sweep.roots` request, through built `arcctl` and a scripted IPC peer on
//! the explicit socket path (`ARC_SOCKET_PATH`) that records every operation
//! it receives. The real daemon path is covered by the other targets, where
//! every roots flow passes through the same negotiation.
use crate::{child_watchdog, coordination, instrumentation};
use arc_ipc::{Request, Response};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// What the peer answers to `sweep.capabilities`.
#[derive(Clone)]
enum Advertisement {
    Result(Value),
    Error(&'static str),
}

/// A scripted daemon: owner-only socket directory, one connection at a time,
/// every received operation recorded as `operation` or `sweep.roots:<action>`.
struct Peer {
    root: PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Peer {
    fn start(advertisement: Advertisement) -> Self {
        let root = PathBuf::from(format!(
            "/tmp/arc-sn-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let listener = UnixListener::bind(root.join("s")).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (seen, stop) = (seen.clone(), stop.clone());
            thread::spawn(move || serve(&listener, &advertisement, &seen, &stop))
        };
        Self {
            root,
            seen,
            stop,
            thread: Some(thread),
        }
    }

    /// The operations received since the last call.
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }

    fn arcctl(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &self.root)
            .env("PATH", "/usr/bin:/bin")
            .env(arc_core::ARC_SOCKET_PATH, self.root.join("s"))
            .current_dir(&self.root)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        child_watchdog::output(&mut command, &format!("arcctl {}", args.join(" "))).unwrap()
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Wake the blocking accept so the serving thread observes `stop`.
        let _ = UnixStream::connect(self.root.join("s"));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // A failing test keeps its fixture directory for diagnosis.
        if !thread::panicking() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn serve(
    listener: &UnixListener,
    advertisement: &Advertisement,
    seen: &Mutex<Vec<String>>,
    stop: &AtomicBool,
) {
    loop {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        if stop.load(Ordering::Acquire) {
            return;
        }
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let Ok(request) = arc_ipc::read_message::<_, Request>(&mut stream) else {
            continue;
        };
        let action = request.payload["action"].as_str().unwrap_or_default();
        seen.lock().unwrap().push(match request.operation.as_str() {
            "sweep.roots" => format!("sweep.roots:{action}"),
            other => other.to_owned(),
        });
        let response = match (request.operation.as_str(), advertisement) {
            ("sweep.capabilities", Advertisement::Result(value)) => {
                Response::ok(&request.request_id, value.clone())
            }
            ("sweep.capabilities", Advertisement::Error(code)) => {
                Response::error(request.request_id.clone(), code.to_string())
            }
            ("sweep.roots", _) => Response::ok(&request.request_id, roots_reply(&request)),
            ("policy.get_switch", _) => Response::ok(
                &request.request_id,
                json!({"switch": {
                    "key": request.payload["key"], "enabled": false, "revision": 0
                }}),
            ),
            _ => Response::error(request.request_id.clone(), "INVALID_REQUEST"),
        };
        let _ = arc_ipc::write_response(&mut stream, &response);
    }
}

fn roots_reply(request: &Request) -> Value {
    let added = request.payload["action"] == "add";
    let roots = if added {
        json!([{"path": request.payload["path"], "state": "active", "registered_at_ms": 1}])
    } else {
        json!([])
    };
    json!({
        "roots": roots,
        "project_roots_enabled": added,
        "changed": request.payload["action"] != "list"
    })
}

fn actions(folder: &str) -> Vec<Vec<&str>> {
    vec![
        vec!["sweep", "roots", "list"],
        vec!["sweep", "roots", "add", folder],
        vec!["sweep", "roots", "remove", folder],
        vec!["sweep", "roots", "pause", folder],
        vec!["sweep", "roots", "resume", folder],
    ]
}

/// A daemon that advertises exactly `sweep.v1` is asked first, once per
/// command, and only then receives its `sweep.roots` requests (and, for
/// `add`, the notice's switch read) for every action including `list`.
#[test]
fn roots_commands_negotiate_sweep_v1_before_their_first_roots_request() {
    let _serial = coordination::serial();
    let peer = Peer::start(Advertisement::Result(json!({"capability": "sweep.v1"})));
    let folder = peer.root.to_str().unwrap().to_owned();
    for args in actions(&folder) {
        let output = peer.arcctl(&args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        let action = args[2];
        let expected: Vec<String> = if action == "add" {
            [
                "sweep.capabilities",
                "sweep.roots:list",
                "policy.get_switch",
                "sweep.roots:add",
            ]
            .map(str::to_owned)
            .to_vec()
        } else {
            vec![
                "sweep.capabilities".to_owned(),
                format!("sweep.roots:{action}"),
            ]
        };
        assert_eq!(peer.take(), expected, "{args:?}");
    }
}

/// An unsupported version, an older daemon's `UNSUPPORTED_CAPABILITY` and
/// malformed advertisements all stop every roots action before any
/// `sweep.roots` (or switch) request: the peer only ever sees the
/// capabilities question, and the owner gets an actionable error.
#[test]
fn an_unsupported_or_invalid_advertisement_cannot_reach_a_roots_request() {
    let _serial = coordination::serial();
    let advertisements = [
        (
            "other version",
            Advertisement::Result(json!({"capability": "sweep.v2"})),
        ),
        (
            "older daemon",
            Advertisement::Error(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY),
        ),
        (
            "wrong type",
            Advertisement::Result(json!({"capability": 1})),
        ),
        (
            "extra field",
            Advertisement::Result(json!({"capability": "sweep.v1", "extra": true})),
        ),
        ("not an object", Advertisement::Result(json!([]))),
    ];
    for (label, advertisement) in advertisements {
        let peer = Peer::start(advertisement);
        let folder = peer.root.to_str().unwrap().to_owned();
        for args in actions(&folder) {
            let output = peer.arcctl(&args);
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            assert!(!output.status.success(), "{label} {args:?}: {output:?}");
            assert!(
                stderr.starts_with("SWEEP_UNSUPPORTED\n")
                    && stderr.contains("sweep.v1")
                    && stderr.contains("restart the daemon"),
                "{label} {args:?}: {stderr}"
            );
            assert!(
                output.stdout.is_empty(),
                "no notice or listing is printed: {label} {args:?}: {output:?}"
            );
            assert_eq!(
                peer.take(),
                ["sweep.capabilities"],
                "{label} {args:?}: nothing but the capabilities question"
            );
        }
    }
}
