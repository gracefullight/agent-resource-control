//! Claude Code PreToolUse/Bash transformation for the recorded local surface.
#[path = "claude/installer.rs"]
pub(crate) mod installer;

use super::{rewrite_literal, HookContext, InstallAction, Scope, VerifiedSurface};
use serde_json::{json, Value};
use std::{
    ffi::OsStr,
    path::Path,
    time::{Duration, Instant},
};

fn disabled() -> bool {
    std::env::var_os("ARC_HOOKS_DISABLED").as_deref() == Some(OsStr::new("1"))
        || std::env::var_os("ARC_HOOKS_CLAUDE_DISABLED").as_deref() == Some(OsStr::new("1"))
        || std::env::var_os("CLAUDE_CODE_REMOTE").as_deref() == Some(OsStr::new("true"))
        || std::env::var_os("SSH_CONNECTION").is_some()
}

/// Session events have no permission response. A missing or older daemon must
/// not alter the hook's exit or send the original vendor event over IPC.
pub(super) fn observe(event: &Value) {
    use arc_ipc::audit::SessionEvent;
    if disabled() {
        return;
    }
    let session_event = match event.get("hook_event_name").and_then(Value::as_str) {
        Some("SessionStart") => SessionEvent::Opened,
        Some("SessionEnd") => SessionEvent::Closed,
        _ => return,
    };
    let deadline = Instant::now() + Duration::from_millis(250);
    let Ok(socket) = arc_core::socket_path() else {
        return;
    };
    observe_at(event, session_event, &socket, deadline, |path, deadline| {
        arc_ipc::client::Session::connect_until(path, deadline, &|| false, None)
    });
}

fn observe_at(
    event: &Value,
    session_event: arc_ipc::audit::SessionEvent,
    socket: &Path,
    deadline: Instant,
    connect: impl FnOnce(&Path, Instant) -> Result<arc_ipc::client::Session, arc_ipc::client::Failure>,
) {
    use arc_ipc::audit::{AdapterObservation, SessionEvent, UnhealthyReason};
    use arc_ipc::jobs::usage::Vendor;
    let Ok(mut session) = connect(socket, deadline) else {
        return;
    };
    let send = |session: &mut arc_ipc::client::Session, observation: AdapterObservation| {
        let mut request = arc_ipc::Request::new(
            "arc-adapter-observation",
            arc_ipc::audit::OPERATION_ADAPTER_OBSERVATION,
        );
        let Ok(payload) = serde_json::to_value(observation) else {
            return false;
        };
        request.payload = payload;
        session.exchange(&request, &|| false).is_ok()
    };
    if session_event == SessionEvent::Opened
        && !send(
            &mut session,
            AdapterObservation::Detected {
                vendor: Vendor::ClaudeCode,
            },
        )
    {
        return;
    }
    let has_identity = event
        .get("session_id")
        .and_then(Value::as_str)
        .is_some_and(|id| !id.is_empty());
    let observation = match super::session_key::digest(super::Vendor::Claude, event) {
        Some(session_key) => AdapterObservation::Session {
            vendor: Vendor::ClaudeCode,
            event: session_event,
            session_key,
        },
        None => AdapterObservation::Unhealthy {
            vendor: Vendor::ClaudeCode,
            reason: if has_identity {
                UnhealthyReason::SessionDigestUnavailable
            } else {
                UnhealthyReason::MissingSessionIdentity
            },
        },
    };
    let _ = send(&mut session, observation);
}

pub(super) fn handle(event: &Value, context: &HookContext) -> Option<Value> {
    handle_verified(event, context, Some(&VerifiedSurface))
}

pub(super) fn handle_verified(
    event: &Value,
    context: &HookContext,
    surface: Option<&VerifiedSurface>,
) -> Option<Value> {
    if disabled()
        || event.get("hook_event_name")?.as_str()? != "PreToolUse"
        || event.get("tool_name")?.as_str()? != "Bash"
        || !Path::new(event.get("cwd")?.as_str()?).is_absolute()
    {
        return None;
    }
    let input_value = event.get("tool_input")?;
    let input = input_value.as_object()?;
    let command = input.get("command")?.as_str()?;
    let rewritten = rewrite_literal(command, context, surface)?;
    let rewritten = super::event_key::keyed(super::event_key::CLAUDE, event, command, rewritten);
    let mut updated_input = input.clone();
    updated_input.insert("command".into(), Value::String(rewritten));
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "updatedInput": updated_input,
        }
    }))
}

pub(crate) fn configure(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
) -> Result<(), &'static str> {
    let result = installer::configure(action, scope, workspace, context);
    if result.is_ok() && matches!(action, InstallAction::Install) {
        super::install_notice::installed(super::Vendor::Claude, scope, workspace);
    }
    result
}

#[cfg(test)]
#[allow(dead_code)] // The separately compiled Claude fixture uses this checkpoint.
pub(crate) fn configure_with_checkpoint(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
    on_contention: impl FnOnce(),
    checkpoint: impl FnOnce(),
    before_replace: impl FnOnce(),
) -> Result<(), &'static str> {
    installer::configure_with_checkpoint(
        action,
        scope,
        workspace,
        context,
        on_contention,
        checkpoint,
        before_replace,
    )
}

#[cfg(test)]
mod observation_tests {
    use super::*;
    use std::{cell::Cell, io::Read, os::unix::net::UnixStream};

    #[test]
    fn rejected_peer_fails_open_without_sending_or_retrying() {
        let (mut peer, untrusted_connection) = UnixStream::pair().unwrap();
        let attempts = Cell::new(0);
        let event = json!({"session_id": "private-identity"});
        observe_at(
            &event,
            arc_ipc::audit::SessionEvent::Opened,
            Path::new("/unused"),
            Instant::now() + Duration::from_millis(250),
            |_, _| {
                attempts.set(attempts.get() + 1);
                // Model the authenticated connector rejecting this peer before
                // it exposes a session to the hook.
                drop(untrusted_connection);
                Err(arc_ipc::client::Failure::Unavailable)
            },
        );
        assert_eq!(attempts.get(), 1);
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    }
}
