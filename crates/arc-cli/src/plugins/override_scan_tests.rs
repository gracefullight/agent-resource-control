//! VND-015 item 1 over settings files: which later entries can replace
//! ARC's updated input, their positions, and a message that never quotes
//! the other entry. The built-binary cases are `plugins_cli::override_warning`.
use super::*;
use serde_json::json;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn dir() -> Dir {
    let id = arc_core::process_identity::random_job_id().unwrap();
    let path = PathBuf::from("/tmp").join(format!("arc-override-scan-{id}"));
    fs::create_dir(&path).unwrap();
    Dir(path)
}

const SECRET: &str = "/opt/private/user-hook --token=do-not-print";

fn arc(vendor: VendorId) -> Value {
    match vendor {
        VendorId::Cursor => json!({
            "command": "'/fixture/arcctl' hooks run cursor # ARC_CURSOR_HOOK_V1",
            "matcher": "^Shell$",
        }),
        VendorId::Codex => json!({"matcher": "Bash", "hooks": [{"type": "command",
            "command": "'/fixture/arcctl' hooks run codex # ARC Codex hook id=0123"}]}),
        _ => json!({"matcher": "Bash", "hooks": [{"type": "command",
            "command": "'/fixture/arcctl' hooks run claude # ARC Claude Code hook id=0123"}]}),
    }
}

fn other(vendor: VendorId, matcher: Option<&str>) -> Value {
    let mut entry = match vendor {
        VendorId::Cursor => json!({"command": SECRET}),
        _ => json!({"hooks": [{"type": "command", "command": SECRET}]}),
    };
    if let Some(matcher) = matcher {
        entry["matcher"] = json!(matcher);
    }
    entry
}

fn write(root: &Path, vendor: VendorId, entries: Vec<Value>) -> PathBuf {
    let (key, _) = vocabulary(vendor);
    let path = root.join(format!("{}.json", vendor.as_str()));
    let mut value = json!({"hooks": {key: entries}});
    if vendor == VendorId::Cursor {
        value["version"] = json!(1);
    }
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    path
}

fn warnings(scan: Scan) -> Vec<(u32, u32)> {
    match scan {
        Scan::Installed(entry) => entry
            .warnings
            .into_iter()
            .map(|w| (w.arc_position, w.overriding_position))
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn matchers_select_the_shell_tool_by_documented_name_or_any_pattern() {
    for (matcher, tool, expected) in [
        (None, "Bash", true),
        (Some(""), "Bash", true),
        (Some("*"), "Bash", true),
        (Some("Bash"), "Bash", true),
        (Some("Edit|Bash"), "Bash", true),
        (Some("^Shell$"), "Shell", true),
        (Some("Bash.*"), "Bash", true),
        (Some("Edit|Write"), "Bash", false),
        (Some("^Read$"), "Shell", false),
        (Some("Shell"), "Bash", false),
    ] {
        let value = matcher.map(|m| json!(m));
        assert_eq!(matches_tool(value.as_ref(), tool), expected, "{matcher:?}");
    }
}

/// For each vendor: a later entry on the shell tool is reported with both
/// 1-based positions; an earlier one, one on another tool, or none is not.
#[test]
fn only_a_later_entry_on_the_same_tool_is_reported_by_position() {
    let root = dir();
    // The adapters whose entry shapes `arc` and `other` write; each lane's
    // binary covers its own vendor's settings shape.
    for vendor in [VendorId::ClaudeCode, VendorId::Codex, VendorId::Cursor] {
        let (_, tool) = vocabulary(vendor);
        let later = write(
            &root.0,
            vendor,
            vec![
                other(vendor, Some("Edit")),
                arc(vendor),
                other(vendor, Some(tool)),
            ],
        );
        assert_eq!(warnings(scan(vendor, &later)), [(2, 3)], "{vendor:?}");
        let any = write(&root.0, vendor, vec![arc(vendor), other(vendor, None)]);
        assert_eq!(warnings(scan(vendor, &any)), [(1, 2)], "{vendor:?}");
        let clean = write(
            &root.0,
            vendor,
            vec![
                other(vendor, Some(tool)),
                arc(vendor),
                other(vendor, Some("Edit|Write")),
            ],
        );
        assert_eq!(warnings(scan(vendor, &clean)), [], "{vendor:?}");
        let alone = write(&root.0, vendor, vec![arc(vendor)]);
        assert_eq!(warnings(scan(vendor, &alone)), [], "{vendor:?}");
        let none = write(&root.0, vendor, vec![other(vendor, Some(tool))]);
        assert_eq!(scan(vendor, &none), Scan::NotInstalled);
    }
    assert_eq!(
        scan(VendorId::Codex, &root.0.join("absent.json")),
        Scan::NotInstalled
    );
    let broken = root.0.join("broken.json");
    fs::write(&broken, b"{").unwrap();
    assert_eq!(
        scan(VendorId::Codex, &broken),
        Scan::Unreadable(broken.clone())
    );
}

/// The fixed template names vendor, file, positions, consequence and the
/// manual fix, and never the other entry's content.
#[test]
fn the_warning_names_positions_and_the_fix_but_never_the_other_entry() {
    let root = dir();
    let path = write(
        &root.0,
        VendorId::ClaudeCode,
        vec![
            arc(VendorId::ClaudeCode),
            other(VendorId::ClaudeCode, Some("Bash")),
        ],
    );
    let Scan::Installed(entry) = scan(VendorId::ClaudeCode, &path) else {
        panic!("installed");
    };
    let text = message(&entry.warnings[0]);
    assert_eq!(
        text,
        format!(
            "Warning: Claude Code settings {} place PreToolUse entry 2 after ARC's entry 1 for the \
             Bash tool. It may replace ARC's command change, so ARC may not handle that tool call. \
             Fix: move ARC's entry after it or remove that hook.",
            path.display()
        )
    );
    let wire = serde_json::to_string(&entry.warnings).unwrap();
    for shown in [&text, &wire] {
        assert!(
            !shown.contains("user-hook") && !shown.contains("do-not-print"),
            "{shown}"
        );
    }
    assert!(entry.command.contains("# ARC Claude Code hook id="));
}
