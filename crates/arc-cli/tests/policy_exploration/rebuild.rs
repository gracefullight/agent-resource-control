//! POL-009 item 1 through built `arcctl exec -- cargo` against the real
//! sweep daemon: the producing jobs are real tracked builds whose cost the
//! daemon measures; low free space is simulated only by the internal
//! threshold ([`ALWAYS_LOW`]), as in the SWP-023 targets.
use crate::cache_rig::{Rig, ALWAYS_LOW};
use crate::{child_watchdog, coordination, lab};
use serde_json::{json, Value};
use std::{fs, path::Path};

/// The fixture build tool, with the offline load child burning
/// `BURN_MILLIS` of CPU first when set; it creates each directory in
/// `FIXTURE_MAKE` and exits with `EXIT_CODE` (default 0).
fn stub(load: &str) -> String {
    format!(
        "#!/bin/sh
if [ -n \"$BURN_MILLIS\" ]; then '{load}' 0 \"$BURN_MILLIS\" >/dev/null || exit 3; fi
for d in $FIXTURE_MAKE; do
  /bin/mkdir -p \"$d\" && /usr/bin/head -c 65536 /dev/zero > \"$d/blob.$$\"
done
exit ${{EXIT_CODE:-0}}
"
    )
}

/// One tracked build in `dir` creating `make`; returns once its birth is
/// recorded and the job is terminal.
fn produce(rig: &Rig, dir: &Path, make: &str, extra: &[(&str, &Path)], code: i32) {
    let births = rig.births(dir);
    let mut command = rig.build_command(dir, &[make], extra);
    let output = child_watchdog::output(&mut command, "arcctl exec cargo build").unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(dir.join(make).is_dir());
    lab::wait("the build's birth is recorded", &mut || {
        rig.births(dir) > births
    });
}

fn order(rig: &Rig) -> Vec<String> {
    let planned = rig.events("order");
    let last = planned.last().expect("an order event");
    assert_eq!(last["pressure"], json!(true), "{last}");
    last["order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect()
}

fn costs(rig: &Rig) -> Vec<Value> {
    rig.sql(
        "SELECT json_object('kind',job_kind,'samples',sample_count,'cpu',estimate_cpu_millis,
           'wall',estimate_wall_ms,'confidence',confidence_permille,'fallback',fallback_reason)
         FROM policy_rebuild_costs ORDER BY job_kind",
    )
    .lines()
    .map(|l| serde_json::from_str(l).unwrap())
    .collect()
}

fn audits(rig: &Rig) -> Vec<Value> {
    rig.sql(
        "SELECT payload_redacted_json FROM audit_events WHERE event_type='policy.changed'
         AND json_extract(payload_redacted_json,'$.reason')='rebuild_cost_ordered' ORDER BY rowid",
    )
    .lines()
    .map(|l| serde_json::from_str(l).unwrap())
    .collect()
}

/// POL-009 item 1 with the Safety Envelope for rebuild-cost ordering: a
/// light test cache produced by a build that burned 300 ms of CPU and a
/// heavy `target` produced by a build that burned none are both eligible
/// under Disk Pressure; with `learning.enabled` OFF the static SWP-023 order
/// holds (test cache first) and nothing is learned; with it ON each
/// producer's measured cost is learned (one sample each, audited) and the
/// cheaper-to-rebuild `target` is removed first, the costly test cache
/// later; a cache whose producer failed is an anomaly that returns it to
/// its static tier with `fallback_reason`; an unowned cache is never made
/// eligible and keeps every byte. Ordering admits and signals no job.
#[test]
fn pol_009_learned_rebuild_cost_orders_disk_pressure_cleanup_and_never_admits_an_unsafe_candidate()
{
    let _serial = coordination::serial();
    let mut rig = Rig::start();
    let tuning = rig.daemon().fixture.root.join("tuning.json");
    fs::write(&tuning, r#"{"rebuild_cost_min_samples": 1}"#).unwrap();
    rig.lab
        .daemon
        .env
        .push(("ARC_POLICY_TUNING_FILE".into(), tuning.into_os_string()));
    rig.restart();
    rig.daemon()
        .stub("cargo", &stub(env!("CARGO_BIN_EXE_arc-load-fixture")));

    let costly = rig.folder("rb-a").join(".pytest_cache");
    let cheap = rig.folder("rb-b").join("target");
    let failed = rig.folder("rb-c").join("coverage");
    // Unowned: created before any tracked run in its scope.
    let unowned = rig.folder("rb-b").join("dist");
    fs::create_dir_all(&unowned).unwrap();
    fs::write(unowned.join("keep"), b"bytes").unwrap();
    let burn = Path::new("300");
    produce(
        &rig,
        costly.parent().unwrap(),
        ".pytest_cache",
        &[("BURN_MILLIS", burn)],
        0,
    );
    produce(&rig, cheap.parent().unwrap(), "target", &[], 0);
    let one = Path::new("1");
    produce(
        &rig,
        failed.parent().unwrap(),
        "coverage",
        &[("EXIT_CODE", one)],
        1,
    );
    rig.age_days(40);
    rig.set_limits(&format!(r#"{{"disk_pressure_free_bytes": {ALWAYS_LOW}}}"#));

    // learning.enabled OFF: the static order, nothing learned.
    rig.set_switch("learning.enabled", false);
    rig.set_switch("sweeper.scan_only", true);
    assert_eq!(rig.run()["deleted"], json!(0));
    let statics = order(&rig);
    assert_eq!(
        statics,
        ["~/rb-a/.pytest_cache", "~/rb-c/coverage", "~/rb-b/target"],
        "static SWP-023 tiers"
    );
    assert!(costs(&rig).is_empty());
    assert!(audits(&rig).is_empty());

    // ON: each producer's measured cost is learned and orders cleanup.
    rig.set_switch("learning.enabled", true);
    rig.run();
    let learned = costs(&rig);
    assert_eq!(learned.len(), 3, "{learned:?}");
    let by_kind = |kind: &str| learned.iter().find(|c| c["kind"] == kind).unwrap().clone();
    let (light, heavy, anomaly) = (
        by_kind("build_output:.pytest_cache"),
        by_kind("build_output:target"),
        by_kind("build_output:coverage"),
    );
    assert_eq!(
        (&light["samples"], &light["confidence"]),
        (&json!(1), &json!(1000))
    );
    assert!(light["cpu"].as_u64().unwrap() >= 300, "{light}");
    assert!(
        heavy["cpu"].as_u64().unwrap() < light["cpu"].as_u64().unwrap(),
        "{heavy}"
    );
    assert_eq!(
        (&anomaly["samples"], &anomaly["cpu"], &anomaly["fallback"]),
        (&json!(0), &Value::Null, &json!("producer_not_succeeded"))
    );
    assert_eq!(
        order(&rig),
        ["~/rb-b/target", "~/rb-a/.pytest_cache", "~/rb-c/coverage"],
        "higher learned rebuild cost is removed later; the anomaly keeps its tier"
    );
    let rows = audits(&rig);
    let folds: Vec<&Value> = rows
        .iter()
        .filter(|a| {
            a["evidence"]["signature"]
                .as_str()
                .unwrap()
                .starts_with("cache:")
        })
        .collect();
    assert!(folds.len() >= 3, "{rows:?}");
    assert!(rows
        .iter()
        .any(|a| a["evidence"]["rebuild_cost_cpu_millis"] == light["cpu"]
            && a["evidence"]["sample_count"] == 1));

    // The real pass removes in the learned order; the unowned cache stays.
    rig.set_switch("sweeper.scan_only", false);
    assert_eq!(rig.run()["deleted"], json!(3));
    let deleted: Vec<String> = rig.delete_order();
    assert_eq!(deleted.len(), 3, "{deleted:?}");
    assert!(deleted[0].ends_with("/rb-b/target") && deleted[1].ends_with("/rb-a/.pytest_cache"));
    assert!(unowned.join("keep").is_file(), "never made eligible");
    assert!(!order(&rig).iter().any(|p| p.ends_with("/dist")));
}
