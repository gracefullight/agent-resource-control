//! Production daemon and installed Claude hooks, isolated from the user's home.
use crate::{journey, runtime, support};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::fs;

const RAW_SESSION: &str = "private-vendor-session-identifier";
const PRIVATE_PATH: &str = "/private/transcript/never-store-this.jsonl";
type Row = (String, String, String, Option<String>, Option<String>, i64);

struct Harness {
    // Drop the child before removing the fixture and releasing its process lock.
    child: Option<runtime::OwnedChild>,
    fixture: runtime::Fixture,
    sandbox: journey::Sandbox,
    _serial: support::Serial,
}

impl Harness {
    fn new() -> Self {
        let serial = support::serial();
        let fixture = runtime::Fixture::new();
        let sandbox = journey::Sandbox::provisioned(&fixture);
        let child = fixture.spawn_isolated("test");
        Self {
            child: Some(child),
            fixture,
            sandbox,
            _serial: serial,
        }
    }

    fn stop(&mut self) {
        self.child.as_mut().unwrap().stop(libc::SIGTERM);
        self.child.take();
        self.fixture.report(); // Includes the unchanged 3.5-second shutdown limit.
    }

    fn restart(&mut self) {
        // `stop` has validated this invocation's exclusive report. The next
        // daemon needs a fresh report path while retaining the same database.
        fs::remove_file(self.fixture.root.join("runtime.json")).unwrap();
        self.child = Some(self.fixture.spawn_isolated("test"));
    }

    fn db(&self) -> Connection {
        journey::database(&self.fixture)
    }

    fn cli(&self, args: &[&str]) -> std::process::Output {
        let mut command = self.sandbox.arcctl(&self.fixture, &self.fixture.root);
        command.args(args);
        runtime::child_watchdog::output(&mut command, "installed Claude hook configuration")
            .unwrap()
    }

