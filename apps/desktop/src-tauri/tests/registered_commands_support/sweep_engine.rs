//! The offline docker stub behind the registered Docker commands. The script
//! is the Lane B stub of the CLI targets, reused unchanged by path; its state
//! (one JSON file per container and image) and call log live in
//! `<fixture>/docker-state`, and the daemon reaches it only through
//! `ARC_DOCKER_PATH`. A real Docker Engine is never contacted.
use super::*;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;
pub const LOCAL: &str = "unix:///var/run/docker.sock";
pub const PRUNE_CALL: &str = "builder prune --force --filter until=720h";
const SCRIPT: &str =
    include_str!("../../../../../crates/arc-cli/tests/sweep_docker/docker-stub.sh");

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
pub fn days_ago(days: u64) -> u64 {
    now_ms() - days * DAY_MS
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

/// A 64-hex engine id whose first 12 digits (the Activity display) differ.
pub fn hex_id(n: u32) -> String {
    format!("{n:08x}{}", "c".repeat(56))
}
/// An engine image id: `sha256:` plus a [`hex_id`].
pub fn image_id(n: u32) -> String {
    format!("sha256:{}", hex_id(n))
}
/// The 12-digit display of an id in Activity.
pub fn short(id: &str) -> String {
    id.trim_start_matches("sha256:")[..12].to_owned()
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
    state: PathBuf,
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
        let version = json!({
            "Client": {"Version": "27.3.1", "ApiVersion": "1.46"},
            "Server": {"Version": "27.3.1", "ApiVersion": "1.46",
                       "Components": [{"Name": "Engine", "Version": "27.3.1"}]}
        });
        fs::write(engine.state.join("version.json"), version.to_string()).unwrap();
        engine.prune("Total reclaimed space: 0B");
        fs::write(engine.state.join("df-verbose.json"), r#"{"Volumes":[]}"#).unwrap();
        fs::write(engine.state.join("calls.log"), "").unwrap();
        fs::write(engine.state.join("unexpected.log"), "").unwrap();
        engine
    }

    /// The engine endpoint `docker context inspect` reports.
    pub fn context(&self, host: &str) {
        fs::write(self.state.join("context.json"), json!(host).to_string()).unwrap();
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
    pub fn prune(&self, output: &str) {
        fs::write(self.state.join("prune.txt"), format!("{output}\n")).unwrap();
    }

    pub fn container(
        &self,
        id: &str,
        status: &str,
        changed_ms: u64,
        image: &str,
        pairs: &[(&str, &str)],
        size: u64,
    ) {
        let finished = if matches!(status, "exited" | "dead") {
            rfc3339(changed_ms)
        } else {
            "0001-01-01T00:00:00Z".into()
        };
        let value = json!({
            "Id": id,
            "Created": rfc3339(changed_ms - DAY_MS),
            "State": {"Status": status, "Running": status == "running",
                      "StartedAt": rfc3339(changed_ms - DAY_MS), "FinishedAt": finished},
            "Image": image,
            "Config": {"Labels": labels(pairs)},
            "Mounts": [],
            "SizeRw": size,
        });
        self.write("containers", id, &value);
    }
    pub fn image(&self, id: &str, tags: &[&str], size: u64) {
        let value = json!({
            "Id": id, "RepoTags": tags, "Created": rfc3339(days_ago(400)),
            "Size": size, "Config": {"Labels": labels(&[])},
        });
        self.write("images", id, &value);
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
    pub fn assert_no_unexpected_calls(&self) {
        let unexpected = self.read_log("unexpected.log");
        assert!(unexpected.is_empty(), "stub rejected calls: {unexpected:?}");
    }
    fn read_log(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.state.join(name))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    /// Every call outside the expected read commands.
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
                    "image inspect ",
                    "volume inspect ",
                ]
                .iter()
                .any(|prefix| call.starts_with(prefix))
            })
            .collect()
    }
}

/// Write to the daemon's database as the user's earlier history would have:
/// ARC's first observation of an image, `at_ms` in the past.
pub fn seed_first_observation(database: &Path, image: &str, at_ms: u64) {
    let sql = format!(
        "INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,created_at,protected,state) \
         VALUES(lower(hex(randomblob(16))),'docker_image','{image}','A/Declared',{at_ms},0,'TRACKED');"
    );
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-cmd", ".timeout 10000"])
        .arg(database)
        .arg(sql);
    let output = child_watchdog::output(&mut command, "sqlite3 seed").unwrap();
    assert!(output.status.success(), "{output:?}");
}
