//! `diagnostics.local` (SRS 15.5 L2155; Phase 4 closeout Lane C): the
//! bounded, rotated, redacted local diagnostics log in the ARC data
//! directory.
//!
//! [`install`] (mounted as `crate::entry::diagnostics_log`) is called once by
//! `entry::run` after the database is opened and registers [`record`] as the
//! process's `arc_storage::audit` observer, so every row inserted through
//! `arc_storage::audit::{append, append_once}` reaches [`record`] with the
//! writer's connection inside the caller's transaction.
//!
//! [`record`] keeps only daemon errors (severity ERROR) and refused or failed
//! operations (`security.denied`, `job.failed`, `gc.delete.failed`,
//! `adapter.unhealthy`, `ipc.connection.closed`). It reads the
//! `diagnostics.local` switch on that same connection: while OFF nothing is
//! written. While ON one JSON line is appended to
//! `<data dir>/diagnostics/local.jsonl` (the data directory is the parent of
//! the database file), after [`redact`] masks every free-text field, and
//! [`rotate`] keeps the log bounded. The entry is written when the row is
//! inserted, so an operation whose transaction later rolls back can still
//! leave its diagnostics line. Nothing is sent anywhere and no crash
//! reporter exists; a failed write never affects the audited operation.
//!
//! The per-file bound is an internal default; a test may lower it through
//! the explicit daemon configuration `ARC_DIAGNOSTICS_LOG_MAX_BYTES`
//! (decimal, [`rotate::MIN_FILE_BYTES`]..=[`rotate::DEFAULT_FILE_BYTES`]).
use arc_ipc::governor::GovernorSwitchKey;
use arc_storage::audit::{Class, Event, Severity};
use rusqlite::Connection;
use std::{path::Path, sync::OnceLock};

#[path = "diagnostics_log/redact.rs"]
pub(crate) mod redact;
#[path = "diagnostics_log/rotate.rs"]
pub(crate) mod rotate;

/// The explicit daemon configuration of the per-file bound.
pub(crate) const MAX_BYTES_ENV: &str = "ARC_DIAGNOSTICS_LOG_MAX_BYTES";
/// The log directory below the ARC data directory.
pub(crate) const DIRECTORY: &str = "diagnostics";
/// The entry schema written on every line.
pub(crate) const SCHEMA_VERSION: u32 = 1;

struct Config {
    redactor: redact::Redactor,
    max_file_bytes: u64,
}

static CONFIG: OnceLock<Config> = OnceLock::new();

/// Read the configuration once and register [`record`] as the audit
/// observer (the first installation wins). An invalid explicit bound is an
/// actionable startup error.
pub(crate) fn install() -> Result<(), String> {
    let max_file_bytes = match std::env::var(MAX_BYTES_ENV) {
        Err(std::env::VarError::NotPresent) => rotate::DEFAULT_FILE_BYTES,
        Err(std::env::VarError::NotUnicode(_)) => return Err(invalid_bound()),
        Ok(text) => match text.parse::<u64>() {
            Ok(value) if (rotate::MIN_FILE_BYTES..=rotate::DEFAULT_FILE_BYTES).contains(&value) => {
                value
            }
            _ => return Err(invalid_bound()),
        },
    };
    let redactor = redact::Redactor::from_home(std::env::var_os("HOME").as_deref());
    let _ = CONFIG.set(Config {
        redactor,
        max_file_bytes,
    });
    arc_storage::audit::observe(record);
    Ok(())
}

fn invalid_bound() -> String {
    format!(
        "{MAX_BYTES_ENV} must be a whole number of bytes from {} to {}; unset it to use the default",
        rotate::MIN_FILE_BYTES,
        rotate::DEFAULT_FILE_BYTES
    )
}

/// Whether `event` is a daemon error or a refused or failed operation.
pub(crate) fn kept(event: &Event) -> bool {
    event.severity == Severity::Error
        || matches!(
            event.class,
            Class::SecurityDenied
                | Class::JobFailed
                | Class::GcDeleteFailed
                | Class::AdapterUnhealthy
                | Class::ConnectionClosed
        )
}

/// Observe one inserted audit row: append its redacted entry while
/// `diagnostics.local` is ON. A switch read failure writes nothing.
pub(crate) fn record(connection: &Connection, event: &Event) {
    let Some(config) = CONFIG.get() else { return };
    if !kept(event) {
        return;
    }
    let enabled = arc_storage::learning::state(connection, GovernorSwitchKey::LocalDiagnostics)
        .map(|state| state.enabled)
        .unwrap_or(false);
    if !enabled {
        return;
    }
    let Some(data) = connection
        .path()
        .filter(|path| !path.is_empty())
        .and_then(|path| Path::new(path).parent())
    else {
        return;
    };
    let line = entry(&config.redactor, event);
    let _ = rotate::append(
        &data.join(DIRECTORY),
        line.as_bytes(),
        config.max_file_bytes,
    );
}

