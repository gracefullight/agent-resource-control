//! Small shared preparation seams. Process ownership stays in Case/Run/OwnedChild.
use super::{sha, write, Case};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    time::{Duration, Instant},
};

/// One observer entry, then an unmodified exec into the installed native tool.
/// This belongs only to fixture PATH, never the production caller environment.
pub fn observer(directory: &Path, name: &str, real: &Path) -> Value {
    assert!(matches!(name, "go" | "swift" | "cmake" | "ctest" | "cargo"));
    fs::create_dir_all(directory).unwrap();
    let path = directory.join(name);
    let quoted = format!("'{}'", real.to_str().unwrap().replace('\'', "'\\''"));
    write(
        &path,
        format!(
            r##"#!/bin/sh
printf '%s %s %s\n' {name} "$$" "$PPID" >> "$TBS_PROJECT/launches" || exit 125
if [ -n "${{TBS_PREDECESSOR:-}}" ]; then
  case "$TBS_PREDECESSOR" in *[!0123456789abcdef]*|'') exit 125;; esac
  [ "${{#TBS_PREDECESSOR}}" -eq 32 ] || exit 125
  state=$(/usr/bin/sqlite3 -readonly -cmd '.timeout 2000' -cmd ".parameter set :id \"'$TBS_PREDECESSOR'\"" "$ARC_DB_PATH" 'SELECT state FROM permits WHERE job_id=:id;') || exit 125
  [ "$state" = RELEASED ] || exit 125
  printf '%s\n' "$state" > "$TBS_PROJECT/release-witness" || exit 125
fi
exec {quoted} "$@"
"##
        ),
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    json!({"name":name,"real":real,"observerSha256":sha(&path),"nativeSha256":sha(real)})
}

/// Prove a fixture cache is owned and writable before any native execution.
pub fn writable_cache(directory: &Path) {
    fs::create_dir_all(directory).unwrap();
    let probe = directory.join(".arc-cache-probe");
    fs::write(&probe, b"offline fixture cache").unwrap();
    assert_eq!(fs::read(&probe).unwrap(), b"offline fixture cache");
    fs::remove_file(probe).unwrap();
}
/// Observed daemon readiness before a scenario spawns its first CLI.
///
/// Cause (registered_go_ordered_pairs, registered_go_execution_semantics,
/// registered_cmake_ordered_pairs): after "arc-daemon ready." the Meter takes
/// its first native sample, publishes it, and then on the same thread runs its
/// post-publication hook (`arc_meter::worker::run`, `meter_cadence::bind`): the
/// job process-tree sampler, then the whole-table native attribution scan. That
/// first pass overlapped the CLI's REGISTER/CLAIM/ENQUEUE round trips inside
/// their fixed 1.8 s fail-open budget, so on a saturated host the tool started
/// untracked. The first `ok` snapshot does not end the pass: it is published
/// before the hook runs. The wait therefore lasts until one of two observed
/// states, each of which exists only once that first hook pass has finished:
/// - a later Meter publication (a larger `sequence`, the publication counter
///   behind `sampled_at_ms`, which may be absent): the Meter thread publishes
///   again only after the hook has returned;
/// - any `attribution_frontier` row in this fixture's fresh interval store: the
///   attribution scan's last durable write (its baseline, or its recorded
///   failure), after the job-tree sampler and the scan; only in-memory
///   bookkeeping follows it.
///
/// The second is usually seen as soon as the pass ends; the first covers a pass
/// that wrote nothing, one idle cadence later. No elapsed time decides; the
/// 60 s watchdog only keeps a real hang diagnosable.
///
/// Cause of the 15 s per-scenario wait (runner check 2026-12-07T16:35Z, both
/// binaries' ordered pairs about 17 s apart): the daemon installed this hook
/// after its Meter thread had started, so when the first native sample won
/// that race publication 1 ran no hook, the first hook pass came with
/// publication 2 one idle cadence later, and both signals appeared only then
/// (probe: frontier at 15.1 s after ready). The later-sequence signal was then
/// also early, seen as that pass began. Fixed in product: `lifecycle.rs` now
/// passes the hook to `MeterWorker::start_hooked` before the first sample
/// (probe: frontier 40 ms after publication 1). Each wait leaves one
/// `phase=settled ... signal=` record (`super::timing::settled`).
pub fn settled<T>(case: Case<T>) -> Case<T> {
    let start = Instant::now();
    let end = start + Duration::from_secs(60);
    let name = case
        .artifacts
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let done = |signal| super::timing::settled(name.as_deref().unwrap_or("?"), signal, start);
    let mut first = None;
    loop {
        if let Some(sequence) = meter_sequence(&case.fixture.socket) {
            match first {
                None => first = Some(sequence),
                Some(earlier) if sequence > earlier => {
                    done("sequence");
                    return case;
                }
                Some(_) => {}
            }
        }
        if attribution_pass_recorded(&case.fixture.database) {
            done("frontier");
            return case;
        }
        assert!(
            Instant::now() < end,
            "watchdog: the daemon's first Meter hook pass did not finish within 60 s \
             (first published sequence: {first:?})"
        );
        super::pause_between_observations();
    }
}

/// The published Meter sequence, or `None` before the first publication.
fn meter_sequence(socket: &Path) -> Option<u64> {
    let request = arc_ipc::meter::snapshot_request("native-tools-settled");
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

/// Read-only: the store is `<parent>/.<db>.attribution/intervals.sqlite3`
/// (`arc_storage::attribution::IntervalStore::beside`). A missing or busy store
/// is simply not yet observed; nothing is created.
fn attribution_pass_recorded(database: &Path) -> bool {
    let (Some(parent), Some(name)) = (
        database.parent(),
        database.file_name().and_then(|name| name.to_str()),
    ) else {
        return false;
    };
    let store = parent
        .join(format!(".{name}.attribution"))
        .join("intervals.sqlite3");
    rusqlite::Connection::open_with_flags(&store, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM attribution_frontier)",
                [],
                |row| row.get::<_, bool>(0),
            )
        })
        .unwrap_or(false)
}
