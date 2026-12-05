//! The community adapter SDK contract (VND-017; SRS §5.4). Rust is the
//! source of truth: `packages/plugin-sdk/src/adapter-contract.ts` is
//! generated from these declarations and the reused [`AdapterDescriptor`]
//! by [`super::sdk_typescript`], and a test fails on any structural drift.
//! Where this structure differs from the SRS §5.4 sketch (snake_case wire
//! names, `adapter_id` instead of `vendorId`), the Rust structure wins, as
//! §5.4 itself states (contract `.arc-verify/phase-2-packages-sdk`).
//!
//! The envelope is the vendor-neutral form of the hook request an official
//! adapter decodes, and the result the vendor-neutral form of its answer.
//! For the Claude Code PreToolUse wire (`agent_hooks/claude.rs`):
//! `session_id` → [`ToolExecutionEnvelope::session_id`], `tool_use_id` →
//! `tool_call_id`, `cwd` → `working_directory` and `tool_input.command` →
//! `original_shell_command`; [`AdapterPreExecutionResult::Replace`] is the
//! `updatedInput` rewrite to `arcctl hook-exec`, `Block` the documented
//! `deny` (Guard), and `Allow` and `Observe` the no-output pass-through.
//!
//! A community adapter reaches the daemon only through the vendor-less
//! entry point `arcctl plugins envelope --adapter <id>`. Its id is never an
//! official [`VendorId`] spelling, so its jobs are never attributed to an
//! official vendor (the vendor columns stay NULL; no migration).
//!
//! [`AdapterDescriptor`]: super::AdapterDescriptor
use super::VendorId;
use serde::{Deserialize, Serialize};

/// Largest accepted envelope, in bytes (the hook event bound).
pub const MAX_ENVELOPE_BYTES: usize = 1024 * 1024;
/// Largest accepted result, in bytes.
pub const MAX_RESULT_BYTES: usize = 256 * 1024;
/// Longest community adapter id, in bytes.
pub const MAX_ADAPTER_ID_BYTES: usize = 64;
/// Longest working directory, in bytes.
pub const MAX_PATH_BYTES: usize = 4096;
/// Most argv entries an envelope may carry.
pub const MAX_ARGV: usize = 4096;
/// The community switch: with this variable set to `1` in the environment
/// of `arcctl plugins envelope`, every envelope is answered `allow` (the
/// host runs its call unchanged) and nothing reaches the daemon. The global
/// `ARC_HOOKS_DISABLED=1` does the same. No official vendor's switch
/// applies to a community adapter.
pub const COMMUNITY_SWITCH_ENV: &str = "ARC_COMMUNITY_ADAPTERS_DISABLED";
/// The official-vendor alias a community id must not reuse either.
const RESERVED_ALIASES: [&str; 1] = ["claude"];

/// One pre-execution tool call, as the adapter observed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ToolExecutionEnvelope {
    /// The community adapter id ([`is_community_adapter_id`]).
    pub adapter_id: String,
    /// The adapter's host instance, as the adapter names it.
    pub instance_id: String,
    #[serde(default)]
    pub session_id: Option<String>,
    pub tool_call_id: String,
    pub event_id: String,
    /// Absolute working directory of the call.
    #[serde(default)]
    pub working_directory: Option<String>,
    #[serde(default)]
    pub original_argv: Option<Vec<String>>,
    #[serde(default)]
    pub original_shell_command: Option<String>,
    /// The host's execution surface, e.g. `shell`.
    pub execution_surface: String,
    /// RFC 3339 time the adapter observed the call.
    pub timestamp: String,
}

/// The answer to one envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AdapterPreExecutionResult {
    /// Run `replacement` instead; `passthrough_fields` are the host's other
    /// tool-input fields, returned unchanged.
    Replace {
        replacement: String,
        #[cfg_attr(test, ts(type = "Record<string, unknown>"))]
        passthrough_fields: serde_json::Map<String, serde_json::Value>,
    },
    /// Run the original call unchanged.
    Allow,
    /// Refuse the call (Guard).
    Block { reason: String },
    /// Run the original call unchanged; ARC only observes.
    Observe { reason: String },
}

