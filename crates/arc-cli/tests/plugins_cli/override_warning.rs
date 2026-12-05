//! Lane C cases (VND-015): the override warning in `plugins list` and
//! `plugins health` with and without a later PreToolUse entry on the same
//! tool, and the order of the user's other hooks across install and
//! uninstall for Claude Code, Codex and Cursor.
use crate::{
    coordination,
    health::{arcctl, health, install, read_json, user_entry, witness_hook, VENDORS},
    native,
    plugins_daemon::Daemon,
};
use arc_ipc::plugins::{health::OverrideWarning, VendorId};
use serde_json::{json, Value};
use std::fs;

fn vendor_id(spelling: &str) -> VendorId {
    match spelling {
        "claude" => VendorId::ClaudeCode,
        "codex" => VendorId::Codex,
        _ => VendorId::Cursor,
    }
}

/// The shell tool each vendor's ARC entry handles, and another tool.
fn tools(key: &str) -> (&'static str, &'static str) {
    if key == "preToolUse" {
        ("^Shell$", "^Read$")
    } else {
        ("Bash", "Edit|Write")
    }
}

/// `plugins list --json`: the validated record on stdout, warnings on
/// stderr as JSON lines.
fn list_warnings(daemon: &Daemon) -> Vec<OverrideWarning> {
    let output = arcctl(daemon, &["plugins", "list", "--json"]);
    assert!(output.status.success(), "{output:?}");
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    arc_ipc::plugins::decode_report(&value).expect("stdout stays the record");
    String::from_utf8(output.stderr)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")))
        .collect()
}

/// VND-015 item 1: for each vendor, a user entry after ARC's on the same
/// tool is reported by `plugins list` (stderr JSON lines) and `plugins
/// health` (report and text) with ARC's and the entry's positions and the
/// fixed fix text; the same entry on another tool, which the vendor's
/// documented matcher semantics keep away from the shell input, is not; and
/// without it neither command warns. The entry is never run or printed.
#[test]
fn override_warning_appears_for_a_later_hook_on_the_same_tool_and_not_otherwise() {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    for (vendor, ..) in VENDORS {
        install(&daemon, vendor);
    }
    let (script, ran) = witness_hook(&daemon, "later-hook");
    assert!(list_warnings(&daemon).is_empty());
    for (vendor, settings, key) in VENDORS {
        let id = vendor_id(vendor);
        let path = daemon.home.join(settings);
        let original = fs::read(&path).unwrap();
        let (same, other) = tools(key);
        for (matcher, warned) in [(same, true), (other, false)] {
            // Each case starts from the installed bytes, so an entry added
            // by the previous case does not remain.
            let mut value: Value = serde_json::from_slice(&original).unwrap();
            let entries = value["hooks"][key].as_array_mut().unwrap();
            let arc = entries.len();
            entries.push(user_entry(key, &script, Some(matcher)));
            fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
            let expected = warned.then(|| OverrideWarning {
                vendor: id,
                settings_file: path.display().to_string(),
                arc_position: arc as u32,
                overriding_position: arc as u32 + 1,
            });
            assert_eq!(
                list_warnings(&daemon),
                Vec::from_iter(expected.clone()),
                "{vendor} {matcher}"
            );
            let (output, report) = health(&daemon);
            let entry = report.vendors.iter().find(|v| v.vendor == id).unwrap();
            assert_eq!(
                entry.override_warnings,
                Vec::from_iter(expected),
                "{vendor} {matcher}"
            );
            // The text form, once per warned case (each health run probes).
            let text = if warned {
                let text =
                    String::from_utf8(arcctl(&daemon, &["plugins", "health"]).stdout).unwrap();
                let line = format!(
                    "place {key} entry {} after ARC's entry {arc} for the ",
                    arc + 1
                );
                assert!(
                    text.contains(&line) && text.contains(&path.display().to_string()),
                    "{text}"
                );
                assert!(text.contains("Fix: move ARC's entry after it or remove that hook."));
                assert_eq!(
                    text.matches("  No later hook overrides ARC\n").count(),
                    2,
                    "{text}"
                );
                text
            } else {
                String::new()
            };
            for shown in [&output.stdout, &output.stderr, &text.into_bytes()] {
                assert!(!String::from_utf8_lossy(shown).contains(&script));
            }
        }
        fs::write(&path, original).unwrap();
    }
    assert!(list_warnings(&daemon).is_empty());
    assert!(!ran.exists(), "a user hook ran");
    daemon.stop();
}

/// VND-015 item 2: install then uninstall through built `arcctl` keeps the
/// user's other PreToolUse entries in their order for Claude Code, Codex
/// and Cursor: ARC's entry is added without moving them, and uninstall
/// leaves exactly the user's original list and other settings.
#[test]
fn install_and_uninstall_keep_the_order_of_the_users_other_hooks() {
    let fixture = native::Fixture::with_binary(crate::plugins_daemon::daemon_binary());
    let home = fixture.root.join("home");
    let daemon = Daemon {
        process: None,
        fixture,
        home,
        path: "/usr/bin:/bin".into(),
    };
    for (vendor, settings, key) in VENDORS {
        let path = daemon.home.join(settings);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (same, other) = tools(key);
        let users: Vec<Value> = [
            ("/u/first", Some(same)),
            ("/u/second", Some(other)),
            ("/u/third", None),
        ]
        .iter()
        .map(|(command, matcher)| user_entry(key, command, *matcher))
        .collect();
        let mut settings = json!({"hooks": {key: users.clone()}, "user": {"keep": [1, 2]}});
        if key == "preToolUse" {
            settings["version"] = json!(1);
        }
        fs::write(&path, serde_json::to_vec_pretty(&settings).unwrap()).unwrap();
        install(&daemon, vendor);
        let installed = read_json(&path);
        let entries = installed["hooks"][key].as_array().unwrap();
        let kept: Vec<_> = entries
            .iter()
            .filter(|e| users.contains(e))
            .cloned()
            .collect();
        assert_eq!(kept, users, "{vendor}: install reordered the user's hooks");
        assert_eq!(entries.len(), users.len() + 1, "{vendor}");
        assert_eq!(installed["user"], settings["user"]);
        let output = arcctl(&daemon, &["hooks", "uninstall", vendor, "--scope", "user"]);
        assert!(output.status.success(), "{vendor}: {output:?}");
        let removed = read_json(&path);
        assert_eq!(removed["hooks"][key], json!(users), "{vendor}");
        assert_eq!(removed["user"], settings["user"]);
    }
}
