//! Lane B: the Guard decision shared by Kiro, Command Code and DeepSeek
//! Harness (SRS §5.3-§5.6; contract `.arc-verify/phase-2-vendor-adapters`).
//!
//! None of the three vendors documents a command rewrite that ARC uses:
//! Kiro's `updatedInput` (CLI 3.4.0+) is deliberately not used, Command
//! Code documents no `updatedInput`, and DeepSeek Harness states that
//! "Arguments cannot be rewritten". Each one documents a pre-execution
//! block, so each is a Guard: a governed local command is denied and the
//! denial names the exact managed command the agent should run instead,
//! following the Cursor Guard pattern (`agent_hooks/cursor/guard.rs`).
//!
//! [`decide`] denies only when every check passes: ARC's disable variables
//! are unset and the session is local; the command is not already managed;
//! it is one simple command of plain words, so its exact argv can be named;
//! the hook's own `arcctl` is an absolute executable; and the daemon holding
//! the switch advertisement classifies it as a governed local class (BUILD,
//! TEST, LINT, TYPECHECK, DEV_SERVER, WATCH) while the Governor is ON. A
//! vendor switch that is OFF never reaches here: the shared vendor gate
//! passes the event through first. Every other case, including any daemon
//! failure, is `None`: the vendor's documented "no decision" (fail-open).
//!
//! The managed command is `'<arcctl>' hook-exec -- <argv>` for an argv the
//! hook route accepts (`hooks::literal_argv`), carrying the domain-separated
//! `--arc-event <key>` of `hooks::event_key` when the event names both a
//! session and a tool call, so a repeated delivery joins the same job; the
//! shared `usage_fields::annotate` then adds `--arc-vendor` and the session
//! digest at [`MANAGED`]. Any other governed argv is named as
//! `'<arcctl>' exec -- <argv>`. Raw ids never leave this process.
use super::super::super::super::{
    cursor::guard as cursor_guard, event_key, literal_argv as hook_route_accepts, HookContext,
};
use arc_ipc::{
    client::{advertisement, Continuity, Session},
    governor::{decode_switch_read_result, GetGovernorSwitchRequest, OPERATION_GET_SWITCH},
    plugins::switch,
    Classification, ClassifyRequest, Request, OPERATION_JOB_CLASSIFY,
};
use serde_json::{json, Value};
use std::{
    ffi::{CString, OsStr, OsString},
    os::unix::ffi::OsStrExt,
    path::Path,
    time::{Duration, Instant},
};

/// JSON pointer of the managed command in the internal Guard response.
pub(crate) const MANAGED: &str = "/managed";

/// The event field only ARC's own `plugins health` probe sets: the decision
/// is the same, and the hook answers with the internal response on stdout.
pub(crate) const PROBE_FLAG: &str = "arc_health_probe";

/// The whole budget of the daemon reads, connects included.
const BUDGET: Duration = Duration::from_secs(5);

/// The internal Guard response for `command`, or `None` to pass it through.
/// `tag` is the adapter's identity tag; `disable` its own disable variable.
pub(crate) fn decide(
    event: &Value,
    command: &str,
    tag: &str,
    disable: &str,
    context: &HookContext,
) -> Option<Value> {
    if disabled(disable) || cursor_guard::managed(command, context) {
        return None;
    }
    let argv = cursor_guard::literal_argv(command)?;
    let quoted = quoted_executable(context)?;
    let class = governed_class(command)?;
    Some(json!({
        "kind": "deny",
        "class": class,
        "original": command,
        "managed": managed_form(&quoted, &argv, tag, event),
    }))
}

/// The managed command for `argv` (see the module documentation).
pub(crate) fn managed_form(quoted: &str, argv: &[&str], tag: &str, event: &Value) -> String {
    let words: Vec<OsString> = argv.iter().map(OsString::from).collect();
    let source = argv.join(" ");
    if hook_route_accepts(&words) {
        let route = format!("{quoted} hook-exec -- {source}");
        return event_key::keyed(tag, event, &source, route);
    }
    cursor_guard::managed_command(quoted, argv)
}

/// The model- and user-facing denial; the managed command ends it.
pub(crate) fn reason(response: &Value) -> Option<String> {
    let text = |key: &str| response.get(key).and_then(Value::as_str);
    Some(format!(
        "ARC Guard denied `{}` because a local {} command must run under ARC's scheduler. {}{}",
        text("original")?,
        text("class")?,
        cursor_guard::REDIRECT,
        response.pointer(MANAGED)?.as_str()?,
    ))
}

/// Whether the raw event is ARC's own health probe.
pub(crate) fn probe(raw: &[u8]) -> bool {
    serde_json::from_slice::<Value>(raw)
        .ok()
        .is_some_and(|event| event.get(PROBE_FLAG) == Some(&Value::Bool(true)))
}

fn disabled(vendor_variable: &str) -> bool {
    let set = |name: &str| std::env::var_os(name).as_deref() == Some(OsStr::new("1"));
    set("ARC_HOOKS_DISABLED")
        || set(vendor_variable)
        || std::env::var_os("SSH_CONNECTION").is_some()
}

/// The hook's own absolute, executable `arcctl`, shell-quoted.
pub(crate) fn quoted_executable(context: &HookContext) -> Option<String> {
    let path = context.executable.as_deref()?;
    let text = path.to_str()?;
    executable(path).then(|| format!("'{}'", text.replace('\'', "'\\''")))
}

fn executable(path: &Path) -> bool {
    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: the NUL-terminated path lives through the call.
    path.is_absolute()
        && path.is_file()
        && unsafe { libc::access(c_path.as_ptr(), libc::X_OK) } == 0
}

