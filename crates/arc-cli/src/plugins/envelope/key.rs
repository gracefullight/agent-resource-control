//! The event key of one community envelope (AT-TRF-09, ADR-014), in the
//! framing `hooks/event_key.rs` documents for the official hooks: SHA-256
//! over `hook_event::DIGEST_DOMAIN` and then, for each field of the SRS
//! tuple (adapter id, session id, tool call id, event phase), its length as
//! 8 big-endian bytes and its UTF-8 bytes. The adapter field is the
//! community id, so no community event can share a key with an official
//! vendor's. Only the same four whole literals carry a key, and only when
//! the envelope names both a session and a tool call; the raw ids never
//! leave this process.
use super::ToolExecutionEnvelope;
use crate::event_digest::sha256;
use arc_ipc::traffic::hook_event::{EventKey, DIGEST_DOMAIN};

/// Every envelope is delivered before the tool runs.
const PHASE: &str = "pre_tool_use";
/// Whole commands whose managed rewrite names its event (as the official
/// hooks' `event_key::LITERALS`).
const LITERALS: [&str; 4] = ["cargo build", "bun run build", "cargo test", "bun run test"];

fn framed(fields: [&str; 4]) -> Vec<u8> {
    let mut bytes = DIGEST_DOMAIN.to_vec();
    for field in fields {
        bytes.extend_from_slice(&(field.len() as u64).to_be_bytes());
        bytes.extend_from_slice(field.as_bytes());
    }
    bytes
}

fn key(envelope: &ToolExecutionEnvelope) -> Option<EventKey> {
    let session = envelope.session_id.as_deref().filter(|s| !s.is_empty())?;
    let fields = [
        envelope.adapter_id.as_str(),
        session,
        envelope.tool_call_id.as_str(),
        PHASE,
    ];
    let text: String = sha256(&[&framed(fields)])?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    EventKey::try_from(text).ok()
}

/// `rewritten`, the managed command for `source`, naming the envelope's
/// event; anything but a one-child rewrite of a listed literal is unchanged.
pub(super) fn keyed(envelope: &ToolExecutionEnvelope, source: &str, rewritten: String) -> String {
    if !LITERALS.contains(&source) {
        return rewritten;
    }
    let Some(key) = key(envelope) else {
        return rewritten;
    };
    match rewritten.strip_suffix(&format!(" hook-exec -- {source}")) {
        Some(arcctl) => format!(
            "{arcctl} hook-exec --arc-event {} -- {source}",
            key.as_str()
        ),
        None => rewritten,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(adapter: &str, session: Option<&str>, call: &str) -> ToolExecutionEnvelope {
        ToolExecutionEnvelope {
            adapter_id: adapter.into(),
            instance_id: "i".into(),
            session_id: session.map(str::to_owned),
            tool_call_id: call.into(),
            event_id: "e".into(),
            working_directory: Some("/w".into()),
            original_argv: None,
            original_shell_command: Some("cargo build".into()),
            execution_surface: "shell".into(),
            timestamp: "2026-11-28T00:00:00Z".into(),
        }
    }

    const TODAY: &str = "'/a' hook-exec -- cargo build";

    /// The framing is the official one, and each tuple field changes the
    /// key; the raw ids never appear in the command.
    #[test]
    fn the_key_frames_the_community_tuple_like_the_official_hooks() {
        let mut expected = b"arc.traffic.hook-event.v1\0".to_vec();
        for field in ["acme", "s", "c", "pre_tool_use"] {
            expected.extend_from_slice(&(field.len() as u64).to_be_bytes());
            expected.extend_from_slice(field.as_bytes());
        }
        assert_eq!(framed(["acme", "s", "c", PHASE]), expected);
        let base = keyed(
            &envelope("acme", Some("session-1"), "call-1"),
            "cargo build",
            TODAY.into(),
        );
        // arcctl's digest always exists, so a listed literal names its event.
        let (prefix, rest) = base
            .split_once(" hook-exec --arc-event ")
            .unwrap_or_else(|| panic!("the managed build names no event: {base}"));
        assert_eq!(prefix, "'/a'");
        assert_eq!(rest.len(), 64 + " -- cargo build".len(), "{base}");
        assert!(!base.contains("session-1") && !base.contains("call-1"));
        assert_eq!(
            keyed(
                &envelope("acme", Some("session-1"), "call-1"),
                "cargo build",
                TODAY.into()
            ),
            base,
            "a duplicate names the same event"
        );
        for other in [
            envelope("other", Some("session-1"), "call-1"),
            envelope("acme", Some("session-2"), "call-1"),
            envelope("acme", Some("session-1"), "call-2"),
        ] {
            assert_ne!(keyed(&other, "cargo build", TODAY.into()), base);
        }
    }

    #[test]
    fn no_session_another_command_or_another_rewrite_keeps_the_command() {
        assert_eq!(
            keyed(&envelope("acme", None, "c"), "cargo build", TODAY.into()),
            TODAY
        );
        assert_eq!(
            keyed(
                &envelope("acme", Some(""), "c"),
                "cargo build",
                TODAY.into()
            ),
            TODAY
        );
        let other = "'/a' hook-exec -- docker build .";
        assert_eq!(
            keyed(
                &envelope("acme", Some("s"), "c"),
                "docker build .",
                other.into()
            ),
            other
        );
        let release = "'/a' hook-exec -- cargo build --release";
        assert_eq!(
            keyed(
                &envelope("acme", Some("s"), "c"),
                "cargo build",
                release.into()
            ),
            release
        );
    }
}
