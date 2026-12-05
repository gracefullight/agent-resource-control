//! Unit tests of the generated-extension writer: header ownership, the
//! override scan's module order, and the shell-event answer.
use super::*;

fn spec() -> &'static ExtensionSpec {
    &super::super::SPEC
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn dir(name: &str) -> Dir {
    let random = arc_core::process_identity::random_job_id().unwrap();
    let path = std::env::temp_dir().join(format!("arc-ext-{name}-{}", &random[..12]));
    fs::create_dir_all(&path).unwrap();
    Dir(path)
}

#[test]
fn the_header_names_undo_and_only_an_arc_file_is_recognised() {
    let workspace = Path::new("/w o'k");
    let text = render(
        spec(),
        Scope::Workspace,
        Some(workspace),
        "/bin/arc ctl",
        &["/w o'k/.pi".into()],
    );
    let mut lines = text.lines();
    assert!(lines
        .next()
        .unwrap()
        .starts_with("// ARC-owned Pi extension"));
    assert_eq!(
        lines.next().unwrap(),
        "// Undo: arcctl hooks uninstall pi --scope workspace --workspace '/w o'\\''k'"
    );
    let record = marker(spec(), text.as_bytes()).unwrap();
    assert_eq!(record["command"], "'/bin/arc ctl' hooks run pi");
    assert_eq!(record["created"], json!(["/w o'k/.pi"]));
    assert!(
        text.contains("const ARC_ARCCTL = \"/bin/arc ctl\";"),
        "{text}"
    );
    // A user's file, another vendor's ARC file and a damaged marker are
    // not ARC's Pi file.
    assert!(marker(spec(), b"export default function (pi) {}\n").is_none());
    let opencode = render(
        &super::super::super::opencode::SPEC,
        Scope::User,
        None,
        "/a",
        &[],
    );
    assert!(marker(spec(), opencode.as_bytes()).is_none());
    let damaged = text.replacen("// arc-extension-v1 {", "// arc-extension-v1 [", 1);
    assert!(marker(spec(), damaged.as_bytes()).is_none());
}

#[test]
fn a_later_module_registering_the_same_hook_is_reported_by_position() {
    let d = dir("scan");
    let arc = d.0.join("arc-pi.ts");
    assert_eq!(scan(spec(), &arc), HookScan::NotInstalled);
    fs::write(&arc, "export default function () {}\n").unwrap();
    assert_eq!(scan(spec(), &arc), HookScan::NotInstalled, "not ARC's");
    fs::write(&arc, render(spec(), Scope::User, None, "/a", &[])).unwrap();
    fs::write(d.0.join("aaa.ts"), "pi.on(\"tool_call\", () => {})").unwrap();
    fs::write(d.0.join("zz-other.ts"), "pi.on('session_start', () => {})").unwrap();
    fs::write(d.0.join("zz-patch.js"), "pi.on(`tool_call`, (e) => {})").unwrap();
    fs::create_dir(d.0.join("zzz-pkg")).unwrap();
    fs::write(d.0.join("zzz-pkg/index.ts"), "pi.on('tool_call', f)").unwrap();
    fs::write(d.0.join("notes.md"), "'tool_call'").unwrap();
    assert_eq!(
        scan(spec(), &arc),
        HookScan::Installed {
            position: 2,
            command: "'/a' hooks run pi".into(),
            overriding: vec![4, 5],
            guard: false,
        }
    );
}

#[test]
fn only_a_literal_bash_tool_call_is_managed() {
    let context = HookContext {
        executable: Some(PathBuf::from("/bin/sh")),
    };
    let event = |name: &str, tool: &str, command: &str| {
        json!({"hook_event_name": name, "tool_name": tool, "cwd": "/tmp",
               "session_id": "s", "tool_use_id": "t",
               "tool_input": {"command": command}})
    };
    let managed =
        handle(spec(), &event("tool_call", "bash", "cargo build"), &context).expect("managed");
    let command = managed["command"].as_str().unwrap();
    assert!(command.starts_with("'/bin/sh' hook-exec "), "{command}");
    assert!(command.ends_with(" -- cargo build"), "{command}");
    for other in [
        event("tool_call", "read", "cargo build"),
        event("tool_result", "bash", "cargo build"),
        event("tool_call", "bash", "ls"),
        json!({"hook_event_name": "tool_call", "tool_name": "bash", "cwd": "rel",
               "tool_input": {"command": "cargo build"}}),
    ] {
        assert_eq!(handle(spec(), &other, &context), None, "{other}");
    }
    assert_eq!(
        wire_response(&managed).unwrap(),
        serde_json::to_vec(&json!({"command": command})).unwrap()
    );
}