/// The governed local class of `command` when the daemon governs it now.
fn governed_class(command: &str) -> Option<&'static str> {
    let socket = arc_core::socket_path().ok()?;
    let deadline = Instant::now() + BUDGET;
    let holder = advertisement::holder(&socket, switch::ADVERTISEMENT)?;
    let payload = serde_json::to_value(ClassifyRequest {
        command: command.to_owned(),
        shell_kind: "sh".into(),
    })
    .ok()?;
    let value = exchange(&socket, holder, OPERATION_JOB_CLASSIFY, payload, deadline)?;
    let result: Classification = serde_json::from_value(value).ok()?;
    let class = cursor_guard::governed_local(&result)?;
    governor_active(&socket, holder, deadline).then_some(class)
}

/// The Governor holds no advertisement file; the switch holder is asked,
/// and a peer without the Governor rejects the operation.
fn governor_active(socket: &Path, holder: u32, deadline: Instant) -> bool {
    let query = GetGovernorSwitchRequest::default();
    let Ok(payload) = serde_json::to_value(&query) else {
        return false;
    };
    exchange(socket, holder, OPERATION_GET_SWITCH, payload, deadline)
        .and_then(|value| decode_switch_read_result(&value, &query).ok())
        .is_some_and(|result| result.switch.enabled)
}

/// One request to the daemon whose pid is `holder`, verified as this
/// connection's authenticated peer.
fn exchange(
    socket: &Path,
    holder: u32,
    operation: &str,
    payload: Value,
    deadline: Instant,
) -> Option<Value> {
    let continuity = Continuity::default();
    let mut session =
        Session::connect_until(socket, deadline, &|| false, Some(&continuity)).ok()?;
    if continuity.identity()?.pid != holder {
        return None;
    }
    let mut request = Request::new(
        format!("arc-lane-b-guard-{}", std::process::id()),
        operation,
    );
    request.payload = payload;
    session.exchange(&request, &|| false).ok()
}

#[cfg(test)]
mod tests {
    //! These also run where this source is compiled beside a stand-in
    //! `event_digest` that names no event (the arc-daemon traffic suites),
    //! so the key-dependent checks follow the digest compiled here: they
    //! are required wherever a digest exists, as in `arcctl`.
    use super::super::super::super::super::super::event_digest;
    use super::*;

    const KEYED: &str = " hook-exec --arc-event ";

    #[test]
    fn the_managed_form_names_the_event_only_with_both_ids() {
        let digest = event_digest::sha256(&[b"x"]).is_some();
        let both = json!({"session_id": "s-1", "tool_use_id": "t-1"});
        let keyed = managed_form("'/a b/arcctl'", &["cargo", "build"], "kiro", &both);
        assert!(keyed.starts_with("'/a b/arcctl' hook-exec "), "{keyed}");
        assert_eq!(keyed.contains(KEYED), digest, "{keyed}");
        assert!(keyed.ends_with(" -- cargo build"), "{keyed}");
        for raw in ["s-1", "t-1"] {
            assert!(!keyed.contains(raw), "no raw id: {keyed}");
        }
        // The same event gives the same key; with a digest, another vendor
        // tag gives another one.
        assert_eq!(
            managed_form("'/a'", &["cargo", "build"], "kiro", &both),
            managed_form("'/a'", &["cargo", "build"], "kiro", &both)
        );
        let kiro = managed_form("'/a'", &["cargo", "build"], "kiro", &both);
        let command_code = managed_form("'/a'", &["cargo", "build"], "command-code", &both);
        assert_eq!(kiro != command_code, digest, "{kiro} / {command_code}");
        let session_only = json!({"session_id": "s-1"});
        assert_eq!(
            managed_form("'/a'", &["cargo", "build"], "kiro", &session_only),
            "'/a' hook-exec -- cargo build"
        );
        // An argv the hook route does not accept is named through exec.
        assert_eq!(
            managed_form("'/a'", &["cargo", "build", "--release"], "kiro", &both),
            "'/a' exec -- cargo build --release"
        );
    }

    #[test]
    fn the_reason_ends_with_the_managed_command_and_probes_are_flagged() {
        let response = json!({"kind": "deny", "class": "BUILD", "original": "cargo build",
            "managed": "'/a' exec -- cargo build"});
        let text = reason(&response).unwrap();
        assert!(
            text.contains("`cargo build`") && text.contains("BUILD"),
            "{text}"
        );
        let (_, managed) = text.rsplit_once(cursor_guard::REDIRECT).unwrap();
        assert_eq!(managed, "'/a' exec -- cargo build");
        assert_eq!(reason(&json!({"kind": "deny"})), None);
        assert!(probe(br#"{"arc_health_probe":true}"#));
        for other in [&br#"{"arc_health_probe":"true"}"#[..], b"{}", b"not json"] {
            assert!(!probe(other));
        }
    }

    #[test]
    fn nothing_is_denied_without_a_daemon_or_a_usable_arcctl() {
        let none = HookContext { executable: None };
        let event = json!({"session_id": "s", "tool_use_id": "t"});
        assert_eq!(
            decide(
                &event,
                "cargo build",
                "kiro",
                "ARC_HOOKS_KIRO_DISABLED",
                &none
            ),
            None
        );
        let missing = HookContext {
            executable: Some("/nonexistent/arcctl".into()),
        };
        assert_eq!(quoted_executable(&missing), None);
        // Compound and already-managed commands are never named.
        let exe = HookContext {
            executable: std::env::current_exe().ok(),
        };
        for command in ["cargo build && cargo test", "arcctl exec -- cargo build"] {
            assert_eq!(
                decide(&event, command, "kiro", "ARC_HOOKS_KIRO_DISABLED", &exe),
                None
            );
        }
    }
}
