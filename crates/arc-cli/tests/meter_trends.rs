//! Phase 4 Lane C (task-2c): the Meter trend read (MTR-011) through built
//! `arcctl` and a real daemon over recent samples and retained rollups.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use policy_daemon::{Mode, PolicyDaemon};
use serde_json::{json, Value};

const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * 60 * MINUTE_MS;
const RANGES: [(&str, &str, u64, u64); 4] = [
    ("hour", "minute", MINUTE_MS, 60),
    ("day", "hour", 60 * MINUTE_MS, 24),
    ("week", "day", DAY_MS, 7),
    ("month", "day", DAY_MS, 30),
];

/// Contract seam: `arcctl meter trend` answers every range with its frozen
/// UTC-aligned window (Hour = 60 minute, Day = 24 hour, Week = 7 day and
/// Month = 30 day buckets) over seeded day rollups.
#[test]
fn seam_trend_read_answers_the_frozen_windows_over_seeded_rollups() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let now = now_ms();
    let today = now - now % DAY_MS;
    for (days_ago, cpu) in [(1u64, 2.5f64), (3, 4.0)] {
        daemon.execute(&format!(
            "INSERT INTO resource_rollups(granularity,bucket_start_ms,cpu_core_seconds,
             peak_rss_bytes,disk_write_bytes,job_count) VALUES('day',{},{cpu},1048576,4096,2)",
            today - days_ago * DAY_MS
        ));
    }
    assert_eq!(
        daemon.rows("SELECT count(*) AS n FROM resource_rollups")[0]["n"],
        2
    );
    let end = now.to_string();
    for (range, granularity, width, count) in RANGES {
        let reply: Value = daemon.json(&["meter", "trend", "--range", range, "--end-ms", &end]);
        let stop = now.div_ceil(width) * width;
        assert_eq!(reply["granularity"], granularity, "{reply}");
        assert_eq!(reply["bucket_ms"], width);
        assert_eq!(reply["end_ms"], stop);
        assert_eq!(reply["start_ms"], stop - count * width);
        let starts: Vec<u64> = reply["buckets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["start_ms"].as_u64().unwrap())
            .collect();
        let expected: Vec<u64> = (0..count).map(|i| stop - (count - i) * width).collect();
        assert_eq!(starts, expected, "{range}");
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// MTR-011 item 1: `arcctl meter trend --json` reads each range from its own
/// rollup granularity inside the frozen window. Seeded rows at the first
/// and last bucket carry their stored values; a row just before the window,
/// at its end, or of another granularity is never read; every other bucket
/// is `null` ("no data"), never 0, and a stored NULL value stays `null`.
/// The text form prints the same gaps as `no data`.
#[test]
fn mtr_011_arcctl_trend_reads_seeded_rollups_for_every_range_with_null_gaps() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let end = now_ms();
    for (range, granularity, width, count) in RANGES {
        // Week and Month share the day rows; seed each range's own marks.
        daemon.execute("DELETE FROM resource_rollups");
        let stop = end.div_ceil(width) * width;
        let start = stop - count * width;
        let other = if granularity == "minute" {
            "hour"
        } else {
            "minute"
        };
        daemon.execute(&format!(
            "INSERT INTO resource_rollups(granularity,bucket_start_ms,cpu_core_seconds,
               peak_rss_bytes,disk_write_bytes,job_count) VALUES
             ('{granularity}',{start},2.5,1048576,4096,2),
             ('{granularity}',{last},NULL,2097152,NULL,1),
             ('{granularity}',{before},9.0,9,9,9),
             ('{granularity}',{stop},9.0,9,9,9),
             ('{other}',{second},9.0,9,9,9)",
            last = stop - width,
            before = start - width,
            second = start + width,
        ));
        let reply = daemon.json(&[
            "meter",
            "trend",
            "--range",
            range,
            "--end-ms",
            &end.to_string(),
        ]);
        assert_eq!(reply["granularity"], granularity, "{reply}");
        assert_eq!(
            (reply["start_ms"].as_u64(), reply["end_ms"].as_u64()),
            (Some(start), Some(stop))
        );
        let buckets = reply["buckets"].as_array().unwrap();
        assert_eq!(buckets.len() as u64, count, "{range}");
        assert_eq!(
            buckets[0],
            json!({"start_ms": start, "cpu_core_seconds": 2.5, "peak_rss_bytes": 1048576,
                   "disk_write_bytes": 4096, "job_count": 2}),
            "{range}"
        );
        assert_eq!(
            buckets[count as usize - 1],
            json!({"start_ms": stop - width, "cpu_core_seconds": null,
                   "peak_rss_bytes": 2097152, "disk_write_bytes": null, "job_count": 1}),
            "{range}"
        );
        for gap in &buckets[1..count as usize - 1] {
            for field in [
                "cpu_core_seconds",
                "peak_rss_bytes",
                "disk_write_bytes",
                "job_count",
            ] {
                assert!(gap[field].is_null(), "{range}: {gap}");
            }
        }
        let text = daemon.arcctl(&[
            "meter",
            "trend",
            "--range",
            range,
            "--end-ms",
            &end.to_string(),
        ]);
        assert!(text.status.success(), "{text:?}");
        let text = String::from_utf8(text.stdout).unwrap();
        assert_eq!(text.lines().count() as u64, count + 1, "{text}");
        assert_eq!(text.matches("no data").count() as u64, count - 2, "{text}");
        assert!(
            text.contains("jobs 1  cpu_core_seconds unknown  peak_rss_bytes 2097152"),
            "{text}"
        );
    }
}

