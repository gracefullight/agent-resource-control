//! An older daemon that still advertises `sweep.v1` and serves the Phase 3
//! operations it knew (capabilities, roots, run), but answers the headless
//! operations as any unknown operation (`UNSUPPORTED_CAPABILITY`). Both scan
//! forms and the inventory report `SWEEP_UNSUPPORTED` and send only their own
//! operation, never a destructive `sweep.run`, while the existing roots and
//! `run --now` forms keep working against it.
use crate::{child_watchdog, instrumentation};
use arc_ipc::{sweep as wire, Request, Response};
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

fn reply(request: &Request) -> Response {
    let ok = |value: Value| Response::ok(request.request_id.clone(), value);
    match request.operation.as_str() {
        wire::OPERATION_CAPABILITIES => ok(json!(wire::SweepCapabilities::supported())),
        wire::OPERATION_ROOTS => {
            ok(json!({"roots": [], "project_roots_enabled": false, "changed": false}))
        }
        wire::OPERATION_RUN => ok(json!(wire::RunResult::default())),
        _ => Response::error(
            request.request_id.clone(),
            arc_ipc::ERROR_UNSUPPORTED_CAPABILITY.to_owned(),
        ),
    }
}

/// The scripted peer; its serving thread is joined on drop.
struct Peer {
    root: PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Peer {
    fn start() -> Self {
        let root = PathBuf::from(format!(
            "/tmp/arc-shp-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let listener = UnixListener::bind(root.join("s")).unwrap();
        let (seen, stop) = (
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(AtomicBool::new(false)),
        );
        let thread = {
            let (seen, stop) = (seen.clone(), stop.clone());
            thread::spawn(move || {
                while let Ok((mut stream, _)) = listener.accept() {
                    if stop.load(Ordering::Acquire) {
                        return;
                    }
                    let timeout = Some(Duration::from_secs(60));
                    stream.set_read_timeout(timeout).unwrap();
                    stream.set_write_timeout(timeout).unwrap();
                    let Ok(request) = arc_ipc::read_message::<_, Request>(&mut stream) else {
                        continue;
                    };
                    seen.lock().unwrap().push(request.operation.clone());
                    let _ = arc_ipc::write_response(&mut stream, &reply(&request));
                }
            })
        };
        Self {
            root,
            seen,
            stop,
            thread: Some(thread),
        }
    }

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
        let _ = UnixStream::connect(self.root.join("s"));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if !thread::panicking() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

#[test]
fn an_older_sweep_v1_daemon_reports_scan_and_inventory_unsupported_without_a_destructive_fallback()
{
    let peer = Peer::start();
    for (args, sent) in [
        (&["sweep", "scan", "--json"][..], &["sweep.scan"][..]),
        (&["sweep", "scan", "--kind", "project"], &["sweep.scan"]),
        (&["sweep", "run", "--scan-only", "--json"], &["sweep.scan"]),
        (
            &["sweep", "run", "--scan-only", "--now", "--kind", "docker"],
            &["sweep.scan"],
        ),
        (&["sweep", "inventory"], &["sweep.inventory"]),
        (
            &[
                "sweep",
                "inventory",
                "--kind",
                "docker",
                "--limit",
                "5",
                "--json",
            ],
            &["sweep.inventory"],
        ),
    ] {
        let output = peer.arcctl(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "SWEEP_UNSUPPORTED\n",
            "{args:?}"
        );
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
        assert_eq!(peer.take(), sent, "{args:?}");
    }
    // The forms that older daemon serves keep working.
    let output = peer.arcctl(&["sweep", "roots", "list", "--json"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        peer.take(),
        [wire::OPERATION_CAPABILITIES, wire::OPERATION_ROOTS]
    );
    let output = peer.arcctl(&["sweep", "run", "--now", "--kind", "project", "--json"]);
    assert!(output.status.success(), "{output:?}");
    let line: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(line["kind"], "project", "{line}");
    assert_eq!(line["result"], json!(wire::RunResult::default()), "{line}");
    assert_eq!(peer.take(), [wire::OPERATION_RUN]);
}
