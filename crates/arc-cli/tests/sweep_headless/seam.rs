//! Contract seam of the headless lane: the legacy `sweep run --now` output
//! is unchanged on a real daemon, and every new headless form sends only its
//! own operation, so a daemon that does not serve it (as an older daemon
//! answers any unknown operation: `UNSUPPORTED_CAPABILITY`) is reported as
//! `SWEEP_UNSUPPORTED` and never receives `sweep.run`.
use crate::{child_watchdog, coordination, instrumentation, sweep_daemon::SweepDaemon};
use arc_ipc::{Request, Response};
use serde_json::json;
use std::{
    fs,
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// A scripted older daemon: it records each operation and answers every one
/// with `UNSUPPORTED_CAPABILITY`. The serving thread is joined on drop.
struct OlderPeer {
    root: PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl OlderPeer {
    fn start() -> Self {
        let root = PathBuf::from(format!(
            "/tmp/arc-sh-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let listener = UnixListener::bind(root.join("s")).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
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
                    let response = Response::error(
                        request.request_id,
                        arc_ipc::ERROR_UNSUPPORTED_CAPABILITY.to_owned(),
                    );
                    let _ = arc_ipc::write_response(&mut stream, &response);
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

impl Drop for OlderPeer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Wake the blocking accept so the serving thread observes `stop`.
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
fn headless_seam_legacy_run_is_unchanged_and_an_older_daemon_never_receives_a_run() {
    let _serial = coordination::serial();
    {
        let daemon = SweepDaemon::prepare().start();
        // With no registered folder, the legacy JSON line keeps its exact shape.
        let output = daemon.arcctl(&["sweep", "run", "--now", "--kind", "project", "--json"]);
        assert!(output.status.success(), "{output:?}");
        let line: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            line,
            json!({"kind": "project", "result": {"repositories": 0, "candidates": 0,
                "protected": 0, "deleted": 0, "failed": 0, "reclaimed_bytes": 0,
                "scan_only": false}})
        );
        // `run` still needs `--now` unless it is the scan-only form.
        let output = daemon.arcctl(&["sweep", "run", "--kind", "project"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
    }
    let peer = OlderPeer::start();
    for (args, operation) in [
        (&["sweep", "scan"][..], "sweep.scan"),
        (
            &["sweep", "scan", "--kind", "docker", "--json"],
            "sweep.scan",
        ),
        (&["sweep", "run", "--scan-only"], "sweep.scan"),
        (
            &["sweep", "run", "--scan-only", "--now", "--kind", "project"],
            "sweep.scan",
        ),
        (&["sweep", "inventory", "--json"], "sweep.inventory"),
        (&["sweep", "metrics", "--json"], "sweep.metrics"),
    ] {
        let output = peer.arcctl(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "SWEEP_UNSUPPORTED\n",
            "{args:?}"
        );
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
        assert_eq!(peer.take(), [operation], "{args:?}");
    }
}

#[test]
fn fixture_rejects_daemon_built_for_a_different_checkout_of_the_same_sources() {
    use crate::sweep_daemon::{build_identity, daemon_binary, verify_daemon};

    fn copy_inputs(from: &Path, to: &Path) {
        if from.is_dir() {
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                copy_inputs(&entry.path(), &to.join(entry.file_name()));
            }
        } else {
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(from, to).unwrap();
            let modified = fs::metadata(from).unwrap().modified().unwrap();
            fs::File::options()
                .write(true)
                .open(to)
                .unwrap()
                .set_modified(modified)
                .unwrap();
            assert_eq!(fs::metadata(to).unwrap().modified().unwrap(), modified);
        }
    }

    let binary = daemon_binary();
    let copy = crate::native::Fixture::with_binary(binary.clone());
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    for input in build_identity::inputs(&source) {
        copy_inputs(
            &input,
            &copy.root.join(input.strip_prefix(&source).unwrap()),
        );
    }
    assert_eq!(
        verify_daemon(&binary, &copy.root),
        Err("daemon build identity does not match this workspace's current inputs".into())
    );
}
