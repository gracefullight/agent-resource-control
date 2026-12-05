//! The offline docker stub for the Lane B targets (shared with the desktop
//! bridge target). `docker-stub.sh` is copied to `<fixture>/bin/docker` and
//! named explicitly by `ARC_DOCKER_PATH`; its state is one JSON file per
//! container, image and volume under `<fixture>/docker-state`, and every
//! call is appended to `calls.log`. The host's Docker is never touched.
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::child_watchdog;
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;
pub const LOCAL: &str = "unix:///var/run/docker.sock";
const SCRIPT: &str = include_str!("docker-stub.sh");

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
pub fn days_ago(days: u64) -> u64 {
    now_ms() - days * DAY_MS
}

/// RFC 3339 (UTC, whole seconds) of a millisecond epoch time.
pub fn rfc3339(ms: u64) -> String {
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

/// A 64-hex engine id whose first 12 digits (the display) are distinct;
/// images get the `sha256:` prefix.
pub fn hex_id(n: u32) -> String {
    format!("{n:08x}{}", "c".repeat(56))
}
/// The 12-digit display of an id in Activity.
pub fn short(id: &str) -> String {
    id.trim_start_matches("sha256:")[..12].to_owned()
}
pub fn image_id(n: u32) -> String {
    format!("sha256:{}", hex_id(n))
}

fn labels(pairs: &[(&str, &str)]) -> Value {
    Value::Object(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), json!(v)))
            .collect(),
    )
}

pub struct Engine {
    pub executable: PathBuf,
    pub state: PathBuf,
}

