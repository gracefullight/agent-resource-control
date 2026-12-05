//! Restart reconciliation of DELETING rows and the Activity read.
use super::*;

/// The DELETING rows of one kind, oldest first. Rows of other kinds and
/// Process Reaper rows (NULL kind) are never returned.
pub fn deleting_rows(connection: &Connection, kind: SweepKind) -> JobResult<Vec<LedgerRow>> {
    rows(
        connection,
        concat!(
            "AND ",
            crate::ledger_kind!("g"),
            "=?1 AND g.state='DELETING' ORDER BY g.updated_at,g.id"
        ),
        &[&kind.as_str()],
    )
}

/// Restart reconciliation for one lane: every DELETING row of the verifier's
/// kind gets its verdict applied. A changed identity is never deleted.
pub fn recover(
    connection: &Connection,
    verifier: &dyn DeletingVerifier,
    now: u64,
) -> JobResult<RecoveryReport> {
    valid_now(now)?;
    let mut report = RecoveryReport::default();
    for row in deleting_rows(connection, verifier.kind())? {
        match verifier.verify(&row) {
            RecoveryVerdict::Deleted { reclaimed_bytes } => {
                verified(connection, &row.id, reclaimed_bytes, now)?;
                report.verified.push(row.id);
            }
            RecoveryVerdict::IdentityChanged => {
                let reason = arc_ipc::sweep::project::PROTECTION_PATH_CHANGED.to_owned();
                fail(connection, &row.id, &Failure::Protected(reason), now)?;
                report.protected.push(row.id);
            }
            RecoveryVerdict::Failed(code) => {
                let failure = Failure::Error {
                    code,
                    reclaimed_bytes: None,
                };
                fail(connection, &row.id, &failure, now)?;
                report.failed.push(row.id);
            }
            RecoveryVerdict::Resume => report.resume.push(row),
        }
    }
    Ok(report)
}

/// The Activity read (SRS 12.12): newest first, optionally one kind.
pub fn activity(
    connection: &Connection,
    kind: Option<SweepKind>,
    limit: u32,
) -> JobResult<Vec<ActivityEntry>> {
    let limit = i64::from(limit.min(arc_ipc::sweep::MAX_HISTORY_ENTRIES));
    let found = match kind {
        Some(kind) => rows(
            connection,
            concat!(
                "AND ",
                crate::ledger_kind!("g"),
                "=?1 ORDER BY g.updated_at DESC,g.rowid DESC LIMIT ?2"
            ),
            &[&kind.as_str(), &limit],
        )?,
        None => rows(
            connection,
            "ORDER BY g.updated_at DESC,g.rowid DESC LIMIT ?1",
            &[&limit],
        )?,
    };
    Ok(found
        .into_iter()
        .map(|row| ActivityEntry {
            kind: row.kind,
            resource_type: row.resource_type,
            catalogue_class: row.catalogue_class,
            masked_path: row.masked_path,
            state: row.state,
            protection_reason: row.protection_reason,
            error_code: row.error_code,
            last_activity_at_ms: row.last_activity_at_ms,
            last_activity_evidence: row.last_activity_evidence,
            estimated: row.estimated,
            estimated_bytes: row.estimated_bytes,
            reclaimed_bytes: row.reclaimed_bytes,
            attempt_count: row.attempt_count,
            updated_at_ms: row.updated_at_ms,
        })
        .collect())
}
