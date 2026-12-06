//! DeepSeek Harness through its installed ARC Cordis plugin: the generated
//! module is loaded by bun in a fixture host that calls the documented
//! `'tools/pre-execute'(exec, next)` listener (docs/subsystems/tools.md),
//! and the plugin asks the installed `arcctl hooks run deepseek-harness`.
use super::common::{self, REDIRECT};
use crate::{
    coordination, instrumentation,
    vendor_lane_support::{bun, json, snapshot, Lane},
};
use serde_json::{json, Value};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const HOST: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/vendor_lane_b/deepseek_host.mjs"
);
const USER_PATCH: &str =
    "# my overrides\n- insert:\n    - id: hello\n      name: dsh-hello-plugin\n";

fn patch(lane: &Lane) -> PathBuf {
    lane.home().join(".dsh/cordis.patch.yml")
}

/// The plugin path ARC's patch row inserts.
fn plugin(lane: &Lane) -> PathBuf {
    let text = fs::read_to_string(patch(lane)).unwrap();
    let row = text
        .lines()
        .skip_while(|line| *line != "    - id: arc-guard")
        .nth(1)
        .unwrap_or_else(|| panic!("no ARC row: {text}"));
    let path = row
        .strip_prefix("      name: '")
        .unwrap()
        .strip_suffix('\'')
        .unwrap();
    PathBuf::from(path.replace("''", "'"))
}

/// The fixture host's decision for one `bash` call, with `socket` as the
/// ARC socket; bun's directory ends the explicit PATH, after the
/// fixture's, so the host's `cargo` is the offline stub.
fn host(lane: &Lane, plugin: &Path, call: &Value, socket: Option<&Path>) -> (Value, String) {
    let bun = bun();
    let input = lane.scratch("call.json");
    fs::write(&input, json(call)).unwrap();
    let mut path = OsString::from(&lane.daemon.path);
    path.push(":");
    path.push(bun.parent().unwrap());
    let mut command = Command::new(&bun);
    command
        .arg("--no-install")
        .args([Path::new(HOST), plugin, &input])
        .env_clear()
        .env("HOME", lane.home())
        // No Bun transpiler cache under the fixture HOME: its entries depend on
        // source sizes, not on what the host did, and would break HOME snapshots.
        .env("BUN_RUNTIME_TRANSPILER_CACHE_PATH", "0")
        .env("PATH", path)
        .env(
            arc_core::ARC_SOCKET_PATH,
            socket.unwrap_or(&lane.daemon.fixture.socket),
        )
        .env(arc_core::ARC_DB_PATH, &lane.daemon.fixture.database)
        .current_dir(&lane.project);
    instrumentation::forward(&mut command);
    let output = lane.daemon.output(&mut command, "bun fixture host");
    assert!(output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    (serde_json::from_slice(&output.stdout).unwrap(), stderr)
}

/// One `bash` call with only documented `ToolExecution` ids: `callId` and,
/// for a root call, the same `rootCallId`.
fn call(id: &str, command: &str) -> Value {
    json!({"callId": id, "name": "bash",
        "arguments": {"description": "Build the project", "command": command}})
}

/// A deny decision without `next()`: the host ran nothing and nothing
/// started; the managed command it names.
fn denied(lane: &Lane, plugin: &Path, call: &Value) -> String {
    let (starts, jobs) = (lane.stub.count(), lane.jobs());
    let (answer, _) = host(lane, plugin, call, None);
    assert_eq!(answer["nexts"], 0, "{answer}");
    assert_eq!(answer["ran"], Value::Null, "a denied call runs nothing");
    assert_eq!(
        (lane.stub.count(), lane.jobs()),
        (starts, jobs),
        "a denied command has zero starts"
    );
    assert_eq!(answer["decision"]["kind"], "deny", "{answer}");
    assert_eq!(
        answer["decision"].as_object().unwrap().len(),
        2,
        "{{kind, reason}}: {answer}"
    );
    let reason = answer["decision"]["reason"].as_str().unwrap();
    assert!(
        reason.contains("ARC Guard denied `cargo build`") && reason.contains(REDIRECT),
        "{reason}"
    );
    common::managed_from(reason)
}

/// The default allow through `next()`; the host's tool ran with `ran` as
/// its exit status (`null`: a non-`bash` call runs no command).
fn allowed(answer: &Value, ran: Value) {
    assert_eq!(
        *answer,
        json!({"decision": {"kind": "allow"}, "nexts": 1, "ran": ran})
    );
}

/// The internal answer of the installed hook command, as health runs it:
/// a deny is the block.
fn hook_blocks(reply: &std::process::Output) -> bool {
    serde_json::from_slice::<Value>(&reply.stdout).is_ok_and(|reply| reply["kind"] == "deny")
}

/// (a) zero starts on deny, and the verbatim managed command waits on the
/// held Build permit, then runs once unchanged; (b) a duplicated event
/// yields one job; (d) switch-OFF pass-through and fail-open, in the hook
/// and in the plugin; (f) health.
#[test]
fn deepseek_harness_plugin_denies_and_the_named_managed_command_runs_once_under_the_held_permit() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    lane.arcctl_ok(&["hooks", "install", "deepseek-harness", "--scope", "user"]);
    let plugin = plugin(&lane);
    assert_eq!(
        plugin,
        lane.home()
            .join(".dsh/arc-guard/deepseek-harness-guard.mjs")
    );

    let expected = lane.direct("cargo build");
    let first = call("call_dsh_01", "cargo build");
    let managed = denied(&lane, &plugin, &first);
    assert!(
        managed.contains(" hook-exec --arc-event ")
            && managed.contains(" --arc-vendor deepseek-harness "),
        "{managed}"
    );
    assert!(!managed.contains("call_dsh_01"), "{managed}");
    let again = denied(&lane, &plugin, &first);
    let key = |text: &str| text.split_once(" --arc-event ").unwrap().1[..64].to_owned();
    assert_eq!(key(&again), key(&managed), "one call, one key");
    // A nested call of the same root call is another event.
    let mut nested = call("call_dsh_01_n1", "cargo build");
    nested["rootCallId"] = json!("call_dsh_01");
    assert_ne!(key(&denied(&lane, &plugin, &nested)), key(&managed));
    common::runs_once_under_the_held_permit(&lane, &managed, &expected);
    common::duplicate_joins_the_same_job(&lane, &again);
    common::attributed_without_raw_ids(&lane, "deepseek-harness", 1, &["call_dsh_01"]);

    // Other calls delegate to next() unchanged, and the host runs them.
    allowed(
        &host(&lane, &plugin, &call("call_dsh_02", "ls -la"), None).0,
        json!(0),
    );
    let mut read = call("call_dsh_03", "cargo build");
    read["name"] = json!("read");
    allowed(&host(&lane, &plugin, &read, None).0, Value::Null);

    // The installed hook command itself, as health runs it.
    let hook = format!(
        "{} hooks run deepseek-harness",
        crate::vendor_lane_support::quoted_arcctl()
    );
    let event = json!({"hook_event_name": "tools/pre-execute", "session_id": "r", "tool_use_id": "t",
        "tool_name": "bash", "tool_input": {"command": "cargo build"}, "cwd": lane.project});
    common::switch_off_passes_through(&lane, "deepseek-harness", &expected, || {
        common::vendor_host(&lane, &hook, &event, &[], hook_blocks)
    });
    common::fails_open(&lane, &expected, |socket| {
        common::vendor_host(
            &lane,
            &hook,
            &event,
            &[(arc_core::ARC_SOCKET_PATH, socket)],
            hook_blocks,
        )
    });
    // The same through the plugin: switch OFF, daemon gone, arcctl gone;
    // each call proceeds and its build starts exactly once.
    let starts = lane.stub.count();
    lane.arcctl_ok(&["plugins", "disable", "deepseek-harness"]);
    allowed(
        &host(&lane, &plugin, &call("call_dsh_04", "cargo build"), None).0,
        json!(7),
    );
    lane.arcctl_ok(&["plugins", "enable", "deepseek-harness"]);
    let missing = lane.scratch("no-daemon.sock");
    allowed(
        &host(
            &lane,
            &plugin,
            &call("call_dsh_05", "cargo build"),
            Some(&missing),
        )
        .0,
        json!(7),
    );
    // A plugin whose arcctl is gone fails open with one stderr line.
    let orphan = lane.scratch("orphan.mjs");
    let text = fs::read_to_string(&plugin).unwrap();
    let arcctl = serde_json::to_string(env!("CARGO_BIN_EXE_arcctl")).unwrap();
    fs::write(
        &orphan,
        text.replacen(&arcctl, "\"/nonexistent/arcctl\"", 1),
    )
    .unwrap();
    let (answer, stderr) = host(&lane, &orphan, &call("call_dsh_06", "cargo build"), None);
    allowed(&answer, json!(7));
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(
        stderr.starts_with("ARC guard: arcctl is unavailable"),
        "{stderr}"
    );
    assert_eq!(lane.stub.count(), starts + 3, "each passed call ran once");
    common::health_passes(&lane, "deepseek-harness");
}

