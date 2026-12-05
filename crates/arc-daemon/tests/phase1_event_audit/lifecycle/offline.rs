//! Installed-hook ownership and compatibility checks without a daemon.
use crate::{journey, runtime};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Write},
    os::unix::net::UnixListener,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

struct Home {
    root: PathBuf,
    home: PathBuf,
    socket: PathBuf,
}

impl Home {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "arc-hook-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let home = root.join("home");
        fs::create_dir_all(home.join(".claude")).unwrap();
        Self {
            socket: root.join("socket"),
            root,
            home,
        }
    }
    fn settings(&self) -> PathBuf {
        self.home.join(".claude/settings.json")
    }
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("XDG_CONFIG_HOME", self.home.join("xdg"))
            .env(arc_core::ARC_SOCKET_PATH, &self.socket)
            .env(arc_core::ARC_DB_PATH, self.root.join("unused.sqlite3"))
            .current_dir(&self.root);
        runtime::instrumentation::forward(&mut command);
        command
    }
    fn cli(&self, action: &str) -> std::process::Output {
        let mut cmd = self.command(journey::provisioned("arcctl"));
        cmd.args(["hooks", action, "claude", "--scope", "user"]);
        runtime::child_watchdog::output(&mut cmd, "Claude hook installer").unwrap()
    }
    fn read(&self) -> Value {
        serde_json::from_slice(&fs::read(self.settings()).unwrap()).unwrap()
    }
    fn hook(&self, name: &str, disabled: bool) {
        let settings = self.read();
        let source = settings["hooks"][name].as_array().unwrap().last().unwrap()["hooks"][0]
            ["command"]
            .as_str()
            .unwrap();
        let mut command = self.command("/bin/sh");
        command.args(["-c", source]);
        if disabled {
            command.env("ARC_HOOKS_DISABLED", "1");
        }
        let event = json!({"hook_event_name":name, "session_id":"private-identity", "transcript_path":"/private/path"});
        let output = journey::output_with_input(
            &mut command,
            &serde_json::to_vec(&event).unwrap(),
            "Claude session hook",
        );
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }
}

#[test]
fn installed_hooks_preserve_user_entries_upgrade_and_reject_ambiguous_ownership() {
    let h = Home::new();
    let baseline = json!({"theme":"dark", "hooks":{
        "PreToolUse":[{"matcher":"Read", "hooks":[{"type":"command", "command":"user-pre"}]}],
        "SessionStart":[{"hooks":[{"type":"command", "command":"user-start"}]}],
        "SessionEnd":[], "Stop":[{"hooks":[{"type":"command", "command":"user-stop"}]}]}});
    fs::write(h.settings(), serde_json::to_vec(&baseline).unwrap()).unwrap();
    assert!(h.cli("install").status.success());
    let initial = fs::read(h.settings()).unwrap();
    assert!(h.cli("install").status.success());
    assert_eq!(fs::read(h.settings()).unwrap(), initial);
    let installed = h.read();
    assert_eq!(
        installed["hooks"]["SessionStart"][0],
        baseline["hooks"]["SessionStart"][0]
    );
    assert_eq!(
        installed["hooks"]["SessionEnd"].as_array().unwrap().len(),
        1
    );
    assert_eq!(installed["hooks"]["Stop"], baseline["hooks"]["Stop"]);

    // An owned command copied into a group with user metadata is ambiguous.
    let mut ambiguous = installed.clone();
    ambiguous["hooks"]["SessionEnd"][0]["user-field"] = json!(true);
    fs::write(h.settings(), serde_json::to_vec(&ambiguous).unwrap()).unwrap();
    let bytes = fs::read(h.settings()).unwrap();
    for action in ["install", "uninstall"] {
        let result = h.cli(action);
        assert!(!result.status.success(), "{result:?}");
        assert_eq!(fs::read(h.settings()).unwrap(), bytes);
    }

    // A valid command moved between session event types is not ours there.
    let mut moved = installed.clone();
    let start = moved["hooks"]["SessionStart"]
        .as_array_mut()
        .unwrap()
        .pop()
        .unwrap();
    moved["hooks"]["SessionEnd"].as_array_mut().unwrap()[0] = start;
    fs::write(h.settings(), serde_json::to_vec(&moved).unwrap()).unwrap();
    let bytes = fs::read(h.settings()).unwrap();
    for action in ["install", "uninstall"] {
        assert!(!h.cli(action).status.success());
        assert_eq!(fs::read(h.settings()).unwrap(), bytes);
    }

    // A pre-session installation has only the original marker and a sidecar
    // without created_events. Reinstall adds both hooks without losing users.
    let mut legacy = installed;
    legacy["hooks"]["SessionStart"]
        .as_array_mut()
        .unwrap()
        .pop();
    legacy["hooks"]["SessionEnd"]
        .as_array_mut()
        .unwrap()
        .clear();
    fs::write(h.settings(), serde_json::to_vec(&legacy).unwrap()).unwrap();
    let sidecar = h.home.join(".claude/settings.json.arc-claude-id");
    let mut identity: Value = serde_json::from_slice(&fs::read(&sidecar).unwrap()).unwrap();
    identity.as_object_mut().unwrap().remove("created_events");
    identity["commands"].as_array_mut().unwrap().truncate(1);
    fs::write(&sidecar, serde_json::to_vec(&identity).unwrap()).unwrap();
    assert!(h.cli("install").status.success());
    assert!(h.cli("uninstall").status.success());
    assert!(h.cli("uninstall").status.success());
    assert_eq!(h.read(), baseline);
}