/// A community adapter id: 1-64 bytes of `a-z`, `0-9` and single inner
/// hyphens, starting with a letter, and never an official vendor's wire id
/// or alias.
pub fn is_community_adapter_id(id: &str) -> bool {
    let shape = !id.is_empty()
        && id.len() <= MAX_ADAPTER_ID_BYTES
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && !id.ends_with('-')
        && !id.contains("--")
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    shape
        && !VendorId::ALL.iter().any(|vendor| vendor.as_str() == id)
        && !RESERVED_ALIASES.contains(&id)
}

fn path(value: &str) -> bool {
    value.starts_with('/') && value.len() <= MAX_PATH_BYTES && !value.contains('\0')
}

impl ToolExecutionEnvelope {
    /// Bounded identifiers, an absolute working directory when present, and
    /// at least one form of the original command.
    pub fn is_valid(&self) -> bool {
        let text = super::descriptor::text;
        let command = match (&self.original_argv, &self.original_shell_command) {
            (None, None) => false,
            (argv, shell) => {
                argv.as_ref().is_none_or(|argv| {
                    !argv.is_empty()
                        && argv.len() <= MAX_ARGV
                        && argv.iter().all(|arg| !arg.contains('\0'))
                }) && shell
                    .as_deref()
                    .is_none_or(|shell| !shell.is_empty() && !shell.contains('\0'))
            }
        };
        is_community_adapter_id(&self.adapter_id)
            && text(&self.instance_id)
            && self.session_id.as_deref().is_none_or(text)
            && text(&self.tool_call_id)
            && text(&self.event_id)
            && self.working_directory.as_deref().is_none_or(path)
            && command
            && text(&self.execution_surface)
            && text(&self.timestamp)
    }
}

impl ToolExecutionEnvelope {
    /// The original command as one shell string: the shell form when the
    /// adapter sent one, else the argv joined by spaces when every argument
    /// is a plain word that needs no shell quoting; `None` otherwise.
    pub fn shell_command(&self) -> Option<String> {
        if let Some(shell) = &self.original_shell_command {
            return Some(shell.clone());
        }
        let argv = self.original_argv.as_ref()?;
        let plain = |arg: &String| {
            !arg.is_empty()
                && arg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_./=:@+,".contains(&b))
        };
        argv.iter().all(plain).then(|| argv.join(" "))
    }
}

impl AdapterPreExecutionResult {
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Replace { replacement, .. } => {
                !replacement.is_empty() && !replacement.contains('\0')
            }
            Self::Allow => true,
            Self::Block { reason } | Self::Observe { reason } => super::descriptor::text(reason),
        }
    }
}

fn decode<T: serde::de::DeserializeOwned>(
    value: &serde_json::Value,
    limit: usize,
    valid: impl FnOnce(&T) -> bool,
) -> Result<T, &'static str> {
    let decoded: T = super::decode(value, limit)?;
    valid(&decoded)
        .then_some(decoded)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

/// Decode an untrusted envelope.
pub fn decode_envelope(value: &serde_json::Value) -> Result<ToolExecutionEnvelope, &'static str> {
    decode(value, MAX_ENVELOPE_BYTES, ToolExecutionEnvelope::is_valid)
}

