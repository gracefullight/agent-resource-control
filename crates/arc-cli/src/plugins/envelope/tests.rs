use super::*;
use serde_json::json;

fn envelope(adapter: &str, command: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "adapter_id": adapter,
        "instance_id": "acme-1",
        "session_id": "session-1",
        "tool_call_id": "call-1",
        "event_id": "call-1:pre",
        "working_directory": "/fixture/project",
        "original_shell_command": command,
        "execution_surface": "shell",
        "timestamp": "2026-11-28T00:00:00Z",
    }))
    .unwrap()
}

fn context() -> HookContext {
    HookContext {
        executable: std::env::current_exe().ok(),
    }
}

fn off(_: &str) -> bool {
    false
}

/// A recognised build becomes the official hooks' managed command, with
/// no vendor attribution; every other case is `allow`.
#[test]
fn a_recognised_build_is_replaced_and_everything_else_is_allowed() {
    let answer = respond("acme", &envelope("acme", "cargo build"), &context(), &off);
    let AdapterPreExecutionResult::Replace {
        replacement,
        passthrough_fields,
    } = answer
    else {
        panic!("{answer:?}")
    };
    assert!(replacement.contains(" hook-exec "), "{replacement}");
    assert!(replacement.ends_with(" -- cargo build"), "{replacement}");
    assert!(!replacement.contains("--arc-vendor"), "{replacement}");
    assert!(passthrough_fields.is_empty());
    let mut relative: serde_json::Value =
        serde_json::from_slice(&envelope("acme", "cargo build")).unwrap();
    relative["working_directory"] = json!(null);
    let relative = serde_json::to_vec(&relative).unwrap();
    for (adapter, bytes) in [
        ("acme", envelope("acme", "ls -la")),
        ("acme", envelope("other", "cargo build")),
        // An official id is refused even when the envelope agrees with it.
        ("codex", envelope("codex", "cargo build")),
        ("claude", envelope("claude", "cargo build")),
        ("acme", b"not json".to_vec()),
        ("acme", relative),
        ("acme", vec![b' '; sdk::MAX_ENVELOPE_BYTES + 1]),
    ] {
        assert_eq!(
            respond(adapter, &bytes, &context(), &off),
            AdapterPreExecutionResult::Allow,
            "{}",
            String::from_utf8_lossy(&bytes[..bytes.len().min(80)])
        );
    }
}

/// The global and the community switch and an SSH session pass every
/// envelope through.
#[test]
fn the_global_and_community_switches_answer_allow() {
    for switch in ["ARC_HOOKS_DISABLED", sdk::COMMUNITY_SWITCH_ENV, SSH] {
        let env = |name: &str| name == switch;
        assert_eq!(
            respond("acme", &envelope("acme", "cargo build"), &context(), &env),
            AdapterPreExecutionResult::Allow,
            "{switch}"
        );
    }
    // No other variable is read as a switch: with every name but these
    // three on (each official vendor's switch included), the build is
    // still managed.
    let env = |name: &str| !["ARC_HOOKS_DISABLED", sdk::COMMUNITY_SWITCH_ENV, SSH].contains(&name);
    assert!(matches!(
        respond("acme", &envelope("acme", "cargo build"), &context(), &env),
        AdapterPreExecutionResult::Replace { .. }
    ));
}

/// Without a usable arcctl the answer fails open to `allow`.
#[test]
fn a_missing_executable_fails_open() {
    let context = HookContext { executable: None };
    assert_eq!(
        respond("acme", &envelope("acme", "cargo build"), &context, &off),
        AdapterPreExecutionResult::Allow
    );
}

/// The entry point's own official-id guard, with the decoder's refusal out
/// of the way: an envelope built without `decode_envelope` that names an
/// official id is still answered `allow`, while the same envelope under a
/// community id is managed.
#[test]
fn the_entry_point_refuses_an_official_id_by_itself() {
    let raw = |adapter: &str| -> ToolExecutionEnvelope {
        let mut value: serde_json::Value =
            serde_json::from_slice(&envelope("acme", "cargo build")).unwrap();
        value["adapter_id"] = json!(adapter);
        serde_json::from_value(value).unwrap()
    };
    assert!(matches!(
        answer("acme", Some(raw("acme")), &context()),
        AdapterPreExecutionResult::Replace { .. }
    ));
    for vendor in arc_ipc::plugins::VendorId::ALL {
        let id = vendor.as_str();
        let official = raw(id);
        assert!(
            sdk::decode_envelope(&serde_json::to_value(&official).unwrap()).is_err(),
            "{id}: the decoder alone would refuse it"
        );
        assert_eq!(
            answer(id, Some(official), &context()),
            AdapterPreExecutionResult::Allow,
            "{id}"
        );
    }
    assert_eq!(
        answer("claude", Some(raw("claude")), &context()),
        AdapterPreExecutionResult::Allow
    );
}
