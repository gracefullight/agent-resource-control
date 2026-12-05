//! Fairness constraints evaluated before selecting any negotiated candidate.
//!
//! Project protection begins when an entry heads its project. Known-vendor
//! protection counts earlier grants from enqueue, even while a same-project
//! FIFO predecessor prevents the waiter from being selected. Those constraints
//! can conflict; the selector retains project and FIFO ordering in that case.
use super::{JobError, JobResult, Queued};
use rusqlite::{params, Connection};
use std::collections::HashMap;

#[derive(Clone, Copy, Default)]
pub(super) struct Safety {
    pub project: bool,
    pub vendor: bool,
}

impl Safety {
    pub fn allowed(self) -> bool {
        self.project && self.vendor
    }
}

/// The audit rowid at which `item` became its project's head.
fn project_since(connection: &Connection, item: &Queued) -> JobResult<i64> {
    let own = item.signal_order.ok_or(JobError::StorageFailure)?;
    let project = item.project.as_deref().ok_or(JobError::StorageFailure)?;
    let granted: Option<i64> = connection.query_row(
        "SELECT MAX(a.rowid) FROM traffic_entries t JOIN audit_events a \
         ON a.id >= 'traffic-scheduling-grant-'||t.job_id||'-' AND a.id < 'traffic-scheduling-grant-'||t.job_id||'.' \
         WHERE t.project_key=?1 AND t.sequence<?2 AND a.event_type='traffic.scheduling.grant.v1'",
        params![project, item.sequence as i64],
        |row| row.get(0),
    )?;
    Ok(granted.map_or(own, |granted| granted.max(own)))
}

/// Did this project already grant an earlier same-class entry while `item`
/// was its project's representative? The audit rowid orders queueing and
/// grants transactionally.
fn project_passed(
    connection: &Connection,
    item: &Queued,
    project: &str,
    since: i64,
) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit_events a CROSS JOIN traffic_entries t CROSS JOIN jobs j \
         WHERE a.rowid>?4 AND a.event_type='traffic.scheduling.grant.v1' \
          AND t.job_id=a.entity_id AND j.id=t.job_id AND t.sequence<?1 \
          AND t.project_key=?2 AND j.job_class=?3)",
        params![item.sequence as i64, project, item.class, since],
        |row| row.get(0),
    )?)
}

/// Vendor passes count earlier jobs granted after the competing entry queued.
/// A later job is not an earlier-vendor pass.
fn vendor_passed(
    connection: &Connection,
    item: &Queued,
    vendor: &str,
    since: i64,
) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit_events a CROSS JOIN traffic_entries t CROSS JOIN jobs j \
         WHERE a.rowid>?3 AND a.event_type='traffic.scheduling.grant.v1' \
          AND t.job_id=a.entity_id AND j.id=t.job_id AND t.sequence<?1 \
          AND COALESCE(j.vendor,j.vendor_codex,j.vendor_ext)=?2)",
        params![item.sequence as i64, vendor, since],
        |row| row.get(0),
    )?)
}

fn cached<K: std::hash::Hash + Eq, V: Copy>(
    entries: &mut HashMap<K, V>,
    key: K,
    read: impl FnOnce() -> JobResult<V>,
) -> JobResult<V> {
    if let Some(value) = entries.get(&key) {
        return Ok(*value);
    }
    let value = read()?;
    entries.insert(key, value);
    Ok(value)
}

/// Mark candidates that would pass a protected project or vendor a second
/// time; the selector also handles incompatible constraints.
pub(super) fn evaluate(connection: &Connection, queue: &[Queued]) -> JobResult<Vec<Safety>> {
    let mut safety = vec![
        Safety {
            project: true,
            vendor: true
        };
        queue.len()
    ];
    let earliest = queue
        .first()
        .and_then(|item| item.signal_order)
        .ok_or(JobError::StorageFailure)?;
    let has_grants: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit_events WHERE rowid>?1 AND event_type='traffic.scheduling.grant.v1')",
        [earliest], |row| row.get(0),
    )?;
    if !has_grants {
        return Ok(safety);
    }
    // Protect project heads and every known-vendor waiter from enqueue.
    let project_head: Vec<bool> = (0..queue.len())
        .map(|w| !queue[..w].iter().any(|e| e.project == queue[w].project))
        .collect();
    let mut project_since = HashMap::new();
    let mut projects = HashMap::new();
    let mut vendors = HashMap::new();
    for (index, candidate) in queue.iter().enumerate() {
        let project = candidate
            .project
            .as_deref()
            .ok_or(JobError::StorageFailure)?;
        for (offset, waiter) in queue[index + 1..].iter().enumerate() {
            let w = index + 1 + offset;
            if safety[index].project
                && project_head[w]
                && waiter.project.as_deref() != Some(project)
                && waiter.class == candidate.class
            {
                let from = cached(&mut project_since, waiter.sequence, || {
                    self::project_since(connection, waiter)
                })?;
                if cached(&mut projects, (waiter.sequence, project), || {
                    project_passed(connection, waiter, project, from)
                })? {
                    safety[index].project = false;
                }
            }
            if safety[index].vendor {
                if let (Some(vendor), Some(other)) =
                    (candidate.vendor.as_deref(), waiter.vendor.as_deref())
                {
                    if vendor != other {
                        let from = waiter.signal_order.ok_or(JobError::StorageFailure)?;
                        if cached(&mut vendors, (waiter.sequence, vendor), || {
                            vendor_passed(connection, waiter, vendor, from)
                        })? {
                            safety[index].vendor = false;
                        }
                    }
                }
            }
            if !safety[index].project && !safety[index].vendor {
                break;
            }
        }
    }
    Ok(safety)
}
