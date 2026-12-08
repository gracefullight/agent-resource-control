//! Summary reads through built `arcctl`, the interval store recompute and
//! the shared assertions of `process_attribution.rs`.
use crate::{
    fixture::{Line, Probe},
    journey::{self, Sandbox},
    runtime::Fixture,
};
use arc_core::{
    job_meter::{JobMeterSummary, SummaryAccounting},
    process_identity::ProcessIdentity,
};
use arc_ipc::meter::quality::Availability;
use arc_ipc::{
    jobs::usage::Vendor,
    meter::{attribution::AttributionSection, job_tree::SUMMARY_KEY},
};
use arc_storage::attribution::IntervalStore;
use rusqlite::params;
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Float rounding of one aggregate summed per interval, never a measurement
/// tolerance: every comparison below is an exact subset relation in ns.
pub const ROUNDING: f64 = 1e-9;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

pub fn identity(pid: u64) -> ProcessIdentity {
    ProcessIdentity::capture(pid as u32).unwrap()
}

/// The attribution section of `arcctl meter summary --by vendor ... --json`.
pub fn attribution(f: &Fixture, s: &Sandbox, cwd: &Path, from: u64, to: u64) -> AttributionSection {
    let output = crate::fixture::meter_read(
        s.arcctl(f, cwd).args([
            "meter",
            "summary",
            "--by",
            "vendor",
            "--from",
            &from.to_string(),
            "--to",
            &to.to_string(),
            "--bucket",
            "hour",
            "--json",
        ]),
        "arcctl meter summary",
    );
    assert!(output.status.success(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    // Unattributed CPU is never a vendor group of the job summary.
    for group in value["groups"].as_array().unwrap() {
        let vendor = group["vendor"].as_str();
        assert!(
            vendor.is_some_and(|v| v == "none" || Vendor::ALL.iter().any(|x| x.as_str() == v)),
            "{group}"
        );
    }
    let section: AttributionSection = serde_json::from_value(value["attribution"].clone())
        .expect("the daemon advertises meter.attribution.v1");
    assert!(section.is_valid(), "{section:?}");
    assert_eq!((section.window.from_ms, section.window.to_ms), (from, to));
    section
}

/// The abbreviated vendor command uses one captured end and a 24-hour window.
pub fn assert_default_vendor_summary(
    f: &Fixture,
    s: &Sandbox,
    cwd: &Path,
    store: &IntervalStore,
    witness: &Path,
) {
    let before = now_ms();
    // Every interval of this test lies inside the 24-hour window, and one
    // that ended before `before` was committed before the CLI ran.
    let floor = stored(store, 0, before).0;
    let output = crate::fixture::meter_read(
        s.arcctl(f, cwd)
            .args(["meter", "summary", "--by", "vendor", "--json"]),
        "default vendor summary",
    );
    let after = now_ms();
    assert!(output.status.success(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let query = &value["query"];
    let from = query["from_ms"].as_u64().unwrap();
    let to = query["to_ms"].as_u64().unwrap();
    assert!(before <= to && to <= after, "{query}");
    assert_eq!(to.checked_sub(from), Some(24 * 60 * 60 * 1000));
    assert_eq!(query["by"], "vendor");
    assert_eq!(query["bucket"], "hour");
    let section: AttributionSection = serde_json::from_value(value["attribution"].clone()).unwrap();
    assert!(
        section.is_valid() && section.window.scans >= 2,
        "{section:?}"
    );
    assert_eq!((section.window.from_ms, section.window.to_ms), (from, to));
    assert_ratio_or_failure(&section, witness);
    assert_matches_snapshot(&section, store, floor);
}

/// The job's v1 waited CPU (`wait4` of the managed root), once recorded.
pub fn waited_cpu(f: &Fixture, s: &Sandbox, cwd: &Path, job: &str) -> f64 {
    let mut waited = None;
    journey::eventually("recorded waited job report", || {
        let output = crate::fixture::meter_read(
            s.arcctl(f, cwd)
                .args(["meter", "summary", "--job", job, "--json"]),
            "meter summary --job",
        );
        assert!(output.status.success(), "{output:?}");
        let mut value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        value.as_object_mut().unwrap().remove(SUMMARY_KEY);
        let summary: JobMeterSummary = serde_json::from_value(value).unwrap();
        waited = match summary.accounting {
            SummaryAccounting::Recorded { report } => report.cpu_core_seconds.total,
            _ => None,
        };
        waited.is_some()
    });
    waited.unwrap()
}

/// One stored interval of the daemon's interval store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub scanner: String,
    pub start: u64,
    pub end: u64,
    pub measured: bool,
}

pub fn store_db(store: &IntervalStore) -> rusqlite::Connection {
    let db = rusqlite::Connection::open_with_flags(
        store.path(),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    db.busy_timeout(Duration::from_secs(60)).unwrap();
    db
}

pub fn intervals(store: &IntervalStore) -> Vec<Stored> {
    let db = store_db(store);
    let mut statement = db
        .prepare(
            "SELECT scanner,start_ms,end_ms,status FROM attribution_intervals ORDER BY start_ms,id",
        )
        .unwrap();
    let rows = statement
        .query_map([], |row| {
            Ok(Stored {
                scanner: row.get(0)?,
                start: row.get::<_, i64>(1)? as u64,
                end: row.get::<_, i64>(2)? as u64,
                measured: row.get::<_, String>(3)? == "measured",
            })
        })
        .unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

/// Whether `scanner`'s durable frontier is sealed; `None` without one.
pub fn sealed(store: &IntervalStore, scanner: &str) -> Option<bool> {
    store_db(store)
        .query_row(
            "SELECT sealed FROM attribution_frontier WHERE scanner=?1",
            [scanner],
            |row| row.get::<_, i64>(0),
        )
        .ok()
        .map(|sealed| sealed == 1)
}

/// Per-class sums recomputed from the store for the measured intervals
/// wholly inside `[from, to)`, with their count.
pub fn stored(store: &IntervalStore, from: u64, to: u64) -> (u64, Vec<(String, String, f64)>) {
    stored_through(store, from, to, i64::MAX)
}

/// [`stored`] over the intervals committed up to row `last_id` only.
fn stored_through(
    store: &IntervalStore,
    from: u64,
    to: u64,
    last_id: i64,
) -> (u64, Vec<(String, String, f64)>) {
    let db = store_db(store);
    let range = params![from as i64, to as i64, last_id];
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM attribution_intervals
             WHERE status='measured' AND start_ms>=?1 AND end_ms<=?2 AND id<=?3",
            range,
            |row| row.get(0),
        )
        .unwrap();
    let mut statement = db
        .prepare(
            "SELECT c.confidence,c.vendor,SUM(c.cpu_core_seconds)
             FROM attribution_interval_cpu c JOIN attribution_intervals i ON i.id=c.interval_id
             WHERE i.status='measured' AND i.start_ms>=?1 AND i.end_ms<=?2 AND i.id<=?3
             GROUP BY c.confidence,c.vendor ORDER BY c.confidence,c.vendor",
        )
        .unwrap();
    let rows = statement
        .query_map(range, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    (count as u64, rows)
}

/// The ids of the measured intervals wholly inside `[from, to)`, in commit
/// order: each pass commits its one interval in its own transaction.
fn measured_ids(store: &IntervalStore, from: u64, to: u64) -> Vec<i64> {
    let db = store_db(store);
    let mut statement = db
        .prepare(
            "SELECT id FROM attribution_intervals
             WHERE status='measured' AND start_ms>=?1 AND end_ms<=?2 ORDER BY id",
        )
        .unwrap();
    let ids = statement
        .query_map(params![from as i64, to as i64], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    ids
}

/// The summary of a window that ends now, compared with the daemon's own
/// snapshot of the store.
///
/// Cause of a nondeterministic count mismatch (6 stored versus 5 shown under
/// load): the live scanner may commit an in-window interval after the
/// daemon's summary read and before this test's later store read, so the
/// whole later store is not what the daemon read. Its snapshot is the store
/// as of some commit, no older than the `floor` counted before the summary:
/// exactly the first `window.scans` in-window measured intervals in commit
/// order. Every shown value must still equal that snapshot's exact sum.
#[track_caller]
pub fn attribution_now(
    f: &Fixture,
    s: &Sandbox,
    cwd: &Path,
    store: &IntervalStore,
    from: u64,
    to: u64,
) -> AttributionSection {
    let floor = stored(store, from, to).0;
    let section = attribution(f, s, cwd, from, to);
    assert_matches_snapshot(&section, store, floor);
    section
}

#[track_caller]
fn assert_matches_snapshot(section: &AttributionSection, store: &IntervalStore, floor: u64) {
    let window = &section.window;
    let ids = measured_ids(store, window.from_ms, window.to_ms);
    let scans = usize::try_from(window.scans).unwrap();
    assert!(
        floor <= window.scans && scans <= ids.len(),
        "the summary read a store snapshot: floor {floor}, shown {scans}, stored {ids:?}"
    );
    let last = scans.checked_sub(1).map_or(0, |at| ids[at]);
    let snapshot = stored_through(store, window.from_ms, window.to_ms, last);
    assert_matches_rows(section, snapshot);
}

pub fn group(groups: &[arc_ipc::meter::attribution::VendorCpu], vendor: &str) -> f64 {
    groups
        .iter()
        .find(|g| g.vendor == vendor)
        .and_then(|g| g.cpu_core_seconds.value)
        .unwrap_or_else(|| panic!("no {vendor} group: {groups:?}"))
}

pub fn vendors(groups: &[arc_ipc::meter::attribution::VendorCpu]) -> Vec<String> {
    groups.iter().map(|g| g.vendor.clone()).collect()
}

/// Every shown value is the store's sum over exactly the included intervals.
#[track_caller]
pub fn assert_matches_store(section: &AttributionSection, store: &IntervalStore) {
    let window = &section.window;
    assert_matches_rows(section, stored(store, window.from_ms, window.to_ms));
}

#[track_caller]
fn assert_matches_rows(
    section: &AttributionSection,
    (count, rows): (u64, Vec<(String, String, f64)>),
) {
    let window = &section.window;
    assert_eq!(count, window.scans);
    let unattributed = section.unattributed.value.unwrap_or(0.0);
    let mut shown = section.proven.len() + section.estimated.len();
    for (confidence, vendor, seconds) in rows {
        let value = match confidence.as_str() {
            "proven" => group(&section.proven, &vendor),
            "estimated" => group(&section.estimated, &vendor),
            _ => {
                assert_eq!(vendor, "", "unattributed CPU under a vendor");
                shown += 1;
                unattributed
            }
        };
        assert!((value - seconds).abs() < ROUNDING, "{confidence}/{vendor}");
        shown -= 1;
    }
    assert_eq!(shown, 0, "a shown group is absent from the store");
}

/// The ratio is the snapshot's own Unattributed over its own total.
#[track_caller]
pub fn assert_own_ratio(section: &AttributionSection) -> f64 {
    let unattributed = section.unattributed.value.unwrap();
    let total = section
        .proven
        .iter()
        .chain(&section.estimated)
        .map(|g| g.cpu_core_seconds.value.unwrap())
        .sum::<f64>()
        + unattributed;
    let Some(ratio) = section.unattributed_ratio.value else {
        panic!("available ratio: {section:?}");
    };
    assert!(
        (ratio - 100.0 * unattributed / total).abs() < 1e-9,
        "{ratio}"
    );
    assert!(ratio > 0.0 && ratio <= 100.0, "{ratio}");
    ratio
}

/// A role whose identity changed between scans: each identity's first
/// sighting counted nothing although it had already used CPU, and what was
/// counted for it is exactly its CPU growth after that sighting.
///
/// Cause of the cycle-37 nondeterminism (reproduced as respawn-1's
/// `failed` line followed by a second `first`): on a loaded host the writer
/// can miss a pass's 2 s budget for the Proven roots, and that pass fails
/// open, counting nothing. By the scanner's contract a failed pass (or a
/// failed first baseline) discards its baseline, so the next sighting of
/// every identity is again a first sighting. Each stretch between failures
/// is therefore held to the rule above on its own; the incidental failure
/// is checked, not assumed away, and the rule no longer depends on whether
/// the host was fast enough for every pass to commit.
#[track_caller]
pub fn assert_counted_only_after_first_sighting(probe: &Probe, role: &str) {
    let mut stretches: Vec<Vec<&Line>> = vec![Vec::new()];
    for line in &probe.lines {
        match line {
            Line::Failed { .. } | Line::BaselineWriteFailed { .. } => stretches.push(Vec::new()),
            Line::BaselineScanned(_) => (),
            scanned => stretches.last_mut().unwrap().push(scanned),
        }
    }
    stretches.retain(|stretch| !stretch.is_empty());
    assert!(probe.scans >= 1, "{role}: {probe:?}");
    for stretch in stretches {
        let Some(Line::First { cpu_ns: first, .. }) = stretch.first() else {
            panic!("{role}: a stretch does not start with a first sighting: {probe:?}");
        };
        assert!(*first > 0, "{role} had used CPU before its first sighting");
        assert!(
            stretch[1..]
                .iter()
                .all(|line| matches!(line, Line::Counted { .. })),
            "{role}: a later scan of one identity is always counted: {probe:?}"
        );
        let last = stretch
            .iter()
            .rev()
            .find_map(|line| Probe::cpu_ns(line))
            .unwrap();
        let counted: u64 = stretch
            .iter()
            .map(|line| match line {
                Line::Counted { delta_ns, .. } => *delta_ns,
                _ => 0,
            })
            .sum();
        assert_eq!(counted, last - first, "{role}: {probe:?}");
    }
}

/// The ratio of a window that holds every pass since `started_ms`. A window
/// that contains no failed pass shows its own ratio. One that contains an
/// incidental failure (see [`assert_counted_only_after_first_sighting`])
/// shows none, `failed_scan` or `pending_scan`, as Partial, and then the
/// failure must have been reported to `witness`, a fixture connected to the
/// self-observer before the first pass after the baseline: every failed
/// pass is reported to every connected process.
#[track_caller]
pub fn assert_ratio_or_failure(section: &AttributionSection, witness: &Path) {
    if section.unattributed_ratio.value.is_some() {
        assert_own_ratio(section);
        return;
    }
    assert!(
        matches!(
            section.unattributed_ratio.reason.as_deref(),
            Some("failed_scan" | "pending_scan")
        ),
        "{section:?}"
    );
    assert_eq!(section.unattributed.availability, Availability::Partial);
    journey::eventually("the incidental failed pass reached the fixture", || {
        crate::fixture::probe(witness).is_some_and(|probe| {
            probe
                .lines
                .iter()
                .any(|line| matches!(line, Line::Failed { .. } | Line::BaselineWriteFailed { .. }))
        })
    });
}

/// Only aggregates are stored, and a zero-total interval, when one was
/// observed, reads unavailable through the CLI.
pub fn assert_aggregates_only(f: &Fixture, s: &Sandbox, cwd: &Path, store: &IntervalStore) {
    // A zero-total interval, when one was observed, reads unavailable
    // through the CLI. The scanner is itself a current-user process whose CPU
    // grows between its own two reads, so one is not expected on a live host;
    // its absence is reported, not replaced by a synthetic interval.
    let zero: Option<(i64, i64)> = store_db(store)
        .query_row(
            "SELECT start_ms,end_ms FROM attribution_intervals i WHERE status='measured'
               AND NOT EXISTS(SELECT 1 FROM attribution_interval_cpu c
                 WHERE c.interval_id=i.id AND c.cpu_core_seconds>0) LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    match zero {
        Some((from, to)) => {
            let section = attribution(f, s, cwd, from as u64, to as u64);
            assert_eq!(section.unattributed_ratio.value, None, "{section:?}");
            assert!(section.unattributed_ratio.reason.is_some(), "{section:?}");
        }
        None => eprintln!("process_attribution: no zero-total interval was observed"),
    }
    // Only aggregates: the store holds no process identity or command text.
    let columns: Vec<String> = store_db(store)
        .prepare(
            "SELECT name FROM pragma_table_info('attribution_intervals')
             UNION ALL SELECT name FROM pragma_table_info('attribution_interval_cpu')
             UNION ALL SELECT name FROM pragma_table_info('attribution_frontier')",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        columns,
        [
            "id",
            "scanner",
            "seq",
            "start_ms",
            "end_ms",
            "status",
            "skipped_processes",
            "interval_id",
            "confidence",
            "vendor",
            "cpu_core_seconds",
            "scanner",
            "seq",
            "start_ms",
            "failed",
            "low_ms",
            "boot_id",
            "boot_ns",
            "sealed"
        ]
    );
}

/// The Proven CPU a probe counted.
pub fn proven(p: &Probe) -> f64 {
    p.classes
        .iter()
        .filter(|c| c.confidence == "proven")
        .map(|c| c.cpu_core_seconds)
        .sum()
}
