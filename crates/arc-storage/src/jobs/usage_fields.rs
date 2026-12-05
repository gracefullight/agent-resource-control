//! Usage attribution on a new job row (lane B, MTR-004, MET-026).
//!
//! Called once per created job, inside the transaction that inserted it:
//! from lifecycle registration (`transitions::start`) and from Traffic
//! admission. Writes `jobs.vendor` (`claude-code`, `cursor`),
//! `jobs.vendor_codex` (`codex`) or `jobs.vendor_ext` (the eight vendors of
//! migration 0014), exactly one of them per vendor, `jobs.hook_overhead_ms` and
//! `jobs.project_key` (migration 0009); `project` is the fairness key an
//! enqueue already carries, used when the usage fields name no project, and
//! `jobs.session_key` (migration 0010): the hook's opaque session digest,
//! never a raw vendor session id. A job without any of them keeps NULL
//! columns: a direct command records no vendor, overhead or session, and no
//! value is ever invented.
use super::JobResult;
use arc_ipc::{
    jobs::{usage::UsageFields, JobId},
    traffic::fairness::ProjectKey,
};
use rusqlite::{params, Connection};

/// The `jobs` column that holds a vendor id: the original two keep
/// `vendor`, Codex keeps `vendor_codex`, every later vendor `vendor_ext`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Vendor,
    Codex,
    Ext,
}

impl Column {
    fn of(vendor: &str) -> Self {
        match vendor {
            "claude-code" | "cursor" => Self::Vendor,
            "codex" => Self::Codex,
            _ => Self::Ext,
        }
    }
}

pub(crate) fn record(
    connection: &Connection,
    job_id: &JobId,
    usage: Option<&UsageFields>,
    project: Option<&ProjectKey>,
) -> JobResult<()> {
    let vendor = usage.and_then(|u| u.vendor).map(|v| v.as_str());
    let overhead = usage
        .and_then(|u| u.hook_overhead_ms)
        .map(|o| i64::try_from(o.get()))
        .transpose()
        .map_err(|_| super::JobError::InvalidRequest)?;
    let project = usage
        .and_then(|u| u.project_key.as_ref())
        .or(project)
        .map(ProjectKey::as_str);
    let session = usage
        .and_then(|u| u.session_key.as_ref())
        .map(|key| key.as_str());
    if vendor.is_none() && overhead.is_none() && project.is_none() && session.is_none() {
        return Ok(());
    }
    let column = |wanted: Column| vendor.filter(|v| Column::of(v) == wanted);
    let changed = connection.execute(
        "UPDATE jobs SET vendor=?2,hook_overhead_ms=?3,project_key=?4,session_key=?5,vendor_codex=?6,vendor_ext=?7 WHERE id=?1",
        params![
            job_id.as_str(),
            column(Column::Vendor),
            overhead,
            project,
            session,
            column(Column::Codex),
            column(Column::Ext)
        ],
    )?;
    if changed == 1 {
        Ok(())
    } else {
        Err(super::JobError::StorageFailure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::jobs::usage::{HookOverheadMs, SessionKey, Vendor};

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccccccccccccccccccc";
    const X: &str = "dddddddddddddddddddddddddddddddd";

    fn database() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE jobs(id TEXT PRIMARY KEY, vendor TEXT, vendor_codex TEXT, vendor_ext TEXT, hook_overhead_ms INTEGER,
                 project_key TEXT, session_key TEXT);",
            )
            .unwrap();
        for id in [A, B, C] {
            connection
                .execute("INSERT INTO jobs(id) VALUES(?1)", [id])
                .unwrap();
        }
        connection
    }

    fn row(connection: &Connection, id: &str) -> (Option<String>, Option<i64>, Option<String>) {
        connection
            .query_row(
                "SELECT vendor,hook_overhead_ms,project_key FROM jobs WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
    }

    fn session(connection: &Connection, id: &str) -> Option<String> {
        connection
            .query_row("SELECT session_key FROM jobs WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn id(text: &str) -> JobId {
        JobId::try_from(text.to_owned()).unwrap()
    }

    #[test]
    fn codex_uses_only_the_additive_column() {
        let connection = database();
        let usage = UsageFields {
            vendor: Some(Vendor::Codex),
            ..UsageFields::default()
        };
        record(&connection, &id(A), Some(&usage), None).unwrap();
        let values: (Option<String>, Option<String>) = connection
            .query_row(
                "SELECT vendor,vendor_codex FROM jobs WHERE id=?1",
                [A],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(values, (None, Some("codex".into())));
    }

    #[test]
    fn each_catalogue_vendor_is_stored_in_exactly_one_column() {
        let connection = database();
        for (n, vendor) in Vendor::ALL.into_iter().enumerate() {
            let job = format!("{:032x}", n + 100);
            connection
                .execute("INSERT INTO jobs(id) VALUES(?1)", [&job])
                .unwrap();
            let usage = UsageFields {
                vendor: Some(vendor),
                ..UsageFields::default()
            };
            record(&connection, &id(&job), Some(&usage), None).unwrap();
            let columns: (Option<String>, Option<String>, Option<String>) = connection
                .query_row(
                    "SELECT vendor,vendor_codex,vendor_ext FROM jobs WHERE id=?1",
                    [&job],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            let id = Some(vendor.as_str().to_owned());
            let expected = match vendor.as_str() {
                "claude-code" | "cursor" => (id, None, None),
                "codex" => (None, id, None),
                _ => (None, None, id),
            };
            assert_eq!(columns, expected, "{vendor:?}");
        }
    }

    #[test]
    fn hook_fields_and_the_project_key_are_stored_and_absent_fields_stay_null() {
        let connection = database();
        let key = ProjectKey::try_from("ab".repeat(32)).unwrap();
        let other = ProjectKey::try_from("cd".repeat(32)).unwrap();
        let digest = SessionKey::try_from("ef".repeat(32)).unwrap();
        let usage = UsageFields {
            vendor: Some(Vendor::ClaudeCode),
            hook_overhead_ms: Some(HookOverheadMs::try_from(0).unwrap()),
            project_key: None,
            session_key: Some(digest),
        };
        record(&connection, &id(A), Some(&usage), Some(&key)).unwrap();
        assert_eq!(
            row(&connection, A),
            (Some("claude-code".into()), Some(0), Some("ab".repeat(32)))
        );
        assert_eq!(session(&connection, A), Some("ef".repeat(32)));
        // The registration's own project key wins over a fairness key.
        let usage = UsageFields {
            project_key: Some(other),
            ..UsageFields::default()
        };
        record(&connection, &id(B), Some(&usage), Some(&key)).unwrap();
        assert_eq!(row(&connection, B), (None, None, Some("cd".repeat(32))));
        // A direct command without a key writes nothing.
        record(&connection, &id(C), None, None).unwrap();
        record(&connection, &id(C), Some(&UsageFields::default()), None).unwrap();
        assert_eq!(row(&connection, C), (None, None, None));
        assert_eq!(session(&connection, B), None);
        assert_eq!(session(&connection, C), None);
        // A row that does not exist is a storage failure, never a silent loss.
        assert_eq!(
            record(&connection, &id(X), Some(&usage), None),
            Err(super::super::JobError::StorageFailure)
        );
    }
}
