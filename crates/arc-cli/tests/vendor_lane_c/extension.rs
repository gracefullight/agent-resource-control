//! Lane C's generated-extension fixture: the two vendors, their documented
//! files, and the bun fixture hosts (`pi_host.ts`, `opencode_host.ts`) that
//! load the generated files and call the documented hook signature. bun is
//! the resolved absolute path; it runs with a cleared environment, the
//! fixture HOME, the fixture PATH (which holds no bun) and `--no-install`,
//! so no package is fetched.
use crate::{
    instrumentation,
    vendor_lane_support::{bun, Lane},
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Pi,
    Opencode,
}

/// A fresh session and tool-call id pair the fixture vendor delivers.
pub const SESSION: &str = "lane-c-private-session-0001";

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Pi => "pi",
            Self::Opencode => "opencode",
        }
    }
    pub fn display(self) -> &'static str {
        match self {
            Self::Pi => "Pi",
            Self::Opencode => "OpenCode",
        }
    }
    /// The ARC-owned file of each documented scope.
    pub fn user_file(self, lane: &Lane) -> PathBuf {
        lane.home().join(match self {
            Self::Pi => ".pi/agent/extensions/arc-pi.ts",
            Self::Opencode => ".config/opencode/plugins/arc-opencode.ts",
        })
    }
    pub fn workspace_file(self, lane: &Lane) -> PathBuf {
        lane.project.join(match self {
            Self::Pi => ".pi/extensions/arc-pi.ts",
            Self::Opencode => ".opencode/plugins/arc-opencode.ts",
        })
    }
    /// The vendor's own configuration roots, snapshotted whole.
    pub fn roots(self, lane: &Lane) -> Vec<PathBuf> {
        match self {
            Self::Pi => vec![lane.home().join(".pi"), lane.project.join(".pi")],
            Self::Opencode => vec![
                lane.home().join(".config/opencode"),
                lane.project.join(".opencode"),
            ],
        }
    }
    fn host(self) -> &'static str {
        match self {
            Self::Pi => concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/vendor_lane_c/pi_host.ts"
            ),
            Self::Opencode => concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/vendor_lane_c/opencode_host.ts"
            ),
        }
    }
}

/// What the vendor would run after the generated hooks answered.
#[derive(Debug)]
pub struct Delivered {
    pub commands: Vec<String>,
    pub stderr: String,
}

/// Deliver one shell tool call per entry of `calls` to the generated
/// `files` (loaded in that order). Equal entries are one tool call
/// delivered again: Pi gets a fresh event with the same `toolCallId`;
/// OpenCode re-runs its hooks on the same event object from the original
/// command. Every field other than the command is checked unchanged.
pub fn deliver(lane: &Lane, kind: Kind, files: &[&Path], command: &str, calls: &[u8]) -> Delivered {
    let cwd = lane.project.to_str().unwrap();
    let request = match kind {
        Kind::Pi => json!({
            "cwd": cwd,
            "session": SESSION,
            "deliveries": calls.iter().map(|call| json!({
                "toolName": "bash",
                "toolCallId": format!("lane-c-private-tool-{call}"),
                "input": {"command": command, "timeout": 120},
            })).collect::<Vec<_>>(),
        }),
        Kind::Opencode => {
            let mut deliveries: Vec<(u8, usize)> = Vec::new();
            for call in calls {
                match deliveries.iter_mut().find(|(c, _)| c == call) {
                    Some((_, again)) => *again += 1,
                    None => deliveries.push((*call, 0)),
                }
            }
            json!({
                "cwd": cwd,
                "deliveries": deliveries.iter().map(|(_, again)| json!({
                    "event": event(cwd, command),
                    "redeliveries": again,
                })).collect::<Vec<_>>(),
            })
        }
    };
    let output = host(lane, kind, &request, files);
    assert!(output.status.success(), "{output:?}");
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let commands: Vec<String> = match kind {
        Kind::Pi => {
            assert_eq!(reply["handlers"], files.len(), "{reply}");
            reply["results"]
                .as_array()
                .unwrap()
                .iter()
                .map(|result| {
                    assert_eq!(result["blocked"], Value::Null, "{result}");
                    let input = result["input"].as_object().unwrap();
                    assert_eq!(input.len(), 2, "only the command may change: {result}");
                    assert_eq!(input["timeout"], 120, "{result}");
                    input["command"].as_str().unwrap().to_owned()
                })
                .collect()
        }
        Kind::Opencode => {
            assert_eq!(reply["hooks"], files.len(), "{reply}");
            reply["results"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|runs| runs.as_array().unwrap().clone())
                .map(|mut run| {
                    let command = run["command"].as_str().unwrap().to_owned();
                    run["command"] = json!(PLACEHOLDER);
                    assert_eq!(run, event(cwd, PLACEHOLDER), "only the command may change");
                    command
                })
                .collect()
        }
    };
    assert_eq!(commands.len(), calls.len());
    Delivered { commands, stderr }
}

