//! Version 6 of the interval store widens the CPU child table's vendor
//! vocabulary to the eleven-vendor catalogue without changing any stored row.
use super::*;
use arc_ipc::jobs::usage::Vendor;
use rusqlite::types::Value;

/// The CPU table exactly as version 5 (Codex vocabulary) created it.
const VERSION_FIVE_CPU: &str = "
CREATE TABLE attribution_interval_cpu (
  interval_id INTEGER NOT NULL REFERENCES attribution_intervals(id) ON DELETE CASCADE,
  confidence TEXT NOT NULL CHECK(confidence IN ('proven','estimated','unattributed')),
  vendor TEXT NOT NULL CHECK(
    (confidence='unattributed' AND vendor='') OR
    (confidence='proven' AND vendor IN ('claude-code','cursor','codex','none')) OR
    (confidence='estimated' AND vendor IN ('claude-code','cursor','codex'))),
  cpu_core_seconds REAL NOT NULL CHECK(cpu_core_seconds >= 0),
  PRIMARY KEY(interval_id, confidence, vendor)
) WITHOUT ROWID;";
const REJECTED: [&str; 6] = ["claude", "Kiro", "KIRO", "codex ", "grok", ""];

/// Every row of `table`, with each value's storage class, in key order.
fn rows(path: &Path, table: &str) -> Vec<Vec<Value>> {
    let raw = Connection::open(path).unwrap();
    let mut statement = raw
        .prepare(&format!("SELECT * FROM {table} ORDER BY 1,2,3"))
        .unwrap();
    let columns = statement.column_count();
    let rows = statement
        .query_map([], |row| (0..columns).map(|i| row.get(i)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    rows
}

/// A measured interval with every catalogue vendor Proven (1, 2, ...) and
/// Estimated (0.5, 1.0, ...), plus Proven `none`.
fn catalogue_interval(start: u64, end: u64) -> Interval {
    let each = |scale: f64| {
        Vendor::ALL
            .into_iter()
            .enumerate()
            .map(|(n, v)| (v.as_str().to_owned(), scale * (n as f64 + 1.0)))
            .collect::<Vec<_>>()
    };
    let mut interval = interval(start, end, 0.0, 0.0, 0.25);
    interval.proven = each(1.0);
    interval.proven.push(("none".into(), 0.0));
    interval.estimated = each(0.5);
    interval
}

fn assert_catalogue_read(files: &Files, id: &ScannerId, from: u64, to: u64) {
    let section = files.read(from, to, Some(&live(id, None)));
    for (n, vendor) in Vendor::ALL.into_iter().enumerate() {
        let group = |groups: &[arc_ipc::meter::attribution::VendorCpu]| {
            groups
                .iter()
                .find(|g| g.vendor == vendor.as_str())
                .unwrap_or_else(|| panic!("{vendor:?} missing"))
                .cpu_core_seconds
                .value
        };
        assert_eq!(group(&section.proven), Some(n as f64 + 1.0), "{vendor:?}");
        assert_eq!(group(&section.estimated), Some(0.5 * (n as f64 + 1.0)));
    }
}

#[test]
fn version_five_rows_survive_the_eleven_vendor_upgrade_byte_for_byte() {
    let files = Files::new();
    let id = scanner();
    files.chain(
        &id,
        1,
        &[(T0, T0 + 1), (T0 + 999, T0 + 1_000)],
        (1.0, 0.5, 2.0),
    );
    let mut next = interval(T0 + 999, T0 + 2_000, 0.0, 0.25, 0.125);
    next.proven.push(("codex".into(), 3.0));
    next.estimated.push(("cursor".into(), 0.75));
    files.store.close(&id, 2, 3, &next, T0 + 1_999, T0).unwrap();
    // Restore the version-5 table: its constraints reject the new ids.
    let mut raw = Connection::open(files.store.path()).unwrap();
    let tx = raw.transaction().unwrap();
    tx.execute_batch(&format!(
        "ALTER TABLE attribution_interval_cpu RENAME TO cpu_new;
         {VERSION_FIVE_CPU}
         INSERT INTO attribution_interval_cpu SELECT * FROM cpu_new;
         DROP TABLE cpu_new;
         PRAGMA user_version=5;"
    ))
    .unwrap();
    tx.commit().unwrap();
    assert!(raw
        .execute(
            "INSERT INTO attribution_interval_cpu VALUES(1,'proven','kiro',1.0)",
            []
        )
        .is_err());
    drop(raw);
    let path = files.store.path().to_owned();
    let cpu = rows(&path, "attribution_interval_cpu");
    let intervals = rows(&path, "attribution_intervals");
    // Zero-second groups are never stored: 3 rows, then 4.
    assert_eq!(cpu.len(), 7);
    // A version-5 store still reads, without being upgraded by the read.
    let prior = files.read(T0, T0 + 2_000, Some(&live(&id, None)));
    assert_eq!(count(&files.store, "PRAGMA user_version"), 5);
    assert!(prior.proven.iter().any(|g| g.vendor == "codex"));

    // The first write upgrades and keeps every earlier row exactly.
    files
        .store
        .close(
            &id,
            3,
            4,
            &catalogue_interval(T0 + 1_999, T0 + 3_000),
            T0 + 2_999,
            T0,
        )
        .unwrap();
    assert_eq!(count(&files.store, "PRAGMA user_version"), 6);
    assert_eq!(
        count(
            &files.store,
            "SELECT count(*) FROM sqlite_master WHERE name='attribution_interval_cpu_prior'"
        ),
        0
    );
    let after = rows(&path, "attribution_interval_cpu");
    assert_eq!(&after[..cpu.len()], cpu.as_slice());
    // Proven and Estimated for each vendor, and the Unattributed row.
    assert_eq!(after.len(), cpu.len() + 2 * Vendor::ALL.len() + 1);
    assert_eq!(
        &rows(&path, "attribution_intervals")[..intervals.len()],
        intervals.as_slice()
    );
    assert_catalogue_read(&files, &id, T0 + 1_999, T0 + 3_000);
    let earlier = files.read(T0, T0 + 2_000, Some(&live(&id, None)));
    let values = |groups: &[arc_ipc::meter::attribution::VendorCpu]| {
        groups
            .iter()
            .map(|g| (g.vendor.clone(), g.cpu_core_seconds.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(values(&earlier.proven), values(&prior.proven));
    assert_eq!(values(&earlier.estimated), values(&prior.estimated));
    assert_eq!(earlier.unattributed.value, prior.unattributed.value);
}

#[test]
fn each_catalogue_vendor_is_accepted_and_every_other_id_is_rejected() {
    // A store created at the current version, through the store itself.
    let files = Files::new();
    let id = scanner();
    files.store.begin(&id, 1, T0, T0 + 1, T0).unwrap();
    files
        .store
        .close(&id, 1, 2, &catalogue_interval(T0, T0 + 1_000), T0 + 999, T0)
        .unwrap();
    assert_catalogue_read(&files, &id, T0, T0 + 1_000);

    let raw = Connection::open(files.store.path()).unwrap();
    raw.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    let interval_id: i64 = raw
        .query_row("SELECT id FROM attribution_intervals", [], |r| r.get(0))
        .unwrap();
    raw.execute(
        "INSERT INTO attribution_intervals(scanner,seq,start_ms,end_ms,status)
         VALUES(?1,9,1,2,'measured')",
        [scanner().as_str()],
    )
    .unwrap();
    let fresh = raw.last_insert_rowid();
    assert_ne!(fresh, interval_id);
    let insert = |confidence: &str, vendor: &str| {
        raw.execute(
            "INSERT INTO attribution_interval_cpu VALUES(?1,?2,?3,1.0)",
            rusqlite::params![fresh, confidence, vendor],
        )
    };
    for vendor in Vendor::ALL {
        assert!(insert("proven", vendor.as_str()).is_ok(), "{vendor:?}");
        assert!(insert("estimated", vendor.as_str()).is_ok(), "{vendor:?}");
        assert!(
            insert("unattributed", vendor.as_str()).is_err(),
            "{vendor:?}"
        );
    }
    assert!(insert("proven", "none").is_ok());
    assert!(insert("estimated", "none").is_err());
    assert!(insert("unattributed", "").is_ok());
    for vendor in REJECTED.into_iter().chain(["none "]) {
        for confidence in ["proven", "estimated"] {
            assert!(
                insert(confidence, vendor).is_err(),
                "{confidence} {vendor:?}"
            );
        }
    }
    assert!(insert("unattributed", "claude").is_err());
}
