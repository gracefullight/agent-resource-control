//! VND-003 qwen-code: the native extension (`plugins/package/qwen_code.rs`
//! cites qwenlm.github.io/qwen-code-docs/en/users/extension/introduction).
//! The install places `arc/` in `~/.qwen/extensions/` (user scope only; the
//! docs name no workspace extension directory) and edits no settings file.
//! The extension carries no hook: its `QWEN.md` context tells the model to
//! run builds as `arcctl exec -- <command>`, which this test drives through
//! the real daemon under a held Build permit.
use crate::{
    coordination,
    vendor_lane_support::{assert_unchanged, eventually, snapshot, Lane},
    vendor_packages_a_common as common,
};
use arc_ipc::plugins::VendorId;
use common::PackageVendor;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

const MANIFEST: &str = "qwen-extension.json";
const CONTEXT: &str = "QWEN.md";

/// The documented qwen-extension.json keys (Extension introduction).
const KEYS: &[&str] = &[
    "name",
    "version",
    "mcpServers",
    "channels",
    "contextFileName",
    "commands",
    "skills",
    "agents",
    "workflows",
    "settings",
];

fn check_files(files: &BTreeMap<String, Vec<u8>>) {
    let manifest: Value = serde_json::from_slice(&files[MANIFEST]).unwrap();
    for key in manifest.as_object().unwrap().keys() {
        assert!(
            KEYS.contains(&key.as_str()),
            "qwen-extension.json has undocumented key {key}"
        );
    }
    assert_eq!(manifest["name"], "arc");
    assert_eq!(manifest["contextFileName"], "QWEN.md");
    assert!(manifest["version"].is_string());
    let context = std::str::from_utf8(&files[CONTEXT]).expect("QWEN.md is UTF-8");
    assert!(
        context.contains("arcctl exec -- "),
        "the context names the ARC route"
    );
}

// The extension has no hook; these satisfy the spec but are never driven.
fn event(cwd: &Path, session: &str, tool_call: &str, command: &str) -> Value {
    json!({
        "session_id": session, "cwd": cwd, "hook_event_name": "PreToolUse",
        "tool_name": "run_shell_command", "tool_use_id": tool_call,
        "tool_input": {"command": command},
    })
}

fn reply(reply: &Value, _event: &Value) -> String {
    reply["hookSpecificOutput"]["updatedInput"]["command"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The command the installed extension's context file tells the model to
/// run for `command`: its indented `arcctl exec -- <...>` template line.
fn instructed(root: &Path, command: &str) -> String {
    let manifest: Value = serde_json::from_slice(&fs::read(root.join(MANIFEST)).unwrap()).unwrap();
    let context = manifest["contextFileName"].as_str().unwrap();
    let text = fs::read_to_string(root.join(context)).unwrap();
    let template = text
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .find(|line| line.contains("<original command and arguments>"))
        .unwrap_or_else(|| panic!("no instructed template in {context}: {text}"));
    let source = template.replace("<original command and arguments>", command);
    assert!(
        text.contains(&format!("`{command}` becomes `{source}`")),
        "{context} gives the example: {text}"
    );
    source
}

const VENDOR: PackageVendor = PackageVendor {
    id: VendorId::QwenCode,
    generated: &[MANIFEST, CONTEXT],
    user_root: ".qwen/extensions/arc",
    workspace_root: None,
    settings: None,
    hook: None,
    event,
    reply,
    attribution: "vendor_ext='qwen-code'",
    check_files,
};

#[test]
fn vnd_003_qwen_code_package_generates_installs_exec_governs_and_undo_restores() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    common::generation(&lane, &VENDOR);
    common::double_hook_refusal(&lane, &VENDOR);

    // The user's own hook settings are unrelated to the extension and stay
    // byte for byte; the extension install edits no settings file.
    let settings = lane.home().join(".qwen/settings.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let original = b"{\"general\":{\"vimMode\":true},\"model\":{\"name\":\"qwen3-coder-plus\"}}\n";
    fs::write(&settings, original).unwrap();
    let user_root = lane.home().join(VENDOR.user_root);
    let mut paths = vec![settings.clone()];
    for file in VENDOR.generated {
        paths.push(user_root.join(file));
    }
    let before = snapshot(&paths);

    let (undo_user, _) = common::install(&lane, &VENDOR, "user", None);

    // The docs name no workspace extension directory: a workspace install is
    // refused without a write.
    let project = lane.project.to_str().unwrap();
    let refused = lane.arcctl(&[
        "plugins",
        "install",
        "qwen-code",
        "--scope",
        "workspace",
        "--workspace",
        project,
    ]);
    assert!(!refused.status.success(), "{refused:?}");
    let message = String::from_utf8(refused.stderr).unwrap();
    assert!(
        message.contains("PLUGINS_INSTALL_SCOPE_UNSUPPORTED"),
        "{message}"
    );
    assert!(message.contains("Nothing was written."), "{message}");
    assert!(
        !lane.project.join(".qwen/extensions").exists(),
        "no workspace write"
    );

    // The route the installed context file instructs, read from the
    // installed extension (its `contextFileName`), waits on a held Build
    // permit then runs once, unchanged, through the real daemon.
    let source = instructed(&user_root, "cargo build");
    assert_eq!(source, "arcctl exec -- cargo build");
    common::arcctl_on_path(&lane);
    let expected = lane.direct("cargo build");
    assert_eq!(lane.stub.count(), 1);
    let holder = lane.hold_build_permit();
    let mut run = lane.spawn(&lane.project, &source, &[]);
    eventually("the managed build is queued behind the holder", || {
        lane.queued() == 1
    });
    assert_eq!(lane.stub.count(), 1, "the managed build waits");
    holder.release();
    let status = run.wait("managed build");
    assert_eq!(lane.stub.count(), 2, "exactly one start");
    let ran = lane.stub.last(run.stdout(), run.stderr(), status.code());
    assert!(assert_unchanged(ran, &expected), "it waited in the queue");

    common::undo_verbatim(&lane, &[undo_user], &before);
    assert!(!user_root.exists(), "the extension is removed");
    assert_eq!(
        fs::read(&settings).unwrap(),
        original,
        "the settings are byte-exact"
    );
}
