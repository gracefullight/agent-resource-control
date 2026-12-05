//! A real resident daemon behind the registered Phase 3 sweep commands.
//!
//! The daemon gets a cleared environment, a temporary HOME inside the
//! fixture, an explicit PATH (`<fixture>/bin:/usr/bin:/bin`), explicit socket
//! and database paths, only the configuration a test names (for example
//! `ARC_DOCKER_PATH`) and LLVM_PROFILE_FILE through the shared
//! instrumentation helper. It is stopped with SIGTERM when the test ends
//! cleanly and killed by its owner on any other exit path; the fixture
//! directory is then removed. Callers hold `coordination::serial()` until
//! the daemon is gone. Every wait is on observed state with a 60 s watchdog.
use super::*;
use arc_ipc::governor::{GovernorMutationResult, GovernorSwitchReadResult, GovernorSwitchState};
use std::{ffi::OsString, fs};

fn daemon_binary() -> PathBuf {
    sibling_binary("arc-daemon")
}

fn sibling_binary(name: &str) -> PathBuf {
    // Same Cargo profile and target directory as this test binary.
    let exe = std::env::current_exe().unwrap();
    let deps = exe.parent().unwrap();
    assert_eq!(deps.file_name().unwrap(), "deps");
    let binary = deps.parent().unwrap().join(name);
    assert!(
        binary.is_file(),
        "missing {}: with the same CARGO_TARGET_DIR, build it with cargo build -p arc-daemon --bins",
        binary.display()
    );
    binary
}

pub struct SweepDaemon {
    process: Option<native::OwnedChild>,
    pub fixture: native::Fixture,
    home: PathBuf,
    /// The first PATH entry; it holds the docker stub when a test installs one.
    pub bin: PathBuf,
    path: OsString,
    env: Vec<(String, OsString)>,
}

impl SweepDaemon {
    /// Prepare the fixture directories without starting the daemon, so a
    /// test can install stubs first.
    pub fn prepare() -> Self {
        Self::prepare_with(daemon_binary())
    }

    /// `arc-pressure-daemon-fixture`: the production daemon whose only
    /// injected input is the native memory pressure (`ARC_PRESSURE_CONTROL`,
    /// see [`Self::set_pressure`]); it starts at Normal.
    pub fn prepare_pressure() -> Self {
        let daemon = Self::prepare_with(sibling_binary("arc-pressure-daemon-fixture"));
        let control = daemon.fixture.root.join("pressure");
        daemon.set_pressure("Normal");
        daemon.with_env("ARC_PRESSURE_CONTROL", control)
    }

    /// The injected memory pressure (`Normal`, `Warning`, `Critical`).
    pub fn set_pressure(&self, level: &str) {
        fs::write(self.fixture.root.join("pressure"), level).unwrap();
    }

    fn prepare_with(binary: PathBuf) -> Self {
        let fixture = native::Fixture::with_binary(binary);
        let home = fixture.root.join("home");
        let bin = fixture.root.join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let mut path = bin.clone().into_os_string();
        path.push(":/usr/bin:/bin");
        Self {
            process: None,
            fixture,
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

    /// The production bridge on this daemon's socket.
    pub fn bridge(&self) -> DesktopBridge {
        DesktopBridge::from_socket_path(self.fixture.socket.clone())
    }

    /// An existing fixture directory, as the daemon canonicalizes it.
    pub fn directory(&self, name: &str) -> String {
        let path = self.fixture.root.join("work").join(name);
        fs::create_dir_all(&path).unwrap();
        fs::canonicalize(path)
            .unwrap()
            .into_os_string()
            .into_string()
            .unwrap()
    }

    pub fn stop(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.stop(libc::SIGTERM);
        }
    }
}

impl Drop for SweepDaemon {
    fn drop(&mut self) {
        if !thread::panicking() {
            self.stop();
        }
    }
}

/// Invoke one registered command that must succeed and decode its `data`.
pub fn call<T: serde::de::DeserializeOwned>(app: &App, command: &str, body: Value) -> T {
    let reply = app
        .invoke(command, body)
        .unwrap_or_else(|failure| panic!("{command} failed: {failure}"));
    assert!(reply["received_at_ms"].is_u64(), "{command}: {reply}");
    serde_json::from_value(reply["data"].clone())
        .unwrap_or_else(|failure| panic!("{command}: {failure}: {reply}"))
}

/// Re-run `read` against the daemon until it yields a value (60 s watchdog).
pub fn wait_for<T>(what: &str, mut read: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(value) = read() {
            return value;
        }
        assert!(Instant::now() < end, "watchdog: {what}");
        thread::yield_now();
    }
}

pub fn switch_get(app: &App, key: &str) -> GovernorSwitchState {
    let read: GovernorSwitchReadResult = call(app, "sweep_switch_get", json!({ "key": key }));
    read.switch
}

/// Change one switch through `sweep_switch_set` from its current revision;
/// the daemon must commit a real change.
pub fn switch_set(app: &App, key: &str, enabled: bool) -> GovernorSwitchState {
    static NONCE: AtomicUsize = AtomicUsize::new(1);
    let current = switch_get(app, key);
    assert_ne!(current.enabled, enabled, "{key} already {enabled}");
    let request = json!({"request": {
        "key": key,
        "enabled": enabled,
        "expected_revision": current.revision,
        "mutation_id": format!(
            "{}-{:032x}",
            current.revision,
            NONCE.fetch_add(1, Ordering::Relaxed)
        ),
    }});
    match call::<GovernorMutationResult>(app, "sweep_switch_set", request) {
        GovernorMutationResult::Committed {
            switch,
            changed: true,
            replayed: false,
            ..
        } => {
            assert_eq!((switch.enabled, switch.key.as_str()), (enabled, key));
            assert!(switch.revision > current.revision, "{switch:?}");
            switch
        }
        other => panic!("{key} {enabled}: not committed as a change: {other:?}"),
    }
}