/// Characters of an entity kept when an entry would otherwise exceed the cap.
const MAX_ENTITY_CHARS: usize = 128;

/// The redacted JSON line of `event`, at most [`rotate::MAX_ENTRY_BYTES`].
pub(crate) fn entry(redactor: &redact::Redactor, event: &Event) -> String {
    let severity = match event.severity {
        Severity::Debug => "DEBUG",
        Severity::Info => "INFO",
        Severity::Warn => "WARN",
        Severity::Error => "ERROR",
    };
    let mut value = serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "at_ms": event.created_at_ms,
        "event": event.class.as_str(),
        "severity": severity,
        "entity": event.entity_id.as_deref().map(|id| redactor.text(id)),
        "detail": event.payload_redacted.as_ref().map(|payload| redactor.value(payload)),
    });
    let mut line = value.to_string();
    if line.len() + 1 > rotate::MAX_ENTRY_BYTES {
        value["detail"] = serde_json::json!({"truncated": true});
        line = value.to_string();
    }
    // A long multibyte entity can still exceed the cap; keep a bounded
    // prefix so the entry is written rather than refused by `rotate::append`.
    if line.len() + 1 > rotate::MAX_ENTRY_BYTES {
        if let Some(entity) = value["entity"].as_str() {
            let prefix: String = entity.chars().take(MAX_ENTITY_CHARS).collect();
            value["entity"] = serde_json::Value::String(format!("{prefix}[truncated]"));
            line = value.to_string();
        }
    }
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(class: Class, severity: Severity, payload: serde_json::Value) -> Event {
        Event {
            class,
            severity,
            entity_id: Some("codex".into()),
            payload_redacted: Some(payload),
            created_at_ms: 7,
        }
    }

    #[test]
    fn only_errors_and_refused_or_failed_operations_are_kept() {
        let json = serde_json::json!({});
        for class in [
            Class::SecurityDenied,
            Class::JobFailed,
            Class::GcDeleteFailed,
            Class::AdapterUnhealthy,
            Class::ConnectionClosed,
        ] {
            assert!(
                kept(&event(class, Severity::Warn, json.clone())),
                "{class:?}"
            );
        }
        for class in [
            Class::PolicyChanged,
            Class::JobCompleted,
            Class::PressureAlert,
        ] {
            assert!(
                !kept(&event(class, Severity::Info, json.clone())),
                "{class:?}"
            );
            assert!(
                kept(&event(class, Severity::Error, json.clone())),
                "{class:?}"
            );
        }
    }

    #[test]
    fn an_entry_is_one_redacted_json_line() {
        let redactor = redact::Redactor::from_home(Some("/Users/fixture-user".as_ref()));
        let line = entry(
            &redactor,
            &event(
                Class::SecurityDenied,
                Severity::Warn,
                serde_json::json!({
                    "subject": "/Users/fixture-user/pkg/TOKEN=planted-value/x.sig",
                    "url": "https://alice:planted-pw@example.invalid/repo",
                }),
            ),
        );
        assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["event"], "security.denied");
        assert_eq!(value["severity"], "WARN");
        assert_eq!(value["entity"], "codex");
        assert_eq!(value["detail"]["subject"], "~/pkg/TOKEN=[redacted]");
        assert_eq!(
            value["detail"]["url"],
            "https://[redacted]@example.invalid/repo"
        );
        for planted in ["fixture-user", "planted-value", "planted-pw"] {
            assert!(!line.contains(planted), "{planted}: {line}");
        }
    }

    #[test]
    fn an_oversized_detail_is_replaced_by_a_truncation_marker() {
        let redactor = redact::Redactor::from_home(None);
        let parts: Vec<String> = (0..64)
            .map(|i| format!("part-{i}-{}", "x".repeat(200)))
            .collect();
        let line = entry(
            &redactor,
            &event(
                Class::JobFailed,
                Severity::Warn,
                serde_json::json!({"parts": parts}),
            ),
        );
        assert!(line.len() <= rotate::MAX_ENTRY_BYTES, "{}", line.len());
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["detail"], serde_json::json!({"truncated": true}));
    }

    #[test]
    fn an_oversized_multibyte_entity_is_cut_to_a_bounded_prefix() {
        let redactor = redact::Redactor::from_home(None);
        let mut long = event(Class::JobFailed, Severity::Warn, serde_json::json!({}));
        long.entity_id = Some("😀".repeat(512));
        let line = entry(&redactor, &long);
        assert!(line.len() <= rotate::MAX_ENTRY_BYTES, "{}", line.len());
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        let expected = format!("{}[truncated]", "😀".repeat(MAX_ENTITY_CHARS));
        assert_eq!(value["entity"], expected.as_str());
        assert_eq!(value["detail"], serde_json::json!({"truncated": true}));
    }
}
