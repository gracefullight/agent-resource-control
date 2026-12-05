//! Lane A: the Cursor Guard grade's `beforeShellExecution` response
//! (ADR-006 item 2, R-001 item 2; contract decisions D1-D2).
//!
//! Cursor documents the event's input (`command`, `cwd`, `sandbox`) and its
//! output `permission` (`allow` | `deny` | `ask`) with `user_message` and
//! `agent_message`; exit 0 uses the JSON, and a nonzero exit other than 2
//! fails open (https://cursor.com/docs/hooks, retrieved 2026-11-27). The
//! event has no command rewrite, so the Guard either allows the command
//! unchanged or denies it and names its managed form.
//!
//! D2: a governed local class (BUILD, TEST, LINT, TYPECHECK, DEV_SERVER,
//! WATCH) is denied only when the daemon is reachable and negotiates, the
//! Cursor switch is ON, the Governor is not paused and the daemon resolves
//! Cursor to a mode other than Observe ([`daemon`]). Every other case is
//! the documented `allow`: an already-managed `arcctl exec` or `hook-exec`
//! command, UNKNOWN/OBSERVE and remote commands, a command whose exact argv
//! cannot be named, ARC's disable variables and every daemon failure. A
//! Cursor switch that is OFF never reaches here: the shared vendor gate
//! exits with Cursor's documented fail-open status first.
//!
//! The response is written here, not through the shared rewrite encoder,
//! because a permission response has no `updated_input`.
use super::super::HookContext;
use arc_ipc::{Classification, JobClass};
use serde_json::{json, Value};
use std::{
    ffi::{CString, OsStr},
    io::Write,
    os::unix::ffi::OsStrExt,
    path::Path,
};

#[path = "guard_daemon.rs"]
mod daemon;

/// The agent message's text just before the managed command, which ends it.
pub(crate) const REDIRECT: &str = "Run exactly this command instead, unchanged: ";

/// The Guard's decision for one `beforeShellExecution` event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    Allow,
    /// Deny, naming the managed command the agent should run instead.
    Deny {
        class: &'static str,
        managed: String,
    },
}

impl Decision {
    pub(crate) fn response(&self, original: &str) -> Value {
        match self {
            Self::Allow => json!({ "permission": "allow" }),
            Self::Deny { class, managed } => json!({
                "permission": "deny",
                "user_message": format!("ARC Guard: this {class} command runs under the local ARC scheduler instead: {managed}"),
                "agent_message": format!("ARC Guard denied `{original}` because a local {class} command must run under ARC's scheduler. {REDIRECT}{managed}"),
            }),
        }
    }
}

/// Answer the event on stdout and end the hook process: exit 0 with the
/// JSON, or Cursor's documented fail-open status 1 if it cannot be written.
pub(crate) fn respond(event: &Value, context: &HookContext) -> ! {
    let original = event.get("command").and_then(Value::as_str).unwrap_or("");
    let response = decide(event, context).response(original);
    let mut output = std::io::stdout().lock();
    let written = serde_json::to_vec(&response)
        .ok()
        .is_some_and(|bytes| output.write_all(&bytes).is_ok() && output.write_all(b"\n").is_ok())
        && output.flush().is_ok();
    std::process::exit(if written { 0 } else { 1 })
}

/// D2 over one event. Local, cheap checks run first; the daemon is asked
/// only about a command the Guard would otherwise deny.
pub(crate) fn decide(event: &Value, context: &HookContext) -> Decision {
    let Some(command) = event.get("command").and_then(Value::as_str) else {
        return Decision::Allow;
    };
    if disabled() || managed(command, context) {
        return Decision::Allow;
    }
    let Some(argv) = literal_argv(command) else {
        return Decision::Allow;
    };
    let Some(executable) = quoted_executable(context) else {
        return Decision::Allow;
    };
    let Some(class) = daemon::governed_class(command) else {
        return Decision::Allow;
    };
    Decision::Deny {
        class,
        managed: managed_command(&executable, &argv),
    }
}

/// ARC's own disable variables and the remote surfaces the rewrite skips.
fn disabled() -> bool {
    let is = |name: &str, value: &str| std::env::var_os(name).as_deref() == Some(OsStr::new(value));
    is("ARC_HOOKS_DISABLED", "1")
        || is("ARC_HOOKS_CURSOR_DISABLED", "1")
        || is("CURSOR_CODE_REMOTE", "true")
        || std::env::var_os("SSH_CONNECTION").is_some()
}

/// The governed local class of a daemon classification; `None` for
/// UNKNOWN, OBSERVE, remote and mixed records.
pub(crate) fn governed_local(result: &Classification) -> Option<&'static str> {
    if !result.locality.is_local_compute() || !result.is_consistent() {
        return None;
    }
    Some(match result.classification {
        JobClass::Build => "BUILD",
        JobClass::Test => "TEST",
        JobClass::Lint => "LINT",
        JobClass::Typecheck => "TYPECHECK",
        JobClass::DevServer => "DEV_SERVER",
        JobClass::Watch => "WATCH",
        _ => return None,
    })
}

/// A word the shell passes through unchanged and unexpanded.
fn plain(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-./:=@%+,".contains(&b))
}

/// The exact argv of a simple command made only of plain words, with no
/// leading assignment; `None` when the managed form cannot be named
/// exactly (quoting, expansion, operators, redirection or compounds).
pub(crate) fn literal_argv(command: &str) -> Option<Vec<&str>> {
    let words: Vec<&str> = command.split_ascii_whitespace().collect();
    let program = words.first()?;
    (words.iter().all(|word| plain(word)) && !program.contains('=')).then_some(words)
}

