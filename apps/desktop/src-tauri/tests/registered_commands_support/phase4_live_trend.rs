//! Recent process-tree samples reach the registered Hour and Day charts.
use super::{
    sweep_daemon::{call, wait_for, SweepDaemon},
    *,
};
use arc_ipc::meter::trend::{TrendQuery, TrendRange, TrendResult};
use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    process::{Command, Stdio},
};

fn arcctl_command(daemon: &SweepDaemon) -> Command {
    let binary = daemon.fixture.binary("arcctl");
    assert!(
        binary.is_file(),
        "missing {}: use the same CARGO_TARGET_DIR and profile for arcctl",
        binary.display()
    );
    let home = daemon.fixture.root.join("home");
    let mut path = daemon.bin.clone().into_os_string();
    path.push(":/usr/bin:/bin");
    let mut command = Command::new(binary);
    command
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("PATH", path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
        .current_dir(home);
    instrumentation::forward(&mut command);
    command
}

/// Closing the wrapper's input gives `cat` EOF. On unwind, let the wrapper
/// reap its child before the shared owner falls back to termination.
struct SamplingJob(native::OwnedChild);

impl Drop for SamplingJob {
    fn drop(&mut self) {
        if self.0.stdin.is_none() {
            return;
        }
        if let Err(error) = self.0.wait_with_output() {
            eprintln!("sampling job cleanup: {error}");
        }
    }
}

#[test]
fn phase4_meter_trend_shows_live_samples_through_registered_command() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare()
        .with_env("ARC_METER_IDLE_10S", "1")
        .with_env("ARC_METER_ACTIVE_1S", "1")
        .start();
    let app = App::new(daemon.bridge());
    let stderr = daemon.fixture.root.join("job.stderr");
    let mut job = SamplingJob(native::OwnedChild::new(
        arcctl_command(&daemon)
            .args(["exec", "--", "/bin/cat"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap(),
    ));

    let db =
        Connection::open_with_flags(&daemon.fixture.database, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    db.busy_timeout(Duration::from_secs(60)).unwrap();
    let mut samples = db
        .prepare(
            "SELECT CAST(s.timestamp_ns AS INTEGER) / 1000000, s.rss_bytes
             FROM resource_samples s JOIN job_lifecycle l ON l.job_id = s.job_id
             WHERE l.observer_pid = ?1 AND s.attribution_confidence = 'A'
             ORDER BY s.timestamp_ns, s.id LIMIT 2",
        )
        .unwrap();
    // Two committed samples establish RSS, one distinct job and one counter
    // interval. The test clock follows the sample even across UTC boundaries.
    let [(first_ms, first_rss), (second_ms, _)]: [(i64, i64); 2] =
        wait_for("two committed samples of the managed cat process", || {
            if let Some(status) = job.0.try_wait().unwrap() {
                panic!(
                    "sampling job exited before release ({status}): {}",
                    fs::read_to_string(&stderr).unwrap()
                );
            }
            let rows: Vec<(i64, i64)> = samples
                .query_map([job.0.id()], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            rows.try_into().ok()
        });
    let first_ms = u64::try_from(first_ms).unwrap();
    let first_rss = u64::try_from(first_rss).unwrap();
    let second_ms = u64::try_from(second_ms).unwrap();
    assert!(first_rss > 0, "the live process has resident memory");
    let rollups: i64 = db
        .query_row("SELECT count(*) FROM resource_rollups", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(rollups, 0, "recent samples have not been rolled up");

    for range in [TrendRange::Hour, TrendRange::Day] {
        let query = TrendQuery {
            range,
            end_ms: second_ms + 1,
        };
        let trend: TrendResult = call(&app, "meter_trend", json!({ "query": query }));
        let width = range.bucket_ms();
        let start_ms = first_ms / width * width;
        let bucket = trend
            .buckets
            .iter()
            .find(|b| b.start_ms == start_ms)
            .unwrap();
        assert_eq!(bucket.job_count, Some(1), "{range:?}: {bucket:?}");
        assert!(
            bucket.peak_rss_bytes.is_some_and(|rss| rss >= first_rss),
            "{range:?}: {bucket:?}"
        );
        assert!(bucket.cpu_core_seconds.is_some(), "{range:?}: {bucket:?}");
        assert!(bucket.disk_write_bytes.is_some(), "{range:?}: {bucket:?}");
    }

    let output = job.0.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "sampling job {}: {}",
        output.status,
        fs::read_to_string(&stderr).unwrap()
    );
}
