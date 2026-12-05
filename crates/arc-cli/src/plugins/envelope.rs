//! Lane B (VND-017): `arcctl plugins envelope --adapter <community-id>`, the
//! vendor-less SDK entry point (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`). It reads one
//! `arc_ipc::plugins::sdk::ToolExecutionEnvelope` as JSON on stdin and
//! writes one `AdapterPreExecutionResult` as JSON on stdout, then exits 0.
//!
//! The answer is the official adapters' Rewrite grade, in vendor-neutral
//! form: a recognised build or test command becomes `replace` with the same
//! managed `arcctl hook-exec` command an official hook writes
//! (`hooks::rewrite_literal`), keyed by the envelope's (adapter id, session
//! id, tool call id) like `hooks/event_key.rs`, so a duplicate delivery
//! joins one job. The managed command carries no `--arc-vendor`: community
//! jobs are stored with `vendor`, `vendor_codex` and `vendor_ext` NULL and
//! are never attributed to an official vendor, and the adapter id never
//! reaches the daemon (clap refuses any official id or alias first).
//!
//! Everything else is `allow`, which the host runs unchanged: another
//! command, an invalid or oversized envelope, an envelope naming another
//! adapter, a relative or missing working directory, an SSH session, the
//! global `ARC_HOOKS_DISABLED=1` and the community switch
//! `ARC_COMMUNITY_ADAPTERS_DISABLED=1` (`sdk::COMMUNITY_SWITCH_ENV`). No
//! official vendor's switch applies. With the daemon down the managed
//! command still runs once through hook-exec's own fail-open path.
#[path = "envelope/key.rs"]
mod key;

use crate::hooks::{rewrite_literal, HookContext, VerifiedSurface};
use arc_ipc::plugins::sdk::{self, AdapterPreExecutionResult, ToolExecutionEnvelope};
use std::{
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

pub(super) fn run(adapter: &str) -> ExitCode {
    let context = HookContext {
        executable: std::env::current_exe().ok(),
    };
    let mut bytes = Vec::new();
    let limit = sdk::MAX_ENVELOPE_BYTES as u64 + 1;
    let read = io::stdin().lock().take(limit).read_to_end(&mut bytes);
    let answer = match read {
        Ok(_) => respond(adapter, &bytes, &context, &flag),
        Err(_) => AdapterPreExecutionResult::Allow,
    };
    let mut text = serde_json::to_vec(&answer).expect("a result always encodes");
    text.push(b'\n');
    let mut stdout = io::stdout().lock();
    if stdout
        .write_all(&text)
        .and_then(|()| stdout.flush())
        .is_err()
    {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// A switch is on when set to `1`; an SSH session is on when present.
fn flag(name: &str) -> bool {
    let value = std::env::var_os(name);
    match name {
        SSH => value.is_some(),
        _ => value.as_deref() == Some("1".as_ref()),
    }
}

/// The SSH session marker; ARC never manages a remote shell's tool calls.
const SSH: &str = "SSH_CONNECTION";

/// The answer to the envelope `bytes` from `adapter`; `env` reads a switch
/// or the SSH marker. An official id is never answered, even when clap's
/// check is bypassed.
fn respond(
    adapter: &str,
    bytes: &[u8],
    context: &HookContext,
    env: &dyn Fn(&str) -> bool,
) -> AdapterPreExecutionResult {
    let off = env("ARC_HOOKS_DISABLED") || env(sdk::COMMUNITY_SWITCH_ENV) || env(SSH);
    if off || bytes.len() > sdk::MAX_ENVELOPE_BYTES {
        return AdapterPreExecutionResult::Allow;
    }
    answer(adapter, decoded(bytes), context)
}

/// The answer to a decoded `envelope` from `adapter`. This guard refuses an
/// official id by itself, independent of the decoder's own refusal.
fn answer(
    adapter: &str,
    envelope: Option<ToolExecutionEnvelope>,
    context: &HookContext,
) -> AdapterPreExecutionResult {
    if !sdk::is_community_adapter_id(adapter) {
        return AdapterPreExecutionResult::Allow;
    }
    envelope
        .filter(|envelope| envelope.adapter_id == adapter)
        .and_then(|envelope| managed(&envelope, context))
        .map_or(AdapterPreExecutionResult::Allow, |replacement| {
            AdapterPreExecutionResult::Replace {
                replacement,
                passthrough_fields: serde_json::Map::new(),
            }
        })
}

fn decoded(bytes: &[u8]) -> Option<ToolExecutionEnvelope> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    sdk::decode_envelope(&value).ok()
}

/// The managed command for a recognised command, keyed by the event.
fn managed(envelope: &ToolExecutionEnvelope, context: &HookContext) -> Option<String> {
    let cwd = envelope.working_directory.as_deref()?;
    if !Path::new(cwd).is_absolute() {
        return None;
    }
    let command = envelope.shell_command()?;
    let rewritten = rewrite_literal(&command, context, Some(&VerifiedSurface))?;
    Some(key::keyed(envelope, &command, rewritten))
}

#[cfg(test)]
#[path = "envelope/tests.rs"]
mod tests;
