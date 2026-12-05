//! Lane A cases (VND-014, VND-007): the per-vendor switch through built
//! `arcctl`, the installed hooks and a real resident daemon. Every process
//! gets a cleared environment, the fixture's temporary HOME, an explicit
//! PATH, explicit socket and database paths and LLVM_PROFILE_FILE; the
//! daemon and the fixture directory are removed on drop.
use crate::{coordination, plugins_daemon::Daemon};

#[path = "plugin_switch/bypass.rs"]
mod bypass;
#[path = "plugin_switch/fixture.rs"]
mod fixture;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

/// `(hooks spelling, settings file under HOME, PreToolUse key, ARC marker,
/// contract-derived PreToolUse event)` for each vendor ARC installs into.
pub const VENDORS: [(&str, &str, &str, &str, &str); 3] = [
    (
        "claude",
        ".claude/settings.json",
        "PreToolUse",
        "# ARC Claude Code hook id=",
        include_str!("../fixtures/agent_hooks/claude-pre-tool-use.json"),
    ),
    (
        "codex",
        ".codex/hooks.json",
        "PreToolUse",
        "# ARC Codex hook id=",
        include_str!("../fixtures/agent_hooks/codex-pre-tool-use.json"),
    ),
    (
        "cursor",
        ".cursor/hooks.json",
        "preToolUse",
        "ARC_CURSOR_HOOK_V1",
        include_str!("../fixtures/agent_hooks/cursor-pre-tool-use.json"),
    ),
];

/// Built `arcctl hooks install <vendor> --scope user` in the fixture HOME.
pub fn install(daemon: &Daemon, vendor: &str) {
    let mut command = daemon.arcctl(&daemon.home);
    command.args(["hooks", "install", vendor, "--scope", "user"]);
    let output = daemon.output(&mut command, "arcctl hooks install");
    assert!(output.status.success(), "{vendor}: {output:?}");
}

/// The ARC hook command exactly as the vendor's settings file records it.
pub fn installed_command(home: &Path, settings: &str, key: &str, marker: &str) -> String {
    let value: Value = serde_json::from_slice(&fs::read(home.join(settings)).unwrap()).unwrap();
    let commands: Vec<String> = value["hooks"][key]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|entry| match entry["hooks"].as_array() {
            Some(handlers) => handlers.iter().map(|h| h["command"].clone()).collect(),
            None => vec![entry["command"].clone()],
        })
        .filter_map(|command| command.as_str().map(str::to_owned))
        .filter(|command| command.contains(marker))
        .collect();
    assert_eq!(commands.len(), 1, "{settings}: {commands:?}");
    commands.into_iter().next().unwrap()
}

/// Run one recorded hook command with `event` on stdin, as the vendor's
/// shell would, in the fixture's isolated environment.
///
/// The shared watchdog (`Daemon::output`) gives every child a null stdin,
/// so the shell itself opens the event file as its standard input before
/// running the recorded command verbatim on the next line.
pub fn run_hook(daemon: &Daemon, command: &str, event: &Value, input: PathBuf) -> Output {
    fs::write(&input, serde_json::to_vec(event).unwrap()).unwrap();
    let input = input.to_str().expect("UTF-8 fixture path");
    let script = format!("exec <'{}'\n{command}", input.replace('\'', "'\\''"));
    // The same isolated environment as built arcctl, started by /bin/sh.
    let process = daemon.arcctl(&daemon.home);
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", &script]).env_clear();
    for (name, value) in process.get_envs() {
        if let Some(value) = value {
            shell.env(name, value);
        }
    }
    shell
        .current_dir(&daemon.home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    daemon.output(&mut shell, "installed hook")
}

/// The rewritten command in a vendor's PreToolUse response.
pub fn rewritten(vendor: &str, response: &Value) -> Option<String> {
    let input = match vendor {
        "cursor" => &response["updated_input"],
        _ => &response["hookSpecificOutput"]["updatedInput"],
    };
    input["command"].as_str().map(str::to_owned)
}

/// Seam: with the three hooks installed in one temporary HOME by built
/// `arcctl` and a daemon whose switches are at their ON default, each
/// recorded hook command rewrites a contract-derived `cargo build` event
/// to ARC's managed `hook-exec` route and keeps the rest of the tool input.
#[test]
fn seam_three_installed_hooks_rewrite_with_the_switch_at_its_on_default() {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    let project = daemon.fixture.root.join("project");
    fs::create_dir_all(&project).unwrap();
    for (vendor, ..) in VENDORS {
        install(&daemon, vendor);
    }
    for (vendor, settings, key, marker, event) in VENDORS {
        let command = installed_command(&daemon.home, settings, key, marker);
        // The quoted absolute arcctl the installer recorded.
        let (arcctl, _) = command
            .split_once(&format!(" hooks run {vendor}"))
            .expect("recorded hook command");
        assert!(
            arcctl.starts_with("'/") && arcctl.ends_with('\''),
            "{command}"
        );
        let mut event: Value = serde_json::from_str(event).unwrap();
        event["cwd"] = json!(project);
        event["tool_input"]["command"] = json!("cargo build");
        let input = daemon.fixture.root.join(format!("{vendor}-event.json"));
        let output = run_hook(&daemon, &command, &event, input);
        assert_eq!(output.status.code(), Some(0), "{vendor}: {output:?}");
        let response: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{vendor}: {error}: {output:?}"));
        let managed = rewritten(vendor, &response).expect("rewritten command");
        assert!(
            managed.starts_with(&format!("{arcctl} hook-exec ")),
            "{managed}"
        );
        assert!(managed.ends_with(" -- cargo build"), "{managed}");
    }
    daemon.stop();
}

/// VND-007 items 1-2, VND-014 items 1-2 (Cursor): Cursor OFF through built
/// arcctl passes its contract-derived events through unchanged, the stub
/// runs exactly once as with ARC absent, no ARC row changes, Claude Code and
/// Codex are still rewritten, admitted and recorded, and ON restores the
/// rewrite.
#[test]
fn vnd_014_cursor_off_passes_through_unchanged_and_claude_code_and_codex_are_managed() {
    bypass::vendor_switched_off_bypasses_arc_and_the_others_are_managed("cursor");
}

/// The same with Claude Code OFF, including its SessionStart and SessionEnd
/// events: no session, adapter or job record is written.
#[test]
fn vnd_014_claude_code_off_passes_through_unchanged_and_codex_and_cursor_are_managed() {
    bypass::vendor_switched_off_bypasses_arc_and_the_others_are_managed("claude");
}

/// The same with Codex OFF.
#[test]
fn vnd_014_codex_off_passes_through_unchanged_and_claude_code_and_cursor_are_managed() {
    bypass::vendor_switched_off_bypasses_arc_and_the_others_are_managed("codex");
}
