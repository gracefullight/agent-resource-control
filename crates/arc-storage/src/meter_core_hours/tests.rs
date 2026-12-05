use super::*;
use arc_ipc::meter::{core_hours::decode_result, trend::TrendRange};

const HOUR_MS: u64 = 3_600_000;
const END: u64 = 1_800_000_000_000;

fn migrated() -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    crate::migration::migrate(&mut db, crate::migration::MIGRATIONS).unwrap();
    db
}

/// One finished job and, when `relation` is set, its stored Meter report
/// with the waited CPU total `cpu` (JSON text, so `null` is expressible).
fn job(db: &Connection, n: u32, class: &str, state: &str, at: u64, report: Option<(&str, &str)>) {
    let id = format!("{n:032x}");
    db.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,finished_at)
         VALUES(?1,?2,'HOST_LOCAL','OBSERVE',?3,?4,?4)",
        params![id, class, state, at as i64],
    )
    .unwrap();
    if let Some((relation, cpu)) = report {
        let root = if relation == "canonical_root" {
            id.clone()
        } else {
            format!("{:032x}", 1)
        };
        db.execute(
            "INSERT INTO job_meter_summaries(job_id,measurement_aware,relation,root_job_id,
               terminal_at_ms,report_id,report_json) VALUES(?1,1,?2,?3,?4,?1,?5)",
            params![
                id,
                relation,
                root,
                at as i64,
                format!(r#"{{"cpu_core_seconds":{{"total":{cpu}}}}}"#)
            ],
        )
        .unwrap();
    }
}

fn day() -> CoreHoursQuery {
    CoreHoursQuery {
        range: TrendRange::Day,
        end_ms: END,
    }
}

/// MTR-017 item 1: only completed local jobs in the window count, only
/// canonical-root reports with a CPU total are measured, and the ratio is
/// exactly measured jobs / (CPU seconds / 3600).
#[test]
fn mtr_017_counts_completed_jobs_and_divides_by_measured_core_hours_exactly() {
    let db = migrated();
    let (start, end) = day().window().unwrap();
    let inside = start + HOUR_MS;
    job(
        &db,
        1,
        "BUILD",
        "SUCCEEDED",
        inside,
        Some(("canonical_root", "1800")),
    );
    job(
        &db,
        2,
        "TEST",
        "FAILED",
        inside,
        Some(("canonical_root", "3600.0")),
    );
    job(
        &db,
        3,
        "BUILD",
        "SIGNALED",
        end - 1,
        Some(("canonical_root", "1800")),
    );
    // Completed but not measured: nested in a root, or no CPU total.
    job(
        &db,
        4,
        "BUILD",
        "SUCCEEDED",
        inside,
        Some(("included_in_root", "999")),
    );
    job(
        &db,
        5,
        "LINT",
        "SUCCEEDED",
        start,
        Some(("canonical_root", "null")),
    );
    job(&db, 6, "TYPECHECK", "SUCCEEDED", inside, None);
    // Never counted: remote, outside the window, not a completed run.
    job(
        &db,
        7,
        "REMOTE_EXEC",
        "SUCCEEDED",
        inside,
        Some(("canonical_root", "99")),
    );
    job(
        &db,
        8,
        "BUILD",
        "SUCCEEDED",
        start - 1,
        Some(("canonical_root", "99")),
    );
    job(
        &db,
        9,
        "BUILD",
        "SUCCEEDED",
        end,
        Some(("canonical_root", "99")),
    );
    job(&db, 10, "BUILD", "SPAWN_FAILED", inside, None);
    job(&db, 11, "BUILD", "OUTCOME_UNKNOWN", inside, None);
    let reply = read(&db, &day()).unwrap();
    assert_eq!((reply.start_ms, reply.end_ms), (start, end));
    assert_eq!((reply.completed_jobs, reply.measured_jobs), (6, 3));
    assert_eq!(reply.cpu_core_hours, Some(2.0));
    assert_eq!(reply.jobs_per_core_hour, Some(1.5));
    let wire = serde_json::to_value(&reply).unwrap();
    assert_eq!(decode_result(&wire, &day()).unwrap(), reply);
}

/// Zero measured CPU is zero core-hours with a `null` ratio, and a window
/// without a measured job has `null` core-hours: never infinity or 0.
#[test]
fn mtr_017_zero_or_unknown_core_hours_is_no_data() {
    let db = migrated();
    let (start, _) = day().window().unwrap();
    let empty = read(&db, &day()).unwrap();
    assert_eq!((empty.completed_jobs, empty.measured_jobs), (0, 0));
    assert_eq!(
        (empty.cpu_core_hours, empty.jobs_per_core_hour),
        (None, None)
    );
    job(
        &db,
        1,
        "BUILD",
        "SUCCEEDED",
        start,
        Some(("canonical_root", "0")),
    );
    let zero = read(&db, &day()).unwrap();
    assert_eq!((zero.completed_jobs, zero.measured_jobs), (1, 1));
    assert_eq!(zero.cpu_core_hours, Some(0.0));
    assert_eq!(zero.jobs_per_core_hour, None);
    let wire = serde_json::to_value(&zero).unwrap();
    assert_eq!(wire["jobs_per_core_hour"], serde_json::Value::Null);
    assert!(decode_result(&wire, &day()).is_ok());
}

/// An invalid window is refused before any read.
#[test]
fn mtr_017_refuses_a_window_outside_the_trend_contract() {
    let db = migrated();
    let query = CoreHoursQuery {
        range: TrendRange::Day,
        end_ms: u64::MAX,
    };
    assert_eq!(read(&db, &query), Err(JobError::InvalidRequest));
}
