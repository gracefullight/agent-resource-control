//! DEC-023 item 8 and G-10 item 5 for a hook-only vendor: `arcctl setup
//! install --yes --vendor cursor` installs ARC's Cursor hook through the
//! frozen `plugins::install_user_scope` seam (`arcctl plugins install
//! cursor`, which takes the `arcctl hooks install` route), and `arcctl setup
//! uninstall --yes` removes it with every non-ARC file byte-identical.
use crate::{
    coordination,
    policy_daemon::{Mode, PolicyDaemon},
    rig::{snapshot, stdout, Rig},
};
use serde_json::{json, Value};
use std::fs;

/// The ARC Cursor hook marker (`agent_hooks/cursor.rs`).
const CURSOR_MARKER: &str = "ARC_CURSOR_HOOK_V1";

/// Another product's Cursor hook on the event ARC appends to, and the
/// user's own settings, in the Cursor installer's canonical encoding.
fn cursor_hooks() -> Vec<u8> {
    let value = json!({"version": 1, "hooks": {
        "preToolUse": [{"command": "/opt/other-product/cursor-guard", "matcher": "Shell"}],
        "beforeShellExecution": [{"command": "other-cursor-hook"}],
    }});
    let mut bytes = serde_json::to_vec_pretty(&value).unwrap();
    bytes.push(b'\n');
    bytes
}

/// The setup round trip with `--vendor cursor`, the explicit launchctl
/// stub and a real daemon: ARC's Cursor entry is appended after the other
/// product's hook, which stays first and unchanged; after uninstall HOME is
/// byte-identical (the Cursor hooks file, the other vendors' settings, the
/// project, browser profile and transcript) and no ARC entry, lock sidecar,
/// plist or prefix remains.
#[test]
fn dec_023_setup_installs_and_removes_a_hook_only_vendor_through_plugins_install() {
    let _serial = coordination::serial();
    let rig = Rig::new(PolicyDaemon::prepare(Mode::Production));
    let hooks = rig.home().join(".cursor/hooks.json");
    fs::write(&hooks, cursor_hooks()).unwrap();
    let before = snapshot(rig.home());

    let install = rig.arcctl(&["setup", "install", "--yes", "--vendor", "cursor"]);
    assert!(install.status.success(), "{install:?}");
    let notice = String::from_utf8_lossy(&install.stderr);
    assert!(
        notice.contains(
            "ARC hook install notice for Cursor (user scope). Nothing has been written yet."
        ),
        "{notice}"
    );
    assert!(stdout(&install).contains("Installed ARC (full mode)."));
    let installed: Value = serde_json::from_slice(&fs::read(&hooks).unwrap()).unwrap();
    let entries = installed["hooks"]["preToolUse"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{installed}");
    assert_eq!(entries[0]["command"], "/opt/other-product/cursor-guard");
    let arc = entries[1]["command"].as_str().unwrap();
    assert!(
        arc.contains(" hooks run cursor ") && arc.contains(CURSOR_MARKER),
        "{arc}"
    );
    assert_eq!(
        installed["hooks"]["beforeShellExecution"],
        json!([{"command": "other-cursor-hook"}])
    );

    let rig = Rig {
        daemon: rig.daemon.start(),
        log: rig.log,
    };
    let uninstall = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(uninstall.status.success(), "{uninstall:?}");
    let text = stdout(&uninstall);
    assert!(text.contains("Uninstalled ARC.\n"), "{text}");
    assert!(text.contains("  ARC adapter hooks: cursor\n"), "{text}");

    assert_eq!(fs::read(&hooks).unwrap(), cursor_hooks());
    assert!(!fs::read_to_string(&hooks).unwrap().contains(CURSOR_MARKER));
    assert!(!rig.home().join(".cursor/.hooks.json.arc.lock").exists());
    assert_eq!(snapshot(rig.home()), before);
    let again = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(again.status.success(), "{again:?}");
    assert_eq!(snapshot(rig.home()), before);
}