impl Engine {
    /// Install the stub as `<bin>/docker` with a compatible local engine and
    /// no resources.
    pub fn install(bin: &Path) -> Self {
        let executable = bin.join("docker");
        fs::write(&executable, SCRIPT).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let state = bin.parent().unwrap().join("docker-state");
        for dir in ["containers", "images", "volumes"] {
            fs::create_dir_all(state.join(dir)).unwrap();
        }
        let engine = Self { executable, state };
        engine.context(LOCAL);
        engine.version("1.46");
        engine.prune("Total reclaimed space: 0B");
        fs::write(engine.state.join("df-verbose.json"), r#"{"Volumes":[]}"#).unwrap();
        fs::write(engine.state.join("calls.log"), "").unwrap();
        fs::write(engine.state.join("unexpected.log"), "").unwrap();
        fs::write(engine.state.join("exec.log"), "").unwrap();
        fs::write(engine.state.join("cidfiles.log"), "").unwrap();
        engine
    }

    pub fn context(&self, host: &str) {
        fs::write(self.state.join("context.json"), json!(host).to_string()).unwrap();
    }
    pub fn version(&self, api: &str) {
        let version = json!({
            "Client": {"Version": "27.3.1", "ApiVersion": api},
            "Server": {"Version": "27.3.1", "ApiVersion": api,
                       "Components": [{"Name": "Engine", "Version": "27.3.1"}]}
        });
        fs::write(self.state.join("version.json"), version.to_string()).unwrap();
    }
    /// `docker version` fails with this text, or succeeds again with `None`.
    pub fn version_error(&self, text: Option<&str>) {
        let path = self.state.join("version.err");
        match text {
            Some(text) => fs::write(path, text).unwrap(),
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }
    /// `docker system df` fails with this text, or succeeds again with `None`.
    pub fn df_error(&self, text: Option<&str>) {
        let path = self.state.join("df.err");
        match text {
            Some(text) => fs::write(path, text).unwrap(),
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }
    pub fn prune(&self, output: &str) {
        fs::write(self.state.join("prune.txt"), format!("{output}\n")).unwrap();
    }
    /// The next rm/rmi/volume rm kills the daemon before removing anything.
    pub fn kill_on_remove(&self, on: bool) {
        let path = self.state.join("kill-on-remove");
        if on {
            fs::write(path, "").unwrap();
        } else {
            let _ = fs::remove_file(path);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn container(
        &self,
        id: &str,
        status: &str,
        changed_ms: u64,
        image: &str,
        pairs: &[(&str, &str)],
        volumes: &[&str],
        size: u64,
    ) {
        let running = status == "running";
        let finished = if matches!(status, "exited" | "dead") {
            rfc3339(changed_ms)
        } else {
            "0001-01-01T00:00:00Z".into()
        };
        let value = json!({
            "Id": id,
            "Created": rfc3339(changed_ms - DAY_MS),
            "State": {"Status": status, "Running": running,
                      "StartedAt": rfc3339(changed_ms - DAY_MS), "FinishedAt": finished},
            "Image": image,
            "Config": {"Labels": labels(pairs)},
            "Mounts": volumes.iter().map(|v| json!({"Type": "volume", "Name": v})).collect::<Vec<_>>(),
            "SizeRw": size,
        });
        if status == "created" {
            let mut value = value;
            value["Created"] = json!(rfc3339(changed_ms));
            value["State"]["StartedAt"] = json!("0001-01-01T00:00:00Z");
            return self.write("containers", id, &value);
        }
        self.write("containers", id, &value);
    }
    pub fn image(&self, id: &str, tags: &[&str], size: u64, pairs: &[(&str, &str)]) {
        self.image_created(id, tags, days_ago(400), size, pairs);
    }
    pub fn image_created(
        &self,
        id: &str,
        tags: &[&str],
        created_ms: u64,
        size: u64,
        pairs: &[(&str, &str)],
    ) {
        let value = json!({
            "Id": id, "RepoTags": tags, "Created": rfc3339(created_ms),
            "Size": size, "Config": {"Labels": labels(pairs)},
        });
        self.write("images", id, &value);
    }
    /// An image the engine last tagged at `tagged_ms` (`Metadata.LastTagTime`).
    pub fn image_tagged(&self, id: &str, tags: &[&str], tagged_ms: u64, size: u64) {
        let value = json!({
            "Id": id, "RepoTags": tags, "Created": rfc3339(days_ago(400)),
            "Size": size, "Config": {"Labels": labels(&[])},
            "Metadata": {"LastTagTime": rfc3339(tagged_ms)},
        });
        self.write("images", id, &value);
    }
    /// A test's `arcctl exec -- docker build -t <tag>` rewrites image `id` with
    /// its last tag time set to the moment of the build, as an engine moves it
    /// when a cached build is tagged again; nothing else about it changes.
    pub fn retag_on_build(&self, tag: &str, id: &str, size: u64) {
        let dir = self.state.join("retag");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{tag}.id")), id).unwrap();
        let value = json!({
            "Id": id, "RepoTags": [tag], "Created": rfc3339(days_ago(400)),
            "Size": size, "Config": {"Labels": labels(&[])},
            "Metadata": {"LastTagTime": "@NOW@"},
        });
        fs::write(dir.join(format!("{tag}.json")), value.to_string()).unwrap();
    }
    /// A volume and its `system df --verbose` size; returns its CreatedAt.
    pub fn volume(
        &self,
        name: &str,
        created_ms: u64,
        pairs: &[(&str, &str)],
        size: &str,
    ) -> String {
        let created = rfc3339(created_ms);
        let value = json!({"Name": name, "CreatedAt": created, "Labels": labels(pairs),
                           "Driver": "local", "Scope": "local"});
        self.write("volumes", name, &value);
        let path = self.state.join("df-verbose.json");
        let mut df: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let list = df["Volumes"].as_array_mut().unwrap();
        list.retain(|v| v["Name"] != name);
        list.push(json!({"Name": name, "Size": size}));
        fs::write(path, df.to_string()).unwrap();
        created
    }
    /// SWP-025: the next exec'd `docker run` creates container `id` (named
    /// `name`, exited, created, started and finished at the moment of the
    /// run) with one anonymous volume per `(volume, df size)`, each created
    /// in the same second. `extra` containers are created at the same moment
    /// by another process: no cidfile names them.
    pub fn on_run(
        &self,
        id: &str,
        name: &str,
        pairs: &[(&str, &str)],
        volumes: &[(&str, &str)],
        size: u64,
        extra: &[(&str, &str)],
    ) {
        let run = self.state.join("run");
        for dir in ["volumes", "extra"] {
            fs::create_dir_all(run.join(dir)).unwrap();
        }
        let container = |id: &str, name: &str, mounts: &[&str]| {
            json!({
                "Id": id, "Name": format!("/{name}"), "Created": "@NOW@",
                "State": {"Status": "exited", "Running": false,
                          "StartedAt": "@NOW@", "FinishedAt": "@NOW@"},
                "Image": image_id(77),
                "Config": {"Labels": labels(pairs)},
                "Mounts": mounts.iter().map(|v| json!({"Type": "volume", "Name": v})).collect::<Vec<_>>(),
                "SizeRw": size,
            })
            .to_string()
        };
        let names: Vec<&str> = volumes.iter().map(|(v, _)| *v).collect();
        fs::write(run.join("container.json"), container(id, name, &names)).unwrap();
        for (volume, _) in volumes {
            let value = json!({"Name": volume, "CreatedAt": "@NOWS@", "Driver": "local",
                               "Scope": "local",
                               "Labels": {"com.docker.volume.anonymous": ""}});
            fs::write(
                run.join("volumes").join(format!("{volume}.json")),
                value.to_string(),
            )
            .unwrap();
        }
        for (other, other_name) in extra {
            fs::write(
                run.join("extra").join(format!("{other}.json")),
                container(other, other_name, &[]),
            )
            .unwrap();
        }
        let path = self.state.join("df-verbose.json");
        let mut df: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let list = df["Volumes"].as_array_mut().unwrap();
        for (volume, bytes) in volumes {
            list.push(json!({"Name": volume, "Size": bytes}));
        }
        fs::write(path, df.to_string()).unwrap();
        // Written last: the stub stages a run only once this file exists.
        fs::write(run.join("container.id"), id).unwrap();
    }

    /// The `--cidfile` paths the exec'd `docker run` calls received.
    pub fn cidfiles(&self) -> Vec<String> {
        self.read_log("cidfiles.log")
    }

    fn write(&self, dir: &str, name: &str, value: &Value) {
        fs::write(
            self.state.join(dir).join(format!("{name}.json")),
            value.to_string(),
        )
        .unwrap();
    }
    pub fn exists(&self, dir: &str, name: &str) -> bool {
        self.state.join(dir).join(format!("{name}.json")).is_file()
    }

    pub fn calls(&self) -> Vec<String> {
        self.read_log("calls.log")
    }

    /// The test's own `docker build|run` calls served by the stub.
    pub fn exec_calls(&self) -> Vec<String> {
        self.read_log("exec.log")
    }

    pub fn unexpected_calls(&self) -> Vec<String> {
        self.read_log("unexpected.log")
    }

    pub fn assert_no_unexpected_calls(&self) {
        let unexpected = self.unexpected_calls();
        assert!(unexpected.is_empty(), "stub rejected calls: {unexpected:?}");
    }

    fn read_log(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.state.join(name))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    /// Every call outside the expected read commands, including rejected calls.
    pub fn destructive_calls(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|call| {
                !matches!(
                    call.as_str(),
                    "context inspect --format {{json .Endpoints.docker.Host}}"
                        | "version --format {{json .}}"
                        | "system df --format {{json .}}"
                        | "system df --verbose --format {{json .}}"
                        | "container ls --all --quiet --no-trunc"
                        | "image ls --quiet --no-trunc"
                        | "volume ls --quiet"
                ) && ![
                    "container inspect --size ",
                    "events --since ",
                    "image inspect ",
                    "volume inspect ",
                ]
                .iter()
                .any(|prefix| call.starts_with(prefix))
            })
            .collect()
    }
}

pub const PRUNE_CALL: &str = "builder prune --force --filter until=720h";

/// Write to the daemon's database as the user's earlier history would have
/// (ARC's first observation of a resource, an ARC Job record).
pub fn seed(database: &Path, sql: &str) {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-cmd", ".timeout 10000"])
        .arg(database)
        .arg(sql);
    let output = child_watchdog::output(&mut command, "sqlite3 seed").unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// Rows of a read-only query on the daemon's database.
pub fn rows(database: &Path, sql: &str) -> Vec<Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-readonly", "-json", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(sql);
    let output = child_watchdog::output(&mut command, "sqlite3 read").unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout.is_empty() {
        Vec::new()
    } else {
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

/// SQL recording ARC's first observation of a Docker resource.
pub fn first_observed(resource_type: &str, identity: &str, at_ms: u64) -> String {
    format!(
        "INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,created_at,protected,state) \
         VALUES(lower(hex(randomblob(16))),'{resource_type}','{identity}','A/Declared',{at_ms},0,'TRACKED');"
    )
}

/// SQL recording an ARC Job classified LOCAL_CONTAINER (docker build/run).
pub fn local_container_job(start_ms: u64, end_ms: u64) -> String {
    format!(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,started_at,finished_at,created_at) \
         VALUES(lower(hex(randomblob(16))),'BUILD','LOCAL_CONTAINER','OBSERVE','COMPLETED',{start_ms},{end_ms},{start_ms});"
    )
}

/// Docker deletes run one at a time and each must leave a matched audit pair.
pub fn assert_delete_audits(database: &Path, deletes: usize) {
    let audit = rows(
        database,
        "SELECT event_type, entity_id,
            json_extract(payload_redacted_json,'$.reclaimed_bytes') AS reclaimed_bytes
         FROM audit_events WHERE event_type IN ('gc.delete.started','gc.delete.completed')
             AND json_extract(payload_redacted_json,'$.kind')='docker' ORDER BY rowid",
    );
    assert_eq!(audit.len(), 2 * deletes, "{audit:?}");
    for pair in audit.chunks_exact(2) {
        assert_eq!(pair[0]["event_type"], "gc.delete.started", "{pair:?}");
        assert_eq!(pair[1]["event_type"], "gc.delete.completed", "{pair:?}");
        assert!(pair[0]["entity_id"].is_string(), "{pair:?}");
        assert_eq!(pair[0]["entity_id"], pair[1]["entity_id"], "{pair:?}");
        assert!(pair[1]["reclaimed_bytes"].is_u64(), "{pair:?}");
    }
}