    fn install(&self) -> Value {
        let settings = self.sandbox.home.join(".claude/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let baseline = json!({"permissions":{"deny":["Bash(rm *)"]},
            "hooks":{"PreToolUse":[{"matcher":"Read","hooks":[{"type":"command","command":"user-pre"}]}],
                     "SessionStart":[{"hooks":[{"type":"command","command":"user-start"}]}],
                     "Stop":[{"hooks":[{"type":"command","command":"user-stop"}]}]},
            "future":{"keep":true}});
        fs::write(&settings, serde_json::to_vec(&baseline).unwrap()).unwrap();
        for _ in 0..2 {
            let result = self.cli(&["hooks", "install", "claude", "--scope", "user"]);
            assert!(result.status.success(), "{result:?}");
        }
        let installed: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        assert_eq!(installed["permissions"], baseline["permissions"]);
        assert_eq!(installed["future"], baseline["future"]);
        assert_eq!(installed["hooks"]["Stop"], baseline["hooks"]["Stop"]);
        assert_eq!(
            installed["hooks"]["SessionStart"][0],
            baseline["hooks"]["SessionStart"][0]
        );
        assert_eq!(
            installed["hooks"]["SessionStart"].as_array().unwrap().len(),
            2
        );
        assert_eq!(
            installed["hooks"]["SessionEnd"].as_array().unwrap().len(),
            1
        );
        baseline
    }

    fn fire(&self, event_name: &str, session: Option<&str>) {
        let settings: Value = serde_json::from_slice(
            &fs::read(self.sandbox.home.join(".claude/settings.json")).unwrap(),
        )
        .unwrap();
        let command = settings["hooks"][event_name]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["hooks"][0]["command"]
            .as_str()
            .unwrap();
        let mut event = json!({"hook_event_name":event_name,"cwd":self.fixture.root,
            "transcript_path":PRIVATE_PATH,"unrelated_secret":"never-store-this"});
        if let Some(session) = session {
            event["session_id"] = json!(session);
        }
        let mut shell = self
            .sandbox
            .shell(&self.fixture, &self.fixture.root, command);
        let result = journey::output_with_input(
            &mut shell,
            &serde_json::to_vec(&event).unwrap(),
            "installed Claude session hook",
        );
        assert!(result.status.success(), "{result:?}");
        assert!(
            result.stdout.is_empty(),
            "session hooks do not alter vendor responses: {result:?}"
        );
        assert!(result.stderr.is_empty(), "{result:?}");
    }

    fn uninstall(&self, baseline: &Value) {
        for _ in 0..2 {
            let result = self.cli(&["hooks", "uninstall", "claude", "--scope", "user"]);
            assert!(result.status.success(), "{result:?}");
        }
        let settings: Value = serde_json::from_slice(
            &fs::read(self.sandbox.home.join(".claude/settings.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(&settings, baseline);
    }
}

fn rows(db: &Connection) -> Vec<Row> {
    db.prepare("SELECT id,severity,event_type,entity_id,payload_redacted_json,created_at FROM audit_events ORDER BY rowid")
        .unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        .unwrap().map(Result::unwrap).collect()
}

fn one(db: &Connection, class: &str) -> Row {
    let matching: Vec<_> = rows(db).into_iter().filter(|row| row.2 == class).collect();
    assert_eq!(matching.len(), 1, "{class}: {matching:?}");
    matching.into_iter().next().unwrap()
}

fn redacted(row: &Row) {
    let rendered = format!("{row:?}");
    for secret in [RAW_SESSION, PRIVATE_PATH, "never-store-this"] {
        assert!(
            !rendered.contains(secret),
            "audit exposed {secret}: {row:?}"
        );
    }
    assert!(row.5 > 0);
}

fn assert_session_key(key: &str) {
    assert_eq!(key.len(), 64);
    assert!(key
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
    assert_ne!(key, RAW_SESSION);
}

#[test]
fn daemon_started_is_appended_on_real_daemon_startup() {
    let mut h = Harness::new();
    let row = one(&h.db(), "daemon.started");
    assert_eq!(row.1, "INFO");
    assert!(row.3.is_none());
    redacted(&row);
    h.stop();
}

#[test]
fn daemon_stopped_is_appended_before_graceful_shutdown() {
    let mut h = Harness::new();
    h.stop();
    let row = one(&h.db(), "daemon.stopped");
    assert_eq!(row.1, "INFO");
    assert_eq!(
        serde_json::from_str::<Value>(row.4.as_deref().unwrap()).unwrap(),
        json!({"reason":"SIGTERM"})
    );
    redacted(&row);
}

#[test]
fn adapter_detected_follows_installed_claude_session_start() {
    let mut h = Harness::new();
    let baseline = h.install();
    h.fire("SessionStart", Some(RAW_SESSION));
    let row = one(&h.db(), "adapter.detected");
    assert_eq!(row.1, "INFO");
    assert_eq!(
        serde_json::from_str::<Value>(row.4.as_deref().unwrap()).unwrap(),
        json!({"vendor":"claude-code"})
    );
    redacted(&row);
    h.uninstall(&baseline);
    h.stop();
}

#[test]
fn adapter_unhealthy_follows_missing_session_identity() {
    let mut h = Harness::new();
    h.install();
    h.fire("SessionStart", None);
    let row = one(&h.db(), "adapter.unhealthy");
    assert_eq!(row.1, "WARN");
    assert_eq!(
        serde_json::from_str::<Value>(row.4.as_deref().unwrap()).unwrap(),
        json!({"vendor":"claude-code", "reason":"missing_session_identity"})
    );
    redacted(&row);
    h.stop();
}

#[test]
fn session_opened_uses_a_redacted_identity_from_the_installed_hook() {
    let mut h = Harness::new();
    h.install();
    h.fire("SessionStart", Some(RAW_SESSION));
    let row = one(&h.db(), "session.opened");
    assert_eq!(row.1, "DEBUG");
    assert_session_key(row.3.as_deref().unwrap());
    redacted(&row);
    h.stop();
}

#[test]
fn session_closed_uses_the_same_redacted_identity_from_the_installed_hook() {
    let mut h = Harness::new();
    h.install();
    h.fire("SessionStart", Some(RAW_SESSION));
    h.fire("SessionEnd", Some(RAW_SESSION));
    let db = h.db();
    let opened = one(&db, "session.opened");
    let closed = one(&db, "session.closed");
    assert_eq!(closed.1, "DEBUG");
    assert_session_key(closed.3.as_deref().unwrap());
    assert_eq!(opened.3, closed.3);
    redacted(&closed);
    h.stop();
}

#[test]
fn prior_audit_rows_remain_unchanged_after_activity_and_daemon_restart() {
    let mut h = Harness::new();
    let baseline = h.install();
    h.fire("SessionStart", Some(RAW_SESSION));
    let before = rows(&h.db());
    assert!(before.iter().any(|row| row.2 == "daemon.started"));
    assert!(before.iter().any(|row| row.2 == "session.opened"));
    h.fire("SessionEnd", Some(RAW_SESSION));
    h.stop();
    h.restart();
    h.fire("SessionStart", None);
    let after = rows(&h.db());
    assert_eq!(&after[..before.len()], before.as_slice());
    assert!(after.len() > before.len());
    for row in &after {
        redacted(row);
    }
    h.uninstall(&baseline);
    h.stop();
}