#[test]
fn reinstall_after_arcctl_moves_replaces_all_owned_commands() {
    let h = Home::new();
    let baseline = json!({"hooks":{"PreToolUse":[], "SessionStart":[], "SessionEnd":[]}});
    fs::write(h.settings(), serde_json::to_vec(&baseline).unwrap()).unwrap();
    assert!(h.cli("install").status.success());
    let relocated = h.root.join("moved arcctl");
    fs::copy(journey::provisioned("arcctl"), &relocated).unwrap();
    let mut cmd = h.command(&relocated);
    cmd.args(["hooks", "install", "claude", "--scope", "user"]);
    let result = runtime::child_watchdog::output(&mut cmd, "relocated hook installer").unwrap();
    assert!(result.status.success(), "{result:?}");
    let installed = h.read();
    for event in ["PreToolUse", "SessionStart", "SessionEnd"] {
        let groups = installed["hooks"][event].as_array().unwrap();
        assert_eq!(groups.len(), 1);
        let command = groups[0]["hooks"][0]["command"].as_str().unwrap();
        assert!(command.starts_with(&format!("'{}' hooks run claude", relocated.display())));
        if event != "PreToolUse" {
            assert!(command.ends_with(&format!(" event={event}")));
        }
    }
    assert!(h.cli("uninstall").status.success());
    assert_eq!(h.read(), baseline);
}

#[test]
fn uninstall_keeps_new_user_session_hooks_and_removes_only_created_empty_keys() {
    let h = Home::new();
    let baseline = json!({"hooks":{"PreToolUse":[], "Stop":[{"hooks":[{"type":"command", "command":"user-stop"}]}]}});
    fs::write(h.settings(), serde_json::to_vec(&baseline).unwrap()).unwrap();
    assert!(h.cli("install").status.success());
    let mut edited = h.read();
    let user = json!({"hooks":[{"type":"command", "command":"user-added-after-install"}]});
    edited["hooks"]["SessionEnd"]
        .as_array_mut()
        .unwrap()
        .push(user.clone());
    fs::write(h.settings(), serde_json::to_vec(&edited).unwrap()).unwrap();
    assert!(h.cli("uninstall").status.success());
    let mut expected = baseline;
    expected["hooks"]["SessionEnd"] = json!([user]);
    assert_eq!(h.read(), expected);
}

#[test]
fn installed_session_hooks_fail_open_for_absent_and_older_daemons() {
    let h = Home::new();
    fs::write(h.settings(), b"{} ").unwrap();
    assert!(h.cli("install").status.success());
    h.hook("SessionStart", false); // No socket.
    let listener = UnixListener::bind(&h.socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    h.hook("SessionStart", true);
    assert!(
        matches!(listener.accept(), Err(ref error) if error.kind() == io::ErrorKind::WouldBlock)
    );
    std::thread::scope(|scope| {
        let server = scope.spawn(|| {
            let mut observed = Vec::new();
            for _ in 0..2 {
                let mut stream = None;
                journey::eventually("old daemon fixture accepts hook", || {
                    match listener.accept() {
                        Ok((peer, _)) => {
                            stream = Some(peer);
                            true
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
                        Err(error) => panic!("accept: {error}"),
                    }
                });
                let mut stream = stream.unwrap();
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(60)))
                    .unwrap();
                let request: arc_ipc::Request = arc_ipc::read_message(&mut stream).unwrap();
                assert_eq!(
                    request.operation,
                    arc_ipc::audit::OPERATION_ADAPTER_OBSERVATION
                );
                assert!(!request.payload.to_string().contains("private-identity"));
                assert!(!request.payload.to_string().contains("/private/path"));
                observed.push(request.payload);
                arc_ipc::write_message(
                    &mut stream,
                    &arc_ipc::Response::error(
                        request.request_id,
                        arc_ipc::ERROR_UNSUPPORTED_CAPABILITY,
                    ),
                )
                .unwrap();
            }
            observed
        });
        h.hook("SessionStart", false);
        h.hook("SessionEnd", false);
        let observed = server.join().unwrap();
        assert_eq!(
            observed[0],
            json!({"kind":"detected", "vendor":"claude-code"})
        );
        assert_eq!(observed[1]["kind"], "session");
        assert_eq!(observed[1]["event"], "closed");
        assert_eq!(observed[1]["session_key"].as_str().unwrap().len(), 64);
    });
    assert!(h.cli("uninstall").status.success());
}

