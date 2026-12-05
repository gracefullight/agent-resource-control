//! The install notice facts of Claude Code, Codex and Cursor, moved
//! verbatim from `install_notice` so its renderer has no vendor table.
use super::{
    super::{claude, codex, cursor, install_notice},
    NoticeFacts, NoticeRequest,
};
use install_notice::{recorded_id, resolved, sibling};

pub(super) fn claude(request: &NoticeRequest<'_>) -> Result<NoticeFacts, &'static str> {
    let path = resolved(claude::installer::settings_path(
        request.scope,
        request.workspace,
    )?);
    let identity = claude::installer::identity::identity_path(&path);
    let id = recorded_id(&identity, |bytes| {
        claude::installer::identity::read_identity(Some(bytes))
            .ok()
            .flatten()
            .map(|identity| identity.id)
    });
    let command = claude::installer::hook_command(request.executable, &id);
    Ok(NoticeFacts {
        files: vec![
            (path.clone(), "Claude Code settings"),
            (identity, "ARC identity sidecar"),
            (sibling(&path, ".arc-claude-lock"), "ARC lock sidecar, kept"),
            (
                path.with_file_name(".arc-claude-<random>.tmp"),
                "temporary, removed before exit",
            ),
        ],
        also: Some(format!(
            "{command} event=SessionStart, {command} event=SessionEnd"
        )),
        command,
        see: "the JSON event Claude Code sends for each Bash tool call (session id, working directory, command and tool input) and for session start and end.",
        change: "the command of a recognised build or test Bash call, rewritten to run through arcctl hook-exec under the local ARC daemon; every other tool call passes unchanged. Session start and end are reported to the local daemon.",
        block: None,
    })
}

pub(super) fn codex(request: &NoticeRequest<'_>) -> Result<NoticeFacts, &'static str> {
    let path = resolved(codex::installer::settings_path(
        request.scope,
        request.workspace,
    )?);
    let identity = codex::installer::identity_path(&path);
    let id = recorded_id(&identity, |bytes| {
        codex::installer::read_identity(Some(bytes))
            .ok()
            .flatten()
            .map(|identity| identity.id)
    });
    Ok(NoticeFacts {
        files: vec![
            (path.clone(), "Codex hooks"),
            (identity, "ARC identity sidecar"),
            (sibling(&path, ".arc-codex-lock"), "ARC lock sidecar, kept"),
            (
                path.with_file_name(".arc-codex-<random>.tmp"),
                "temporary, removed before exit",
            ),
        ],
        command: codex::installer::hook_command(request.executable, &id),
        also: None,
        see: "the JSON event Codex sends for each PreToolUse Bash call (session id, working directory, command and tool input).",
        change: "the command of a recognised build or test Bash call, rewritten to run through arcctl hook-exec under the local ARC daemon and allowed; every other tool call passes unchanged.",
        block: None,
    })
}

pub(super) fn cursor(request: &NoticeRequest<'_>) -> Result<NoticeFacts, &'static str> {
    let path = cursor::installer::settings_path(request.scope, request.workspace)?;
    let guard = request
        .guard
        .then(|| install_notice::cursor_guard::facts(request.executable))
        .flatten();
    let mut facts = NoticeFacts {
        files: vec![
            (path.clone(), "Cursor hooks"),
            (
                path.with_file_name(".hooks.json.arc.lock"),
                "ARC lock sidecar and owner record, kept",
            ),
            (
                path.with_file_name(".hooks.json.arc-<random>.tmp"),
                "temporary, removed before exit",
            ),
        ],
        command: cursor::installer::hook_command(request.executable),
        also: None,
        see: "the JSON event Cursor sends for each preToolUse Shell call (conversation id, working directory, command and tool input).",
        change: "the command of a recognised build or test Shell call, rewritten to run through arcctl hook-exec under the local ARC daemon; every other tool call passes unchanged.",
        block: None,
    };
    if let Some(guard) = guard {
        facts.command = guard.command;
        facts.see = guard.see;
        facts.change = guard.change;
        facts.block = Some(guard.block);
    }
    Ok(facts)
}
