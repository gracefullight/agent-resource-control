//! Negotiated ordering within the existing writer transaction. This module
//! chooses a candidate; `decide` and permit insertion remain authoritative.
use super::{fair_head::Head, JobError, JobResult};
use arc_ipc::{jobs::JobId, traffic::scheduling::ForegroundSignal};
use arc_policy::FairnessReason;
use arc_traffic::{Active, Policy, TrafficClass};
use rusqlite::{params, Connection};

mod expected;
mod safety;

pub(super) use expected::Expected;

#[derive(Debug)]
struct Queued {
    sequence: u64,
    job_id: String,
    project: Option<String>,
    vendor: Option<String>,
    class: String,
    signal: Option<ForegroundSignal>,
    signal_order: Option<i64>,
}

fn queued(connection: &Connection) -> JobResult<Vec<Queued>> {
    let mut stmt = connection.prepare(
        "SELECT t.sequence,t.project_key,COALESCE(j.vendor,j.vendor_codex,j.vendor_ext),j.job_class,a.payload_redacted_json,a.rowid,t.job_id \
         FROM traffic_entries t JOIN jobs j ON j.id=t.job_id \
         LEFT JOIN audit_events a ON a.id='traffic-scheduling-'||t.job_id AND a.event_type='traffic.scheduling.v1' AND a.entity_id=t.job_id \
         WHERE t.state='QUEUED' AND j.job_class NOT IN ('DEV_SERVER','WATCH') ORDER BY t.sequence",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<i64>>(5)?,
            row.get::<_, String>(6)?,
        ))
    })?;
    rows.map(|row| {
        let (sequence, project, vendor, class, signal, signal_order, job_id) = row?;
        Ok(Queued {
            sequence: u64::try_from(sequence).map_err(|_| JobError::StorageFailure)?,
            job_id,
            project,
            vendor,
            class,
            signal: signal
                .map(|s| serde_json::from_str(&s).map_err(|_| JobError::StorageFailure))
                .transpose()?,
            signal_order,
        })
    })
    .collect()
}

/// Grant markers are append-only and survive a pause/resume invalidating a
/// reservation. Their rowids order decisions without relying on clock ticks.
pub(super) fn record_grant(
    connection: &Connection,
    id: &JobId,
    generation: u64,
    now: u64,
) -> JobResult<()> {
    // Leave old-only queues' audit history unchanged. Once a negotiated
    // waiter exists, every root grant participates in its durable age.
    let negotiated: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM traffic_entries t JOIN audit_events a ON a.id='traffic-scheduling-'||t.job_id AND a.event_type='traffic.scheduling.v1' WHERE t.state='QUEUED')",
        [], |row| row.get(0),
    )?;
    if !negotiated {
        return Ok(());
    }
    connection.execute("INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at) VALUES(?1,'INFO','traffic.scheduling.grant.v1',?2,NULL,?3)",
        params![format!("traffic-scheduling-grant-{}-{generation}",id.as_str()),id.as_str(),now as i64])?;
    let order = connection.last_insert_rowid();
    let vendor: Option<String> = connection.query_row(
        "SELECT COALESCE(vendor,vendor_codex,vendor_ext) FROM jobs WHERE id=?1",
        [id.as_str()],
        |row| row.get(0),
    )?;
    if let Some(vendor) = vendor {
        // A padded grant order permits an indexed reverse lookup while every
        // audit row remains immutable.
        connection.execute(
            "INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at) VALUES(?1,'INFO','traffic.scheduling.vendor-turn.v1',?2,NULL,?3)",
            params![format!("traffic-scheduling-vendor-{vendor}-{order:020}"),id.as_str(),now as i64])?;
    }
    Ok(())
}

/// Root grants of entries queued after this one, all made while it waited.
/// Counting grant markers, including distinct generations, also survives
/// reservation reset.
fn passes(connection: &Connection, sequence: u64) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM (SELECT 1 FROM traffic_entries t JOIN audit_events a \
         ON a.id >= 'traffic-scheduling-grant-'||t.job_id||'-' AND a.id < 'traffic-scheduling-grant-'||t.job_id||'.' \
         WHERE t.sequence>?1 AND a.event_type='traffic.scheduling.grant.v1' LIMIT 3)",
        [sequence as i64], |row| row.get(0),
    )?;
    u64::try_from(count).map_err(|_| JobError::StorageFailure)
}