/// `'<absolute arcctl>' exec -- <argv>`; argv words are plain, so the
/// shell reads each exactly as written.
pub(crate) fn managed_command(quoted_executable: &str, argv: &[&str]) -> String {
    format!("{quoted_executable} exec -- {}", argv.join(" "))
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// The hook's own absolute, executable `arcctl`, quoted as the rewrite
/// quotes it.
fn quoted_executable(context: &HookContext) -> Option<String> {
    let path = context.executable.as_deref()?;
    let text = path.to_str()?;
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: the NUL-terminated path lives through the call.
    let executable = path.is_absolute()
        && path.is_file()
        && unsafe { libc::access(c_path.as_ptr(), libc::X_OK) } == 0;
    executable.then(|| quote(text))
}

/// The first shell word, unquoted when it is one single-quoted word.
fn first_word(command: &str) -> Option<(String, &str)> {
    let command = command.trim_start();
    if let Some(rest) = command.strip_prefix('\'') {
        // A run of '...' segments joined by \' escapes, as `quote` writes.
        let mut word = String::new();
        let mut rest = rest;
        loop {
            let end = rest.find('\'')?;
            word.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix("\\''") {
                Some(more) => {
                    word.push('\'');
                    rest = more;
                }
                None => return Some((word, rest)),
            }
        }
    }
    let end = command
        .find(|c: char| c.is_ascii_whitespace())
        .unwrap_or(command.len());
    Some((command[..end].to_owned(), &command[end..]))
}

/// An already-managed command: `arcctl exec` or `arcctl hook-exec` (this
/// hook's own executable, or any `arcctl` by name), or any form the
/// preToolUse rewrite produces (`<quoted arcctl> hook-exec -- ...`).
pub(crate) fn managed(command: &str, context: &HookContext) -> bool {
    if let Some(quoted) = quoted_executable(context) {
        if command.contains(&format!("{quoted} hook-exec ")) {
            return true;
        }
    }
    let Some((program, rest)) = first_word(command) else {
        return false;
    };
    let ours = context
        .executable
        .as_deref()
        .is_some_and(|own| Path::new(&program) == own);
    let named = Path::new(&program).file_name() == Some(OsStr::new("arcctl"));
    let subcommand = rest.split_ascii_whitespace().next();
    (ours || named) && matches!(subcommand, Some("exec" | "hook-exec"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn context(path: &str) -> HookContext {
        HookContext {
            executable: Some(PathBuf::from(path)),
        }
    }

    #[test]
    fn governed_local_classes_are_named_and_others_are_not() {
        let record = |class: &str, locality: &str, reason: &str, uncertainty: &str| {
            serde_json::from_value::<Classification>(json!({"classification": class,
                "locality": locality, "reason": reason, "uncertainty": uncertainty}))
            .unwrap()
        };
        let build = record("BUILD", "HOST_LOCAL", "CARGO_BUILD", "NONE");
        assert_eq!(governed_local(&build), Some("BUILD"));
        let test = record("TEST", "HOST_LOCAL", "CARGO_TEST", "NONE");
        assert_eq!(governed_local(&test), Some("TEST"));
        let remote = record("REMOTE_CI", "REMOTE", "GH_WORKFLOW_RUN", "NONE");
        let unknown = record("UNKNOWN", "UNKNOWN", "UNRESOLVED_COMMAND", "OBSERVE");
        for other in [remote, unknown] {
            assert_eq!(governed_local(&other), None, "{other:?}");
        }
    }

    #[test]
    fn literal_argv_names_only_plain_simple_commands() {
        assert_eq!(
            literal_argv("cargo  build --release"),
            Some(vec!["cargo", "build", "--release"])
        );
        for compound in [
            "cargo build && cargo test",
            "cargo build | cat",
            "RUST_LOG=1 cargo test",
            "cargo test '$x'",
            "cargo build > out",
            "cargo build $FLAGS",
            "",
        ] {
            assert_eq!(literal_argv(compound), None, "{compound}");
        }
    }

    #[test]
    fn managed_forms_are_recognised_by_name_and_by_the_rewrite_route() {
        let own = context("/opt/it's/arcctl");
        let quoted = quote("/opt/it's/arcctl");
        assert!(managed(&format!("{quoted} exec -- cargo build"), &own));
        assert!(managed("arcctl exec -- cargo build", &own));
        assert!(managed(
            "/usr/local/bin/arcctl hook-exec -- cargo build",
            &own
        ));
        assert!(!managed("arcctl status", &own));
        assert!(!managed("cargo build", &own));
        assert!(!managed("'unterminated exec", &own));
        let exe = HookContext {
            executable: std::env::current_exe().ok(),
        };
        let quoted = quoted_executable(&exe).unwrap();
        assert!(managed(
            &format!("case x in *) {quoted} hook-exec -- gh workflow run build.yml ;; esac"),
            &exe
        ));
    }

    #[test]
    fn deny_names_the_exact_managed_command_and_allow_has_no_message() {
        let deny = Decision::Deny {
            class: "BUILD",
            managed: managed_command("'/a b/arcctl'", &["cargo", "build"]),
        };
        let response = deny.response("cargo build");
        assert_eq!(response["permission"], "deny");
        let message = response["agent_message"].as_str().unwrap();
        assert!(
            message.ends_with("'/a b/arcctl' exec -- cargo build"),
            "{message}"
        );
        assert_eq!(
            Decision::Allow.response("x"),
            json!({"permission": "allow"})
        );
    }
}
