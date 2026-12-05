use super::*;
use arc_ipc::meter::trend::TrendRange;

const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 86_400_000;
const END: u64 = 1_800_000_000_000;

fn migrated() -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    crate::migration::migrate(&mut db, crate::migration::MIGRATIONS).unwrap();
    db
}

fn seed(db: &Connection, granularity: &str, start: u64, cpu: Option<f64>, rss: Option<u64>) {
    db.execute(
        "INSERT INTO resource_rollups(granularity,bucket_start_ms,cpu_core_seconds,peak_rss_bytes,
         disk_write_bytes,job_count) VALUES(?1,?2,?3,?4,NULL,3)",
        (granularity, start as i64, cpu, rss.map(|v| v as i64)),
    )
    .unwrap();
}

/// Week reads only `day` rows inside the window; an empty bucket and a
/// stored NULL value are `null`, never 0.
#[test]
fn week_reads_day_rows_of_its_window_and_keeps_gaps_null() {
    let db = migrated();
    let query = TrendQuery {
        range: TrendRange::Week,
        end_ms: END,
    };
    let (start, end) = query.window().unwrap();
    seed(&db, "day", start, Some(1.5), Some(4096));
    seed(&db, "day", start + 2 * DAY_MS, None, Some(8192));
    // Outside the window or another granularity: never read.
    seed(&db, "day", start - DAY_MS, Some(9.0), Some(1));
    seed(&db, "day", end, Some(9.0), Some(1));
    seed(&db, "hour", start + DAY_MS, Some(9.0), Some(1));
    let trend = read(&db, &query).unwrap();
    assert_eq!(trend.buckets.len(), 7);
    let first = &trend.buckets[0];
    assert_eq!(
        (first.start_ms, first.cpu_core_seconds, first.peak_rss_bytes),
        (start, Some(1.5), Some(4096))
    );
    assert_eq!((first.disk_write_bytes, first.job_count), (None, Some(3)));
    assert_eq!(trend.buckets[1].job_count, None);
    assert_eq!(trend.buckets[1].cpu_core_seconds, None);
    assert_eq!(trend.buckets[2].cpu_core_seconds, None);
    assert_eq!(trend.buckets[2].peak_rss_bytes, Some(8192));
    let filled = trend.buckets.iter().filter(|b| b.job_count.is_some());
    assert_eq!(filled.count(), 2);
}

#[test]
fn every_range_reads_its_own_granularity() {
    let db = migrated();
    for range in TrendRange::ALL {
        let query = TrendQuery { range, end_ms: END };
        let (start, _) = query.window().unwrap();
        seed(&db, range.granularity().as_str(), start, Some(2.0), None);
        let trend = read(&db, &query).unwrap();
        assert_eq!(trend.buckets.len() as u64, range.bucket_count());
        assert_eq!(trend.buckets[0].cpu_core_seconds, Some(2.0), "{range:?}");
        let _ = db.execute("DELETE FROM resource_rollups", []);
    }
}

#[test]
fn buckets_are_preserved_across_rollup_passes() {
    let mut db = migrated();
    let day = END / DAY_MS * DAY_MS;
    let boundary = day + 2 * MINUTE_MS;
    db.execute_batch(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at) VALUES
         ('shared','BUILD','LOCAL','OBSERVE','COMPLETED',0),
         ('rolled','BUILD','LOCAL','OBSERVE','COMPLETED',0),
         ('recent','BUILD','LOCAL','OBSERVE','COMPLETED',0)",
    )
    .unwrap();
    db.execute(
        "INSERT INTO resource_samples(timestamp_ns,job_id,process_identity,cpu_time_ns,
             rss_bytes,disk_write_bytes,attribution_confidence) VALUES
         (?1,'shared','p','1000000000',700,100,'A'),
         (?1,'rolled','p',NULL,900,NULL,'A'),
         (?2,'shared','p','2000000000',950,400,'A'),
         (?2,'recent','p','2000000000',850,500,'A'),
         (?3,'shared','p','4000000000',1000,500,'A'),
         (?3,'recent','p','1000000000',300,400,'A')",
        params![
            sample_bound(boundary - 1_000),
            sample_bound(boundary + 1_000),
            sample_bound(boundary + 2_000)
        ],
    )
    .unwrap();
    let query = TrendQuery {
        range: TrendRange::Week,
        end_ms: day + DAY_MS,
    };
    let raw = read(&db, &query).unwrap();
    assert_eq!(
        raw.buckets[6],
        TrendBucket {
            start_ms: day,
            cpu_core_seconds: Some(3.0),
            peak_rss_bytes: Some(1800),
            disk_write_bytes: Some(400),
            job_count: Some(3),
        }
    );
    let rollup_at = boundary + crate::rollup::RAW_RETENTION_MS;
    assert_eq!(
        crate::rollup::roll_up(&mut db, rollup_at)
            .unwrap()
            .raw_rolled_up,
        2
    );
    assert_eq!(read(&db, &query).unwrap(), raw);
    assert_eq!(
        crate::rollup::roll_up(&mut db, rollup_at + MINUTE_MS)
            .unwrap()
            .raw_rolled_up,
        4
    );
    assert_eq!(read(&db, &query).unwrap(), raw);
}

#[test]
fn a_partial_sweep_contributes_to_the_live_peak() {
    let db = migrated();
    let query = TrendQuery {
        range: TrendRange::Hour,
        end_ms: END,
    };
    let (_, end) = query.window().unwrap();
    let last = end - MINUTE_MS;
    let ts = sample_bound(last + 1_000);
    db.execute(
        "INSERT INTO resource_rollup_pending_sweeps(ts,rss) VALUES(?1,300)",
        [&ts],
    )
    .unwrap();
    db.execute(
        "INSERT INTO resource_samples(timestamp_ns,rss_bytes,attribution_confidence)
         VALUES(?1,NULL,'A'),(?2,200,'A'),(?3,900,'A')",
        params![ts, sample_bound(last + 2_000), sample_bound(end)],
    )
    .unwrap();

    let trend = read(&db, &query).unwrap();
    assert_eq!(
        trend.buckets.last().unwrap(),
        &TrendBucket {
            start_ms: last,
            cpu_core_seconds: None,
            peak_rss_bytes: Some(300),
            disk_write_bytes: None,
            job_count: Some(0),
        }
    );
    assert_eq!(trend.buckets[58].job_count, None);
}