fn fits(item: &Queued, active: Active, policy: &Policy) -> bool {
    let (class, count) = match item.class.as_str() {
        "BUILD" => (TrafficClass::Build, active.build),
        "TEST" => (TrafficClass::Test, active.test),
        "LINT" => (TrafficClass::Lint, active.lint),
        "TYPECHECK" => (TrafficClass::Typecheck, active.typecheck),
        _ => return false,
    };
    let class = policy.class(class);
    count < class.window
        && active
            .resources
            .cpu_millis
            .checked_add(class.reservation.cpu_millis)
            .is_some_and(|n| n <= policy.budget.cpu_millis)
        && active
            .resources
            .memory_bytes
            .checked_add(class.reservation.memory_bytes)
            .is_some_and(|n| n <= policy.budget.memory_bytes)
}

/// Per-vendor FIFO, and a missing vendor remains a barrier within its project
/// unless a verified foreground request passes a verified background entry.
fn representative(queue: &[Queued], index: usize, foreground: bool) -> bool {
    let item = &queue[index];
    !queue[..index].iter().any(|earlier| {
        earlier.project == item.project
            && (earlier.vendor == item.vendor
                || ((earlier.vendor.is_none() || item.vendor.is_none())
                    && !(foreground && earlier.signal == Some(ForegroundSignal::Background))))
    })
}

fn last_vendor(connection: &Connection, vendor: &str) -> JobResult<Option<i64>> {
    use rusqlite::OptionalExtension;
    Ok(connection.query_row(
        "SELECT rowid FROM audit_events WHERE id>=?1 AND id<?2 AND event_type='traffic.scheduling.vendor-turn.v1' ORDER BY id DESC LIMIT 1",
        params![format!("traffic-scheduling-vendor-{vendor}-"),format!("traffic-scheduling-vendor-{vendor}.")], |row|row.get(0),
    ).optional()?)
}

struct VendorTurn<'a> {
    vendor: &'a str,
    waiting: i64,
    last: Option<i64>,
}