/// Decode an untrusted result.
pub fn decode_result(value: &serde_json::Value) -> Result<AdapterPreExecutionResult, &'static str> {
    decode(value, MAX_RESULT_BYTES, AdapterPreExecutionResult::is_valid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn envelope() -> serde_json::Value {
        json!({
            "adapter_id": "acme-agent",
            "instance_id": "i-1",
            "tool_call_id": "call-1",
            "event_id": "event-1",
            "working_directory": "/fixture/project",
            "original_shell_command": "cargo build",
            "execution_surface": "shell",
            "timestamp": "2026-11-27T00:00:00Z",
        })
    }

    /// Official ids and the `claude` alias are never community ids, and the
    /// id grammar is enforced.
    #[test]
    fn community_ids_exclude_every_official_spelling() {
        for vendor in VendorId::ALL {
            assert!(!is_community_adapter_id(vendor.as_str()), "{vendor:?}");
        }
        assert!(!is_community_adapter_id("claude"));
        for valid in ["acme", "acme-agent", "a1", "x"] {
            assert!(is_community_adapter_id(valid), "{valid}");
        }
        let long = "a".repeat(MAX_ADAPTER_ID_BYTES + 1);
        for invalid in [
            "", "1acme", "-acme", "acme-", "ac--me", "Acme", "ac_me", &long,
        ] {
            assert!(!is_community_adapter_id(invalid), "{invalid}");
        }
    }

    /// An envelope decodes with absent optional fields; unknown fields, an
    /// official vendor id, a relative cwd or no command are refused.
    #[test]
    fn envelopes_decode_strictly() {
        let decoded = decode_envelope(&envelope()).unwrap();
        assert_eq!(decoded.session_id, None);
        assert_eq!(
            decoded.original_shell_command.as_deref(),
            Some("cargo build")
        );
        let mut invalid = Vec::new();
        for (key, value) in [
            ("adapter_id", json!("codex")),
            ("working_directory", json!("relative")),
            ("original_shell_command", json!(null)),
            ("original_argv", json!([])),
            ("extra", json!(1)),
            ("tool_call_id", json!("")),
        ] {
            let mut value_json = envelope();
            value_json[key] = value;
            invalid.push(value_json);
        }
        for value in invalid {
            assert!(decode_envelope(&value).is_err(), "{value}");
        }
    }

    /// The shell form wins; an argv is joined only when no word needs
    /// quoting.
    #[test]
    fn the_shell_command_comes_from_the_shell_form_or_a_plain_argv() {
        let mut decoded = decode_envelope(&envelope()).unwrap();
        assert_eq!(decoded.shell_command().as_deref(), Some("cargo build"));
        decoded.original_shell_command = None;
        decoded.original_argv = Some(vec!["cargo".into(), "build".into()]);
        assert_eq!(decoded.shell_command().as_deref(), Some("cargo build"));
        decoded.original_argv = Some(vec!["echo".into(), "a b".into()]);
        assert_eq!(decoded.shell_command(), None);
        decoded.original_argv = Some(vec!["rm".into(), "$HOME".into()]);
        assert_eq!(decoded.shell_command(), None);
        decoded.original_argv = None;
        assert_eq!(decoded.shell_command(), None);
    }

    /// Each result kind round-trips with its `kind` tag.
    #[test]
    fn results_are_tagged_by_kind() {
        for (value, kind) in [
            (
                json!({"kind": "replace", "replacement": "arcctl exec -- cargo build",
                    "passthrough_fields": {"timeout": 5}}),
                "replace",
            ),
            (json!({"kind": "allow"}), "allow"),
            (
                json!({"kind": "block", "reason": "Run it through ARC."}),
                "block",
            ),
            (
                json!({"kind": "observe", "reason": "Read-only."}),
                "observe",
            ),
        ] {
            let decoded = decode_result(&value).unwrap();
            assert_eq!(json!(decoded)["kind"], kind);
            assert_eq!(json!(decoded), value);
        }
        for invalid in [
            json!({"kind": "replace", "replacement": "", "passthrough_fields": {}}),
            json!({"kind": "block", "reason": ""}),
            json!({"kind": "rewrite"}),
        ] {
            assert!(decode_result(&invalid).is_err(), "{invalid}");
        }
    }
}