#[test]
fn installed_start_and_end_send_the_same_opaque_digest_over_ipc() {
    let h = Home::new();
    fs::write(h.settings(), b"{}").unwrap();
    assert!(h.cli("install").status.success());
    let listener = UnixListener::bind(&h.socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    std::thread::scope(|scope| {
        let server = scope.spawn(|| {
            let mut observed = Vec::new();
            for count in [2, 1] {
                let mut stream = None;
                journey::eventually("adapter IPC fixture accepts hook", || {
                    match listener.accept() {
                        Ok((peer, _)) => {
                            stream = Some(peer);
                            true
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
                        Err(error) => panic!("accept: {error}"),
                    }
                });
                let mut stream = stream.unwrap();
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(60)))
                    .unwrap();
                for _ in 0..count {
                    let request: arc_ipc::Request = arc_ipc::read_message(&mut stream).unwrap();
                    assert_eq!(
                        request.operation,
                        arc_ipc::audit::OPERATION_ADAPTER_OBSERVATION
                    );
                    assert!(!request.payload.to_string().contains("private-identity"));
                    assert!(!request.payload.to_string().contains("/private/path"));
                    observed.push(request.payload);
                    arc_ipc::write_message(
                        &mut stream,
                        &arc_ipc::Response::ok(request.request_id, json!({})),
                    )
                    .unwrap();
                }
            }
            observed
        });
        h.hook("SessionStart", false);
        h.hook("SessionEnd", false);
        let observed = server.join().unwrap();
        assert_eq!(
            observed[0],
            json!({"kind":"detected", "vendor":"claude-code"})
        );
        assert_eq!(observed[1]["event"], "opened");
        assert_eq!(observed[2]["event"], "closed");
        let key = observed[1]["session_key"].as_str().unwrap();
        assert_eq!(key.len(), 64);
        assert!(key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert_eq!(observed[2]["session_key"], key);
    });
    assert!(h.cli("uninstall").status.success());
}

#[test]
fn installed_session_hook_fails_open_when_a_peer_trickles_a_response() {
    let h = Home::new();
    fs::write(h.settings(), b"{}").unwrap();
    assert!(h.cli("install").status.success());
    let listener = UnixListener::bind(&h.socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    std::thread::scope(|scope| {
        let server = scope.spawn(|| {
            let mut stream = None;
            journey::eventually("trickling peer accepts hook", || match listener.accept() {
                Ok((peer, _)) => {
                    stream = Some(peer);
                    true
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
                Err(error) => panic!("accept: {error}"),
            });
            let mut stream = stream.unwrap();
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(60)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(60)))
                .unwrap();
            let first: arc_ipc::Request = arc_ipc::read_message(&mut stream).unwrap();
            assert_eq!(first.payload["kind"], "detected");
            arc_ipc::write_message(
                &mut stream,
                &arc_ipc::Response::ok(first.request_id, json!({})),
            )
            .unwrap();
            let second: arc_ipc::Request = arc_ipc::read_message(&mut stream).unwrap();
            assert_eq!(second.payload["kind"], "session");
            assert!(!second.payload.to_string().contains("private-identity"));
            // A byte more often than the old socket read timeout must not keep
            // the hook alive indefinitely. Stop on disconnect or after 2 s.
            stream.write_all(&4096u32.to_be_bytes()).unwrap();
            let end = Instant::now() + Duration::from_secs(2);
            let mut bytes = 0;
            while Instant::now() < end {
                if stream.write_all(b" ").is_err() {
                    return (true, bytes);
                }
                bytes += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            (false, bytes)
        });
        h.hook("SessionStart", false);
        let (disconnected, bytes) = server.join().unwrap();
        assert!(bytes > 0, "fixture did not send a partial response");
        assert!(disconnected, "hook outlived its absolute IPC deadline");
        assert!(
            matches!(listener.accept(), Err(ref error) if error.kind() == io::ErrorKind::WouldBlock),
            "hook reconnected and may have replayed an audit request"
        );
    });
}