fn vendor_permitted(item: &Queued, vendors: &[VendorTurn<'_>]) -> bool {
    let Some(vendor) = item.vendor.as_deref() else {
        return true;
    };
    let own = vendors
        .iter()
        .find(|turn| turn.vendor == vendor)
        .and_then(|turn| turn.last);
    vendors
        .iter()
        .filter(|turn| turn.vendor != vendor)
        .all(|turn| own.is_none_or(|last| last <= turn.waiting.max(turn.last.unwrap_or(0))))
}

/// The project turn composed with vendor turns: the waiter whose turn it is.
fn turn(
    queue: &[Queued],
    vendors: &[VendorTurn<'_>],
    safe: &[safety::Safety],
    base_index: usize,
    base: Option<FairnessReason>,
) -> (usize, Option<FairnessReason>) {
    let selected = &queue[base_index];
    // Once one vendor used its turn, admit another waiting vendor before
    // granting more of that vendor, even if its jobs span several projects.
    // Prefer the earliest representative satisfying both bounds and the
    // vendor turn, then any representative satisfying both bounds. When an
    // enqueue-protected vendor is behind a FIFO barrier, no representative
    // may satisfy both bounds. In that case preserve FIFO and project bounds
    // and permit progress instead of granting a non-representative or
    // deadlocking; the vendor enqueue bound cannot hold in that queue.
    if !safe[base_index].allowed() || !vendor_permitted(selected, vendors) {
        let safe_rep = |index: usize| representative(queue, index, false) && safe[index].allowed();
        let index = (0..queue.len())
            .find(|&index| safe_rep(index) && vendor_permitted(&queue[index], vendors))
            .or_else(|| (0..queue.len()).find(|&index| safe_rep(index)))
            .or_else(|| {
                (0..queue.len())
                    .find(|&index| representative(queue, index, false) && safe[index].project)
            })
            .unwrap_or(base_index);
        if index == base_index {
            return (index, base);
        }
        let reason = if !safe[base_index].project {
            FairnessReason::ProjectFairTurn
        } else {
            FairnessReason::VendorFairTurn
        };
        return (index, Some(reason));
    }
    // Keep the existing project turn. Within it, the earliest entry of each
    // known vendor competes by its last granted root permit. Unknown vendor
    // identities retain the existing within-project ordering.
    if selected.vendor.is_none() {
        return (base_index, base);
    }
    let last = |item: &Queued| {
        vendors
            .iter()
            .find(|turn| Some(turn.vendor) == item.vendor.as_deref())
            .and_then(|turn| turn.last)
    };
    let mut best = base_index;
    for (index, item) in queue.iter().enumerate() {
        if item.vendor.is_none()
            || item.project != selected.project
            || item.class != selected.class
            || !representative(queue, index, false)
            || !vendor_permitted(item, vendors)
            || !safe[index].allowed()
        {
            continue;
        }
        if (last(item), item.sequence) < (last(&queue[best]), queue[best].sequence) {
            best = index;
        }
    }
    if best == base_index {
        (base_index, base)
    } else {
        (best, Some(FairnessReason::VendorFairTurn))
    }
}

/// A bounded preference that may pass the waiter whose turn it is: verified
/// foreground before agent background work, a smaller class before a build,
/// or a fitting request while the waiter cannot fit. Only a permitted vendor's
/// FIFO representative is eligible. One queued after the waiter is counted by
/// `passes`; an earlier one is admitted only while the waiter cannot fit and
/// does not pass it. Every candidate is checked against both bounds, and
/// whether it fits is judged under its own effective policy (`policies`,
/// indexed like `queue`). `foreground_active` is the
/// `traffic.foreground_priority` switch: OFF skips only the verified
/// foreground preference.
#[allow(clippy::too_many_arguments)]
fn preference(
    queue: &[Queued],
    vendors: &[VendorTurn<'_>],
    safe: &[safety::Safety],
    waiter: usize,
    passed: u64,
    active: Active,
    policies: &[Policy],
    foreground_active: bool,
) -> Option<(usize, FairnessReason)> {
    let turn = &queue[waiter];
    let fitting = fits(turn, active, &policies[waiter]);
    // An earlier entry granted before the waiter does not pass it, so while
    // the waiter cannot fit any earlier fitting representative may also run.
    let eligible = |index: usize, foreground: bool| {
        let item = &queue[index];
        (item.sequence > turn.sequence || (!fitting && index != waiter))
            && representative(queue, index, foreground)
            && fits(item, active, &policies[index])
            && vendor_permitted(item, vendors)
            && safe[index].allowed()
    };
    if foreground_active && turn.signal == Some(ForegroundSignal::Background) {
        if let Some(index) = (0..queue.len()).find(|&index| {
            queue[index].signal == Some(ForegroundSignal::Foreground)
                && eligible(index, true)
                && (queue[index].project == turn.project || passed == 0)
        }) {
            return Some((index, FairnessReason::ForegroundPreference));
        }
    }
    // Build has the largest default reservation. Smaller eligible classes may
    // pass it twice; if the waiter cannot currently fit, this is bounded
    // backfilling.
    if turn.class != "BUILD" && fitting {
        return None;
    }
    (0..queue.len())
        .find(|&index| {
            (turn.class != "BUILD" || queue[index].class != "BUILD") && eligible(index, false)
        })
        .map(|index| {
            let why = if fitting {
                FairnessReason::ShortJobPreference
            } else {
                FairnessReason::Backfill
            };
            (index, why)
        })
}

pub(super) fn select(
    connection: &Connection,
    active: Active,
    policy_of: &mut dyn FnMut(&str) -> JobResult<Policy>,
    base: Head,
    held: &[u64],
    now_ms: u64,
) -> JobResult<Head> {
    let mut all = queued(connection)?;
    // A held entry (TRF-012/TRF-017) is neither a candidate nor a barrier.
    all.retain(|q| !held.contains(&q.sequence));
    // A keyless or legacy entry is an ordering barrier for this extension.
    let limit = all
        .iter()
        .position(|q| q.project.is_none() || q.signal.is_none())
        .unwrap_or(all.len());
    let queue = &all[..limit];
    if queue.is_empty() || !queue.iter().any(|q| q.sequence == base.sequence) {
        return Ok(base);
    }
    let mut vendors: Vec<VendorTurn<'_>> = Vec::new();
    for item in queue {
        if let Some(vendor) = item.vendor.as_deref() {
            if !vendors.iter().any(|turn| turn.vendor == vendor) {
                vendors.push(VendorTurn {
                    vendor,
                    waiting: item.signal_order.ok_or(JobError::StorageFailure)?,
                    last: last_vendor(connection, vendor)?,
                });
            }
        }
    }
    let base_index = queue
        .iter()
        .position(|q| q.sequence == base.sequence)
        .ok_or(JobError::StorageFailure)?;
    let safe = safety::evaluate(connection, queue)?;
    let (waiter, reason) = turn(queue, &vendors, &safe, base_index, base.reason);
    let head = |index: usize, reason| Head {
        sequence: queue[index].sequence,
        earliest: base.earliest,
        reason,
        expected: None,
    };
    let policies = queue
        .iter()
        .map(|item| policy_of(&item.job_id))
        .collect::<JobResult<Vec<_>>>()?;
    // The oldest negotiated project representative keeps its accumulated age
    // even when project/vendor fairness changes the selected turn. Once two
    // later grants have passed it, no further preference or size-based
    // backfill may pass it. Fair project turns can still precede it; after
    // another grant it advances unless that would pass a protected project
    // or vendor again. While it cannot fit, a short job whose expected
    // completion fits before its earliest start may still run (TRF-022).
    let oldest_passed = passes(connection, queue[0].sequence)?;
    if oldest_passed >= 2 {
        if waiter == 0 || (oldest_passed >= 3 && safe[0].allowed()) {
            if fits(&queue[0], active, &policies[0]) {
                return Ok(head(0, Some(FairnessReason::AgedTurn)));
            }
            let found = expected::backfill(
                connection, queue, &vendors, &safe, active, &policies, now_ms,
            )?;
            let mut chosen = match found.index {
                Some(index) => head(index, None),
                None => head(0, Some(FairnessReason::AgedTurn)),
            };
            chosen.expected = Some(Box::new(found.expected));
            return Ok(chosen);
        }
        return Ok(head(waiter, reason));
    }
    let passed = if waiter == 0 {
        oldest_passed
    } else {
        passes(connection, queue[waiter].sequence)?
    };
    // `traffic.foreground_priority` (TRF-010 item 2): OFF stops the
    // verified-foreground preference; the unverified barrier is unchanged.
    let foreground = crate::learning::foreground::preference_active(connection)?;
    let chosen = preference(
        queue, &vendors, &safe, waiter, passed, active, &policies, foreground,
    );
    Ok(match chosen {
        Some((index, why)) => head(index, Some(why)),
        None => head(waiter, reason),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::TransactionBehavior;

    #[test]
    fn grant_age_counts_distinct_generations_and_rolls_back_atomically() {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE jobs(id TEXT PRIMARY KEY,vendor TEXT,vendor_codex TEXT,vendor_ext TEXT); \
            CREATE TABLE traffic_entries(sequence INTEGER PRIMARY KEY,job_id TEXT,state TEXT); \
            CREATE TABLE audit_events(id TEXT PRIMARY KEY,severity TEXT,event_type TEXT,entity_id TEXT,payload_redacted_json TEXT,created_at INTEGER);").unwrap();
        let older = JobId::try_from("1".repeat(32)).unwrap();
        let newer = JobId::try_from("2".repeat(32)).unwrap();
        c.execute(
            "INSERT INTO jobs VALUES(?1,NULL,NULL,NULL)",
            [older.as_str()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO jobs VALUES(?1,'cursor',NULL,NULL)",
            [newer.as_str()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO traffic_entries VALUES(1,?1,'QUEUED')",
            [older.as_str()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO traffic_entries VALUES(2,?1,'QUEUED')",
            [newer.as_str()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO audit_events VALUES(?1,'INFO','traffic.scheduling.v1',?2,'\"unknown\"',1)",
            params![
                format!("traffic-scheduling-{}", older.as_str()),
                older.as_str()
            ],
        )
        .unwrap();
        let tx = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        record_grant(&tx, &newer, 2, 10).unwrap();
        let first = last_vendor(&tx, "cursor").unwrap().unwrap();
        assert_eq!(passes(&tx, 1).unwrap(), 1);
        // A second reservation of the same job counts even at the same time.
        record_grant(&tx, &newer, 3, 10).unwrap();
        assert!(last_vendor(&tx, "cursor").unwrap().unwrap() > first);
        assert_eq!(passes(&tx, 1).unwrap(), 2);
        tx.rollback().unwrap();
        assert_eq!(passes(&c, 1).unwrap(), 0);
        assert_eq!(last_vendor(&c, "cursor").unwrap(), None);
    }
}
