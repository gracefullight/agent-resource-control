//! A real resident daemon and the built `arcctl` for the Phase 3 sweep
//! targets (contract, wave 1; shared by Lanes A, B and C read-only).
//!
//! Every process gets a cleared environment, the fixture's temporary HOME,
//! an explicit PATH (`<fixture>/bin:/usr/bin:/bin`), explicit socket and
//! database paths, only the extra configuration the test names (for
//! example `ARC_DOCKER_PATH`, `ARC_TELEMETRY_ENDPOINT`,
//! `ARC_TELEMETRY_CA_FILE`) and LLVM_PROFILE_FILE through the shared
//! instrumentation helper. The daemon is stopped and the fixture directory
//! removed on drop on every exit path. Callers hold `coordination::serial()`.
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::{child_watchdog, instrumentation, native};
use std::{
    ffi::OsString,
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

#[path = "../../../arc-daemon/tests/support/build_identity.rs"]
pub(crate) mod build_identity;

/// Verify the sibling daemon against the checkout that built this test.
pub fn daemon_binary() -> PathBuf {
    static CHECKED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    CHECKED
        .get_or_init(|| {
            let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let binary = std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("arc-daemon");
            verify_daemon(&binary, &workspace).unwrap_or_else(|error| {
                panic!(
                    "{}: {error}. With the same CARGO_TARGET_DIR, run cargo build -p arc-daemon --bin arc-daemon",
                    binary.display()
                )
            });
            binary
        })
        .clone()
}

pub fn verify_daemon(binary: &Path, workspace: &Path) -> Result<(), String> {
    let expected = build_identity::digest(workspace).map_err(|error| error.to_string())?;
    let fixture = native::Fixture::with_binary(binary.to_path_buf());
    let mut command = Command::new(binary);
    // A legacy daemon ignores the argument. The socket has no parent, so
    // validation fails before admission or SQLite initialization.
    command
        .env_clear()
        .env("HOME", &fixture.root)
        .env("PATH", "/usr/bin:/bin")
        .env(arc_core::ARC_SOCKET_PATH, "identity-only.sock")
        .env(arc_core::ARC_DB_PATH, &fixture.database)
        .current_dir(&fixture.root)
        .arg("--build-identity")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    instrumentation::forward(&mut command);
    let output = child_watchdog::output(&mut command, "arc-daemon build identity")
        .map_err(|error| error.to_string())?;
    if !output.status.success() || output.stdout != format!("{expected}\n").as_bytes() {
        return Err("daemon build identity does not match this workspace's current inputs".into());
    }
    Ok(())
}

pub struct SweepDaemon {
    pub process: Option<native::OwnedChild>,
    pub fixture: native::Fixture,
    _data: DurableData,
    pub home: PathBuf,
    /// The first PATH entry; empty unless the test writes a stub into it.
    pub bin: PathBuf,
    pub path: OsString,
    pub env: Vec<(String, OsString)>,
}

struct DurableData(PathBuf);
impl DurableData {
    fn new() -> Self {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&target).unwrap();
        let path = target.canonicalize().unwrap().join(format!(
            "arc-sweep-fixture-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
}

impl Drop for DurableData {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl SweepDaemon {
    /// Prepare the fixture directories without starting the daemon, so a
    /// test can place stubs on PATH first.
    pub fn prepare() -> Self {
        let mut fixture = native::Fixture::with_binary(daemon_binary());
        // Keep the socket and HOME temporary. Project removal stages next
        // to the database, so the database is in a private durable directory.
        let data = DurableData::new();
        fixture.database = data.0.join("arc.sqlite3");
        let home = fixture.root.join("home");
        let bin = fixture.root.join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let mut path = bin.clone().into_os_string();
        path.push(":/usr/bin:/bin");
        Self {
            process: None,
            fixture,
            _data: data,
            home,
            bin,
            path,
            env: Vec::new(),
        }
    }

    /// Add explicit daemon configuration before [`Self::start`].
    pub fn with_env(mut self, name: &str, value: impl Into<OsString>) -> Self {
        self.env.push((name.to_owned(), value.into()));
        self
    }

    /// Write an executable stub script into the fixture's PATH directory.
    pub fn stub(&self, name: &str, script: &str) -> PathBuf {
        let path = self.bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    pub fn start(mut self) -> Self {
        let mut command = self.fixture.command();
        command.env_clear();
        self.fixture.configure(&mut command);
        command
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("PATH", &self.path)
            .env("ARC_PLUGINS_SYSTEM_ROOT", self.fixture.root.join("system"));
        for (name, value) in &self.env {
            command.env(name, value);
        }
        instrumentation::forward(&mut command);
        let mut process = native::OwnedChild::new(command.spawn().unwrap());
        self.fixture.wait_for(&mut process, "arc-daemon ready.");
        self.process = Some(process);
        self
    }

    /// Built `arcctl` with the same isolated environment.
    pub fn arcctl(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", &self.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &self.fixture.database)
            .current_dir(&self.home)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        child_watchdog::output(&mut command, &format!("arcctl {}", args.join(" "))).unwrap()
    }

    /// `arcctl <args> --json` that must succeed, parsed.
    pub fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut all = args.to_vec();
        all.push("--json");
        let output = self.arcctl(&all);
        assert!(output.status.success(), "{all:?}: {output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    pub fn stdout(output: &Output) -> String {
        String::from_utf8(output.stdout.clone()).unwrap()
    }

    pub fn socket(&self) -> &Path {
        &self.fixture.socket
    }

    pub fn stop(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.stop(libc::SIGTERM);
        }
    }

    /// Build a fixture type that holds a `SweepDaemon` by value over a
    /// second handle on this running daemon, so several labs share one
    /// daemon, HOME and database (the aggregate safety suite). The handle
    /// owns nothing: it has no process to stop and the returned [`View`]
    /// never drops it, so neither the daemon nor any directory is touched
    /// through it. `self` keeps both duties and must outlive the view.
    pub fn view<T>(&self, build: impl FnOnce(SweepDaemon) -> T) -> View<T> {
        let mut fixture = native::Fixture::with_binary(daemon_binary());
        // The fresh root `with_binary` made is empty; the handle uses ours.
        fs::remove_dir(&fixture.root).unwrap();
        fixture.root = self.fixture.root.clone();
        fixture.socket = self.fixture.socket.clone();
        fixture.database = self.fixture.database.clone();
        let handle = SweepDaemon {
            process: None,
            fixture,
            _data: DurableData(self._data.0.clone()),
            home: self.home.clone(),
            bin: self.bin.clone(),
            path: self.path.clone(),
            env: self.env.clone(),
        };
        View(std::mem::ManuallyDrop::new(build(handle)))
    }
}

/// A fixture built over [`SweepDaemon::view`]; dropping it is a no-op.
pub struct View<T>(std::mem::ManuallyDrop<T>);

impl<T> std::ops::Deref for View<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl Drop for SweepDaemon {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The `policy.changed` rows of one switch key, oldest first, as
/// `{"before": 0|1, "after": 0|1}` (conversation-cache contract).
pub fn policy_changes(database: &Path, key: &str) -> Vec<serde_json::Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-readonly", "-json", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(format!(
            "SELECT json_extract(payload_redacted_json,'$.before.enabled') AS before,
                json_extract(payload_redacted_json,'$.after.enabled') AS after
             FROM audit_events WHERE event_type='policy.changed' AND entity_id='{key}'
             ORDER BY rowid"
        ));
    let output = child_watchdog::output(&mut command, "sqlite3 read").unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout.is_empty() {
        Vec::new()
    } else {
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

/// Contract seam of a sweep kind's switch: registered with its SRS default
/// at revision 0 on the existing `policy.set_switch` route; each change
/// appends exactly one `policy.changed` row and a no-op set appends none.
pub fn assert_switch_round_trip(daemon: &SweepDaemon, key: &str, default_on: bool) {
    use serde_json::json;
    let read = daemon.json(&["switch", "get", key]);
    assert_eq!(
        read,
        json!({"key": key, "enabled": default_on, "revision": 0})
    );
    assert!(policy_changes(&daemon.fixture.database, key).is_empty());
    let (flip, back) = if default_on {
        ("off", "on")
    } else {
        ("on", "off")
    };
    for value in [flip, flip, back] {
        let set = daemon.arcctl(&["switch", "set", key, value]);
        assert!(set.status.success(), "{set:?}");
    }
    let read = daemon.json(&["switch", "get", key]);
    assert_eq!(
        (read["enabled"].clone(), read["revision"].clone()),
        (json!(default_on), json!(2))
    );
    let (from, to) = (i64::from(default_on), i64::from(!default_on));
    assert_eq!(
        policy_changes(&daemon.fixture.database, key),
        [
            json!({"before": from, "after": to}),
            json!({"before": to, "after": from}),
        ]
    );
}

/// `sweep scan --kind <kind> --json` succeeds with exactly one line for
/// that kind.
pub fn assert_scan_names_kind(daemon: &SweepDaemon, kind: &str) {
    let scan = daemon.arcctl(&["sweep", "scan", "--kind", kind, "--json"]);
    assert!(scan.status.success(), "{scan:?}");
    let lines: Vec<serde_json::Value> = SweepDaemon::stdout(&scan)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["kind"], kind, "{lines:?}");
}