/// (c) install then uninstall restores the user's patch layer byte for byte
/// and removes ARC's plugin; no other scope is documented, so workspace is
/// refused unwritten; (e) the notice before the first write, a dry run
/// that writes nothing and the verbatim Undo.
#[test]
fn deepseek_harness_install_and_uninstall_restore_the_profile_layer_with_consent_and_verbatim_undo()
{
    let _serial = coordination::serial();
    let lane = Lane::start();
    let path = patch(&lane);
    let profile = lane.home().join(".dsh/profiles/web/package.json");
    fs::create_dir_all(profile.parent().unwrap()).unwrap();
    fs::write(&profile, br#"{"name":"dsh-profile-web","private":true}"#).unwrap();
    let plugin_path = lane
        .home()
        .join(".dsh/arc-guard/deepseek-harness-guard.mjs");
    for start in [Some(USER_PATCH), None] {
        match start {
            Some(text) => fs::write(&path, text).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
        let files = [path.clone(), plugin_path.clone(), profile.clone()];
        let before = snapshot(&files);
        let undo = common::install_with_consent(
            &lane,
            &["hooks", "install", "deepseek-harness", "--scope", "user"],
            &files,
        );
        assert_eq!(undo, "arcctl hooks uninstall deepseek-harness --scope user");
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with(start.unwrap_or("# >>> ARC DeepSeek Harness guard")),
            "{text}"
        );
        assert_eq!(plugin(&lane), plugin_path);
        common::run_verbatim(&lane, &undo);
        assert_eq!(snapshot(&files), before, "original bytes");
        assert!(
            !plugin_path.parent().unwrap().exists(),
            "ARC's plugin directory is removed"
        );
    }
    let project = lane.project.to_str().unwrap();
    let refused = lane.arcctl(&[
        "hooks",
        "install",
        "deepseek-harness",
        "--scope",
        "workspace",
        "--workspace",
        project,
    ]);
    assert!(!refused.status.success(), "{refused:?}");
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("documents no workspace scope"),
        "{refused:?}"
    );
    assert!(
        !lane.project.join(".dsh").exists() && !path.exists(),
        "nothing was written"
    );
}
