//! The production daemon with a registered Git root, the offline docker stub
//! and the start barrier, for the SAFE-013 Project and Docker checks.
//!
//! Every process gets a cleared environment, a temporary HOME, an explicit
//! PATH and configuration, and LLVM_PROFILE_FILE through the shared
//! instrumentation helper. Project removal stages next to the database, so
//! the database lives in a private durable directory, removed on drop. The
//! docker stub (`arc-cli/tests/sweep_docker/docker-stub.sh`) appends every
//! daemon call to `calls.log` and never contacts an engine.
use super::runtime::{self, instrumentation, OwnedChild};
use arc_ipc::{
    governor::{
        decode_mutation_result, decode_switch_read_result, GetGovernorSwitchRequest,
        GovernorSwitchKey, SetGovernorSwitchRequest, OPERATION_GET_SWITCH, OPERATION_SET_SWITCH,
    },
    sweep::{RunResult, OPERATION_ROOTS, OPERATION_RUN},
    Request,
};
use serde_json::{json, Value};
use std::{
    ffi::CString,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const STUB: &str = include_str!("../../../arc-cli/tests/sweep_docker/docker-stub.sh");
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
pub const POINTS: [&str; 3] = ["project", "docker-delete", "docker-prune"];
pub const PRUNE_CALL: &str = "builder prune --force --filter until=720h";
const WATCHDOG: Duration = Duration::from_secs(60);

pub fn until(label: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + WATCHDOG;
    while !done() {
        assert!(Instant::now() < end, "{label}: 60 s watchdog expired");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// RFC 3339 (UTC, whole seconds) of a millisecond epoch time.
fn rfc3339(ms: u64) -> String {
    let seconds = ms / 1000;
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

struct Durable(PathBuf);
impl Drop for Durable {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Lab {
    pub daemon: Option<OwnedChild>,
    pub f: runtime::Fixture,
    _data: Durable,
    pub home: PathBuf,
    bin: PathBuf,
    pub barrier: PathBuf,
    pub state: PathBuf,
}

impl Lab {
    pub fn prepare() -> Self {
        let mut f = runtime::Fixture::new();
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&target).unwrap();
        let data = target.canonicalize().unwrap().join(format!(
            "arc-global-off-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&data).unwrap();
        f.database = data.join("arc.sqlite3");
        let (home, bin) = (f.root.join("home"), f.root.join("bin"));
        let (barrier, state) = (f.root.join("barrier"), f.root.join("docker-state"));
        for dir in [&home, &bin, &barrier] {
            fs::create_dir_all(dir).unwrap();
        }
        for dir in ["containers", "images", "volumes"] {
            fs::create_dir_all(state.join(dir)).unwrap();
        }
        let docker = bin.join("docker");
        fs::write(&docker, STUB).unwrap();
        fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();
        let version = json!({
            "Client": {"Version": "27.3.1", "ApiVersion": "1.46"},
            "Server": {"Version": "27.3.1", "ApiVersion": "1.46",
                       "Components": [{"Name": "Engine", "Version": "27.3.1"}]}
        });
        for (name, text) in [
            (
                "context.json",
                json!("unix:///var/run/docker.sock").to_string(),
            ),
            ("version.json", version.to_string()),
            ("prune.txt", "Total reclaimed space: 0B\n".into()),
            ("df-verbose.json", r#"{"Volumes":[]}"#.into()),
            ("calls.log", String::new()),
            ("unexpected.log", String::new()),
            ("exec.log", String::new()),
        ] {
            fs::write(state.join(name), text).unwrap();
        }
        for point in POINTS {
            fs::write(barrier.join(format!("{point}.release")), "").unwrap();
        }
        Self {
            daemon: None,
            f,
            _data: Durable(data),
            home,
            bin,
            barrier,
            state,
        }
    }

    pub fn start(&mut self) {
        // The runtime report is created exclusively by each daemon run.
        let _ = fs::remove_file(self.f.root.join("runtime.json"));
        let mut command = self.f.command();
        command.env_clear();
        self.f.configure(&mut command);
        let mut path = self.bin.clone().into_os_string();
        path.push(":/usr/bin:/bin");
        command
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("PATH", path)
            .env("ARC_PLUGINS_SYSTEM_ROOT", self.f.root.join("system"))
            .env("ARC_DOCKER_PATH", self.bin.join("docker"))
            .env("ARC_SWEEP_START_BARRIER", &self.barrier)
            // The retention schedule's test seam: the first tick (restart
            // reconciliation, the first Docker pass) comes 250 ms after
            // start. A root is due again only 24 h after its last pass.
            .env("ARC_RETENTION_INTERVAL_MS", "250");
        instrumentation::forward(&mut command);
        let mut daemon = OwnedChild::new(command.spawn().unwrap());
        self.f.wait_for(&mut daemon, "arc-daemon ready.");
        self.daemon = Some(daemon);
    }

    pub fn stop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.stop(libc::SIGTERM);
        }
    }

    pub fn rpc(&self, operation: &str, payload: Value) -> Value {
        rpc_at(&self.f.socket, operation, payload)
    }

    fn switch(&self, key: GovernorSwitchKey) -> arc_ipc::governor::GovernorSwitchState {
        let query = GetGovernorSwitchRequest {
            key,
            mutation_id: None,
        };
        decode_switch_read_result(&self.rpc(OPERATION_GET_SWITCH, json!(query)), &query)
            .unwrap()
            .switch
    }

    /// Commit a switch through the daemon's writer and read it back.
    pub fn set(&self, key: GovernorSwitchKey, enabled: bool) {
        static MUTATION: AtomicU32 = AtomicU32::new(1);
        let base = self.switch(key).revision;
        let request = SetGovernorSwitchRequest {
            key,
            enabled,
            expected_revision: base,
            mutation_id: format!("{base}-{:032x}", MUTATION.fetch_add(1, Ordering::Relaxed)),
        };
        let reply = self.rpc(OPERATION_SET_SWITCH, json!(request));
        let committed = decode_mutation_result(&reply, &request).unwrap();
        assert_eq!(committed.switch().enabled, enabled, "{reply}");
        assert_eq!(self.switch(key).enabled, enabled, "read back {key:?}");
    }

    pub fn governor(&self, enabled: bool) {
        self.set(GovernorSwitchKey::GovernorEnabled, enabled);
    }

    pub fn run(&self, kind: &str) -> RunResult {
        run_at(&self.f.socket, kind)
    }

    pub fn register(&self, path: &Path) {
        let reply = self.rpc(
            OPERATION_ROOTS,
            json!({"action": "add", "path": path.to_str().unwrap()}),
        );
        assert_eq!(reply["changed"], true, "{reply}");
    }

    /// Hold the next start at `point` (after its writer checks).
    pub fn arm(&self, point: &str) {
        for suffix in ["release", "reached"] {
            let _ = fs::remove_file(self.barrier.join(format!("{point}.{suffix}")));
        }
    }
    pub fn reached(&self, point: &str) -> bool {
        self.barrier.join(format!("{point}.reached")).exists()
    }
    pub fn release(&self, point: &str) {
        fs::write(self.barrier.join(format!("{point}.release")), "").unwrap();
    }

    /// An anonymous volume unused for 95 days, the only one the engine
    /// reports sizes for; returns its name.
    pub fn stale_volume(&self, seed: u32) -> String {
        let name = format!("{seed:08x}{}", "c".repeat(56));
        let created = rfc3339(now_ms() - 200 * DAY_MS);
        let value = json!({"Name": name, "CreatedAt": created, "Driver": "local",
                           "Scope": "local", "Labels": {"com.docker.volume.anonymous": ""}});
        fs::write(self.volume_file(&name), value.to_string()).unwrap();
        let df = json!({"Volumes": [{"Name": name, "Size": "3MB"}]});
        fs::write(self.state.join("df-verbose.json"), df.to_string()).unwrap();
        self.sql(&format!(
            "INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,\
             created_at,protected,state) VALUES(lower(hex(randomblob(16))),'{}','{name}@{created}',\
             'A/Declared',{},0,'TRACKED')",
            arc_ipc::sweep::docker::RESOURCE_VOLUME,
            now_ms() - 95 * DAY_MS
        ));
        name
    }
    pub fn volume_file(&self, name: &str) -> PathBuf {
        self.state.join("volumes").join(format!("{name}.json"))
    }

    /// The daemon's destructive engine calls, in order.
    pub fn destructive(&self) -> Vec<String> {
        let unexpected = fs::read_to_string(self.state.join("unexpected.log")).unwrap();
        assert!(unexpected.is_empty(), "stub rejected: {unexpected}");
        fs::read_to_string(self.state.join("calls.log"))
            .unwrap()
            .lines()
            .filter(|call| {
                ["rm ", "rmi ", "volume rm ", "builder prune"]
                    .iter()
                    .any(|prefix| call.starts_with(prefix))
            })
            .map(str::to_owned)
            .collect()
    }

    pub fn sql(&self, statement: &str) -> usize {
        let connection = rusqlite::Connection::open(&self.f.database).unwrap();
        connection.busy_timeout(Duration::from_secs(10)).unwrap();
        connection.execute(statement, []).unwrap()
    }

    /// A crash after the DELETING commit: every ELIGIBLE Project or Docker
    /// row matching `filter` is left DELETING. Returns their ids.
    pub fn crash(&self, filter: &str) -> Vec<String> {
        let rows =
            format!("state='ELIGIBLE' AND ledger_kind IN ('project','docker') AND ({filter})");
        let connection = rusqlite::Connection::open(&self.f.database).unwrap();
        connection.busy_timeout(Duration::from_secs(10)).unwrap();
        let ids = connection
            .prepare(&format!(
                "SELECT id FROM gc_operations WHERE {rows} ORDER BY id"
            ))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<String>, _>>()
            .unwrap();
        let changed = connection
            .execute(
                &format!(
                    "UPDATE gc_operations SET state='DELETING',started_at=updated_at WHERE {rows}"
                ),
                [],
            )
            .unwrap();
        assert_eq!(changed, ids.len());
        ids
    }

    /// The ledger state of each row, in order.
    pub fn states(&self, ids: &[String]) -> Vec<String> {
        let connection = rusqlite::Connection::open_with_flags(
            &self.f.database,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        connection.busy_timeout(Duration::from_secs(10)).unwrap();
        ids.iter()
            .map(|id| {
                connection
                    .query_row("SELECT state FROM gc_operations WHERE id=?1", [id], |row| {
                        row.get(0)
                    })
                    .unwrap()
            })
            .collect()
    }

    pub fn count(&self, query: &str) -> i64 {
        let connection = rusqlite::Connection::open_with_flags(
            &self.f.database,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        connection.busy_timeout(Duration::from_secs(10)).unwrap();
        connection.query_row(query, [], |row| row.get(0)).unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        self.stop();
    }
}

fn rpc_at(socket: &Path, operation: &str, payload: Value) -> Value {
    let mut request = Request::new("sweep-global-off", operation);
    request.payload = payload;
    let mut session = arc_ipc::client::Session::connect_until(
        socket,
        Instant::now() + Duration::from_secs(120),
        &|| false,
        None,
    )
    .unwrap();
    session
        .exchange(&request, &|| false)
        .unwrap_or_else(|error| panic!("{operation}: {error:?}"))
}

/// `sweep.run` for one kind through the owner socket.
pub fn run_at(socket: &Path, kind: &str) -> RunResult {
    let reply = rpc_at(socket, OPERATION_RUN, json!({ "kind": kind }));
    serde_json::from_value(reply.clone()).unwrap_or_else(|_| panic!("{reply}"))
}

/// `git` with a cleared environment and fixed identity.
fn git(home: &Path, dir: &Path, args: &[&str]) {
    let mut command = Command::new("/usr/bin/git");
    command
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "user.name=ARC Fixture"])
        .args(["-c", "user.email=fixture@example.invalid"])
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgsign=false",
        ])
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null());
    instrumentation::forward(&mut command);
    let output = runtime::child_watchdog::output(&mut command, &format!("git {args:?}")).unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

fn set_times(path: &Path, seconds: i64) {
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    let time = libc::timespec {
        tv_sec: seconds,
        tv_nsec: 0,
    };
    let times = [time, time];
    // SAFETY: name is NUL terminated and times is two valid timespecs.
    let result = unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            name.as_ptr(),
            times.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    assert_eq!(result, 0, "utimensat {}", path.display());
}

/// Children first, so a directory keeps its own past time.
fn age(path: &Path, seconds: i64) {
    if fs::symlink_metadata(path).unwrap().is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            age(&entry.unwrap().path(), seconds);
        }
    }
    set_times(path, seconds);
}

/// A committed repository whose gitignored `target/` (the returned files)
/// and Git activity are 31 days old.
pub fn stale_repository(home: &Path, app: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fs::create_dir_all(app.join("src")).unwrap();
    git(home, app, &["init", "-q"]);
    fs::write(app.join(".gitignore"), "target/\n").unwrap();
    fs::write(app.join("src/main.rs"), "fn main() {}\n").unwrap();
    git(home, app, &["add", "-A"]);
    git(home, app, &["commit", "-q", "-m", "fixture"]);
    stale_target(app)
}

/// (Re)create `app/target/` (the returned files) and age the repository and
/// its Git activity to 31 days.
pub fn stale_target(app: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let files = vec![
        (app.join("target/debug/big"), vec![b'a'; 1 << 20]),
        (app.join("target/debug/deps/lib.rlib"), vec![b'b'; 4096]),
    ];
    for (path, bytes) in &files {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let old = (now_ms() / 1000) as i64 - 31 * 24 * 60 * 60;
    age(app, old);
    for name in ["logs/HEAD", "index"] {
        set_times(&app.join(".git").join(name), old);
    }
    files
}
