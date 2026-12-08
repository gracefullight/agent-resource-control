//! Observed daemon settlement before any `arcctl` starts. Shared by the
//! `governor` and `policy_adaptive` binaries (both declare `crate::native`).
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

/// Start-up overlap removed here (governor: `ABANDONED` with a null outcome
/// where the CLI printed `SPAWN_FAILED`; in policy_adaptive only the first
/// launch of a rig is exposed to it, and it is not the cause of the slots left
/// `REGISTERED`/`LAUNCHING` mid-scenario, which `policy_adaptive/prepared.rs`
/// names; the hook runs on every Meter pass, but a failing loaded run's
/// timeline showed the writer idle, not backlogged, while those CLIs fell
/// open): "arc-daemon ready." is printed before the daemon's Meter takes its first
/// native sample. The Meter publishes that sample and only then, on the same
/// thread, runs its post-publication hook (`arc_meter::worker`, publish before
/// `run`; `meter_cadence::hook`, installed before the first sample by
/// `crate::meter::start`, so publication 1 always runs it): the job
/// process-tree sampler, then the whole-table native attribution scan. On a
/// saturated host that first pass
/// overlapped the CLI's REGISTER/CLAIM/ENQUEUE round trips, the CLI's fixed
/// 1.8 s fail-open budget expired without a reply, and the CLI fell open
/// (captured arcctl stderr: `TRACKING_UNCERTAIN`, traffic row `ABANDONED`):
/// the daemon then tombstones the still-QUEUED entry as ABANDONED and does not
/// record an outcome (`traffic::lifecycle::fallback`, by design). The product
/// budget stays fixed. The first `ok` snapshot does not end that pass, so the
/// test waits until one of two observed states, each of which exists only once
/// the first hook pass of this daemon process has returned:
/// - a later Meter publication (a larger `sequence`, the publication counter
///   behind the optional `sampled_at_ms`): the Meter thread samples and
///   publishes again only after the hook has returned;
/// - an `attribution_frontier` row of a scanner not in `prior` (the scanner
///   id is random per daemon process): the attribution scan's last durable
///   write, after the job-tree sampler and the scan.
///
/// The second is usually seen as soon as the pass ends; the first covers a pass
/// that wrote nothing, one Meter cadence later. No elapsed time decides; the
/// 60 s watchdog only keeps a real hang diagnosable.
pub fn first_meter_pass(socket: &Path, database: &Path, prior: &BTreeSet<String>) {
    let end = Instant::now() + Duration::from_secs(60);
    let mut first = None;
    loop {
        if let Some(sequence) = meter_sequence(socket) {
            match first {
                None => first = Some(sequence),
                Some(earlier) if sequence > earlier => return,
                Some(_) => {}
            }
        }
        if scanners(database).difference(prior).next().is_some() {
            return;
        }
        assert!(
            Instant::now() < end,
            "watchdog: the daemon's first Meter hook pass did not finish within 60 s \
             (first published sequence: {first:?})"
        );
        // Poll interval between observations, not a wait budget.
        thread::sleep(Duration::from_millis(10));
    }
}

/// The published Meter sequence, or `None` before the first publication.
fn meter_sequence(socket: &Path) -> Option<u64> {
    let request = arc_ipc::meter::snapshot_request("lane-b-settled");
    let mut stream = crate::native::connect(socket);
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    if response.status == "ok" {
        let result = response.result.as_ref().expect("meter snapshot result");
        let snapshot = arc_ipc::meter::decode_snapshot(result).expect("valid meter snapshot");
        return Some(snapshot.sequence);
    }
    assert_eq!(
        response.error.as_ref().map(|error| error.code.as_str()),
        Some(arc_ipc::meter::ERROR_METER_UNAVAILABLE),
        "{response:?}"
    );
    None
}

/// Scanner ids with a durable attribution frontier beside `database`. Read
/// only: a missing, busy or unreadable store is simply not yet observed, and
/// nothing is created. Take it before a daemon (re)start as that start's
/// `prior`; a fresh fixture has none.
pub fn scanners(database: &Path) -> BTreeSet<String> {
    let Some(store) = interval_store(database) else {
        return BTreeSet::new();
    };
    if !store.is_file() {
        return BTreeSet::new();
    }
    match Command::new("/usr/bin/sqlite3")
        .args(["-readonly", "-cmd", ".timeout 1000"])
        .arg(&store)
        .arg("SELECT scanner FROM attribution_frontier;")
        .output()
    {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => BTreeSet::new(),
    }
}

/// `<parent>/.<db>.attribution/intervals.sqlite3`
/// (`arc_storage::attribution::IntervalStore::beside`).
fn interval_store(database: &Path) -> Option<PathBuf> {
    let parent = database.parent()?;
    let name = database.file_name()?.to_str()?;
    Some(
        parent
            .join(format!(".{name}.attribution"))
            .join("intervals.sqlite3"),
    )
}
