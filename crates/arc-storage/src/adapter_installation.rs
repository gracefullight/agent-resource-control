//! Lane C: the `adapter_installations` writer (migration 0013; R-016 item
//! 2; SRS §14.4 L1996).
//!
//! One row per `arcctl hooks install` trust review, passed or refused. Only
//! the daemon's single writer calls [`record`], through
//! `plugins.install.v1.record`; rows are append-only. The record carries
//! paths and a digest only, never settings contents or credentials.
use crate::jobs::{JobError, JobResult};
use arc_ipc::plugins::install_record::InstallRecord;
use rusqlite::{params, Connection};

/// The largest `recorded_at_ms` stored (JavaScript's safe integer range).
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Append one validated record at `now_ms` and return its row id. An
/// invalid record or clock is refused before any write.
pub fn record(connection: &Connection, record: &InstallRecord, now_ms: u64) -> JobResult<i64> {
    if !record.is_valid() || now_ms > MAX_SAFE_INTEGER {
        return Err(JobError::InvalidRequest);
    }
    connection.execute(
        "INSERT INTO adapter_installations(vendor,scope,settings_path,binary_path,
         binary_canonical_path,binary_sha256,outcome,failed_check,recorded_at_ms)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            record.vendor.as_str(),
            record.scope.as_str(),
            record.settings_path,
            record.binary_path,
            record.binary_canonical_path,
            record.binary_sha256,
            record.outcome.as_str(),
            record.failed_check.map(|check| check.as_str()),
            now_ms as i64,
        ],
    )?;
    Ok(connection.last_insert_rowid())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::plugins::{
        install_record::{InstallOutcome, InstallScope, TrustCheck},
        VendorId,
    };

    fn database() -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!(
            "arc-adapter-installations-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let connection = crate::open_and_migrate(dir.join("db")).unwrap();
        (dir, connection)
    }

    /// A passed and a refused review are appended with their stored names;
    /// an invalid record or clock writes nothing.
    #[test]
    fn passed_and_refused_reviews_are_appended_and_invalid_ones_write_nothing() {
        let (dir, connection) = database();
        let passed = InstallRecord {
            vendor: VendorId::ClaudeCode,
            scope: InstallScope::Workspace,
            settings_path: "/w/.claude/settings.json".into(),
            binary_path: "/b/arcctl".into(),
            binary_canonical_path: Some("/private/b/arcctl".into()),
            binary_sha256: Some("0f".repeat(32)),
            outcome: InstallOutcome::Passed,
            failed_check: None,
        };
        let refused = InstallRecord {
            outcome: InstallOutcome::Refused,
            failed_check: Some(TrustCheck::SettingsSymlinkEscape),
            ..passed.clone()
        };
        assert_eq!(record(&connection, &passed, 5).unwrap(), 1);
        assert_eq!(record(&connection, &refused, 6).unwrap(), 2);
        let invalid = InstallRecord {
            failed_check: None,
            ..refused.clone()
        };
        assert!(matches!(
            record(&connection, &invalid, 7),
            Err(JobError::InvalidRequest)
        ));
        assert!(matches!(
            record(&connection, &passed, MAX_SAFE_INTEGER + 1),
            Err(JobError::InvalidRequest)
        ));
        let rows: Vec<(String, String, String, Option<String>, i64)> = connection
            .prepare(
                "SELECT vendor,scope,outcome,failed_check,recorded_at_ms
                 FROM adapter_installations ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                (
                    "claude-code".into(),
                    "workspace".into(),
                    "passed".into(),
                    None,
                    5
                ),
                (
                    "claude-code".into(),
                    "workspace".into(),
                    "refused".into(),
                    Some("settings_symlink_escape".into()),
                    6
                ),
            ]
        );
        drop(connection);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