const PLACEHOLDER: &str = "<command>";

/// The documented `ShellCreateBefore` event for `command` in `cwd`.
fn event(cwd: &str, command: &str) -> Value {
    json!({
        "command": command,
        "cwd": cwd,
        "timeout": 60000,
        "shell": "/bin/sh",
        "env": {"LANE_C_FIXTURE": "kept"},
    })
}

/// Run a fixture host under the shared watchdog.
fn host(lane: &Lane, kind: Kind, request: &Value, files: &[&Path]) -> Output {
    let path = lane.scratch("host-request.json");
    fs::write(&path, serde_json::to_vec(request).unwrap()).unwrap();
    let mut command = Command::new(bun());
    command
        .args(["--no-install", kind.host()])
        .arg(&path)
        .args(files)
        .env_clear()
        .env("HOME", lane.home())
        // No Bun transpiler cache under the fixture HOME: its entries depend on
        // source sizes, not on what the host did, and would break HOME snapshots.
        .env("BUN_RUNTIME_TRANSPILER_CACHE_PATH", "0")
        .env("PATH", &lane.daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &lane.daemon.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &lane.daemon.fixture.database)
        .current_dir(&lane.project)
        .stdin(Stdio::null());
    instrumentation::forward(&mut command);
    lane.daemon.output(&mut command, "bun fixture host")
}

/// `arcctl hooks install|uninstall <vendor>` in `scope` (user, workspace).
pub fn hooks(lane: &Lane, action: &str, kind: Kind, workspace: bool, extra: &[&str]) -> Output {
    let project = lane.project.to_str().unwrap();
    let mut args = vec!["hooks", action, kind.id()];
    if workspace {
        args.extend(["--scope", "workspace", "--workspace", project]);
    } else {
        args.extend(["--scope", "user"]);
    }
    args.extend(extra);
    lane.arcctl(&args)
}

/// Every directory (as `None`) and file (with its bytes) under `roots`.
pub fn tree(roots: &[PathBuf]) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    fn walk(path: &Path, out: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
        let Ok(metadata) = fs::symlink_metadata(path) else {
            return;
        };
        if metadata.is_dir() {
            out.push((path.to_path_buf(), None));
            let mut entries: Vec<_> = fs::read_dir(path)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
            entries.sort();
            for entry in entries {
                walk(&entry, out);
            }
        } else {
            out.push((path.to_path_buf(), Some(fs::read(path).unwrap())));
        }
    }
    let mut out = Vec::new();
    for root in roots {
        walk(root, &mut out);
    }
    out
}

/// The single keyed job, the job each duplicate delivery was recorded on,
/// and the number of jobs in all.
pub fn keyed(lane: &Lane) -> (Vec<String>, Vec<String>) {
    let list = |sql: &str| -> Vec<String> {
        let text = lane.sqlite(sql);
        text.lines().map(str::to_owned).collect()
    };
    (
        list("SELECT job_id FROM job_lifecycle WHERE event_key IS NOT NULL ORDER BY rowid"),
        list(
            "SELECT entity_id FROM audit_events WHERE event_type='HOOK_EVENT_DUPLICATE' ORDER BY rowid",
        ),
    )
}

/// No raw vendor id reached the database or its journal.
pub fn assert_no_raw_ids(lane: &Lane, ids: &[&str]) {
    let database = &lane.daemon.fixture.database;
    for suffix in ["", "-wal", "-journal"] {
        let mut name = database.as_os_str().to_os_string();
        name.push(suffix);
        if let Ok(bytes) = fs::read(PathBuf::from(name)) {
            for id in ids {
                assert!(
                    !bytes.windows(id.len()).any(|w| w == id.as_bytes()),
                    "raw id {id} stored"
                );
            }
        }
    }
}