fn seed_recent_sweeps(daemon: &PolicyDaemon, at: u64) {
    let first = (at + 1_000) * 1_000_000;
    let second = (at + 2_000) * 1_000_000;
    daemon.execute(&format!(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at) VALUES
         ('trend-a','BUILD','LOCAL','OBSERVE','COMPLETED',0),
         ('trend-b','BUILD','LOCAL','OBSERVE','COMPLETED',0);
         INSERT INTO resource_samples(timestamp_ns,job_id,process_identity,cpu_time_ns,
             rss_bytes,disk_write_bytes,attribution_confidence) VALUES
         ('{first}','trend-a','root','3000000000',400,1,'A'),
         ('{first}','trend-a','child','0',100,NULL,'C'),
         ('{first}','trend-b','other','1000',400,90,'A'),
         ('{first}',NULL,NULL,NULL,500,NULL,'A'),
         ('{second}','trend-a','root','4000000000',1000,31,'A'),
         ('{second}','trend-a','child','2000000000',40,NULL,'C'),
         ('{second}','trend-b','other','900',40,80,'A')",
    ));
}

#[test]
fn mtr_011_arcctl_trend_aggregates_recent_samples_for_every_range() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let end = now_ms();
    let at = end / MINUTE_MS * MINUTE_MS - 2 * MINUTE_MS;
    seed_recent_sweeps(&daemon, at);
    assert_eq!(
        daemon.rows("SELECT count(*) AS n FROM resource_rollups")[0]["n"],
        0
    );

    let end = end.to_string();
    for (range, _, width, count) in RANGES {
        let reply = daemon.json(&["meter", "trend", "--range", range, "--end-ms", &end]);
        let buckets = reply["buckets"].as_array().unwrap();
        let observed: Vec<&Value> = buckets
            .iter()
            .filter(|bucket| !bucket["job_count"].is_null())
            .collect();
        assert_eq!(buckets.len() as u64, count, "{range}");
        let expected = json!({"start_ms": at / width * width, "cpu_core_seconds": 3.0,
                              "peak_rss_bytes": 1400, "disk_write_bytes": 30, "job_count": 2});
        assert_eq!(observed, [&expected], "{range}: {reply}");
    }
}

#[test]
fn mtr_011_arcctl_trend_combines_rolled_and_raw_buckets() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let end = now_ms();
    let mixed = end / DAY_MS * DAY_MS - DAY_MS;
    let older = mixed - 3 * DAY_MS;
    seed_recent_sweeps(&daemon, mixed);
    daemon.execute(&format!(
        "INSERT INTO resource_rollups(granularity,bucket_start_ms,cpu_core_seconds,
             peak_rss_bytes,disk_write_bytes,job_count,job_count_completeness) VALUES
         ('day',{mixed},5.0,2000,100,2,'complete'),
         ('day',{older},NULL,NULL,10,1,'unknown');
         INSERT INTO resource_rollup_jobs(granularity,bucket_start_ms,job_id) VALUES
         ('day',{mixed},'trend-a'),('day',{mixed},'rolled-only')",
    ));

    let reply = daemon.json(&[
        "meter",
        "trend",
        "--range",
        "week",
        "--end-ms",
        &end.to_string(),
    ]);
    let observed: Vec<&Value> = reply["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|bucket| !bucket["job_count"].is_null())
        .collect();
    let rolled = json!({"start_ms": older, "cpu_core_seconds": null, "peak_rss_bytes": null,
                        "disk_write_bytes": 10, "job_count": 1});
    let combined = json!({"start_ms": mixed, "cpu_core_seconds": 8.0, "peak_rss_bytes": 2000,
                          "disk_write_bytes": 130, "job_count": 3});
    assert_eq!(observed, [&rolled, &combined], "{reply}");
}
