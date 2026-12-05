//! SWP-026 and SRS 12.14: `arcctl sweep roots list` shows, per registered
//! root, Active/Paused, the last and next scan as UTC times and the figures
//! the daemon derives from its ledger: outstanding candidates, protected
//! candidates with the top reason, and measured reclaimed bytes. Two roots
//! with different figures prove each root is counted on its own.
use crate::{
    coordination,
    lab::{age, age_git, exists, repo, write, Holder, Lab},
    sweep_daemon::SweepDaemon,
};
use serde_json::Value;

/// `YYYY-MM-DD HH:MM UTC` of a millisecond epoch time (as `arcctl` prints).
fn utc(ms: u64) -> String {
    let seconds = ms / 1000;
    let days = (seconds / 86_400) as i64;
    let (hour, minute) = ((seconds % 86_400) / 3600, (seconds % 3600) / 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn root<'a>(list: &'a Value, path: &str) -> &'a Value {
    list["roots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|root| root["path"] == path)
        .unwrap_or_else(|| panic!("no root {path} in {list}"))
}

fn row_of(human: &str, path: &str) -> String {
    human
        .lines()
        .find(|text| text.starts_with(&format!("{path} · ")))
        .unwrap_or_else(|| panic!("no line for {path}: {human}"))
        .to_owned()
}

/// Root A: a stale `target/` deleted (measured reclaim), a 100-day
/// `node_modules/` recorded as a candidate while Delete Unused Dependencies
/// is OFF. Root B: two stale outputs kept because a process works in the
/// repository (`active process`), so no candidate and nothing reclaimed.
#[test]
fn swp026_root_list_reports_each_roots_candidates_protections_and_reclaimed_bytes() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    let home = prepared.home.clone();
    let alpha = repo(
        &home,
        &home.join("work/alpha"),
        "target/\nnode_modules/\n",
        &["src/main.rs"],
    );
    write(&alpha.join("target/debug/big"), 1 << 20);
    write(&alpha.join("node_modules/pkg/index.js"), 2048);
    age(&home.join("work"), 100);
    age_git(&alpha, 100);
    let bravo = repo(
        &home,
        &home.join("other/bravo"),
        "target/\ndist/\n",
        &["src/lib.rs"],
    );
    write(&bravo.join("target/debug/app"), 4096);
    write(&bravo.join("dist/bundle.js"), 1024);
    age(&home.join("other"), 40);
    age_git(&bravo, 40);
    let lab = Lab::from(prepared);
    // The holder runs before registration, so no pass can see root B without it.
    let _holder = Holder::cwd(&bravo, &lab.daemon.home);
    lab.register(&lab.work);
    lab.register(&lab.other);
    lab.run();

    let work = lab.work.to_str().unwrap();
    let other = lab.other.to_str().unwrap();
    let list = lab.daemon.json(&["sweep", "roots", "list"]);
    let a = root(&list, work);
    let reclaimed = lab.entry("alpha/target").unwrap()["reclaimed_bytes"]
        .as_u64()
        .unwrap();
    assert!(reclaimed >= 1 << 20, "{a}");
    assert_eq!(a["candidate_count"], 1, "{a}");
    assert_eq!(a["reclaimed_bytes"], reclaimed, "{a}");
    assert!(a.get("protected_count").is_none(), "zero is omitted: {a}");
    assert!(a.get("top_protection_reason").is_none(), "{a}");
    let b = root(&list, other);
    assert_eq!(b["protected_count"], 2, "{b}");
    assert_eq!(b["top_protection_reason"], "active process", "{b}");
    assert!(b.get("candidate_count").is_none(), "zero is omitted: {b}");
    assert!(b.get("reclaimed_bytes").is_none(), "{b}");
    assert!(exists(&bravo.join("target/debug/app")) && exists(&bravo.join("dist/bundle.js")));
    assert!(!exists(&alpha.join("target")) && exists(&alpha.join("node_modules/pkg/index.js")));

    // The text shows each root's own line with UTC scan times, never raw ms.
    let line = |root: &Value, tail: &str| {
        format!(
            "{} · Active · last scan {} · next scan {} · {tail}",
            root["path"].as_str().unwrap(),
            utc(root["last_scan_at_ms"].as_u64().unwrap()),
            utc(root["next_scan_at_ms"].as_u64().unwrap()),
        )
    };
    let human = lab.ok(&["sweep", "roots", "list"]);
    let row = |path: &str| row_of(&human, path);
    assert_eq!(
        row(work),
        line(
            a,
            &format!("Candidates 1 · Protected 0 · Reclaimed {reclaimed} bytes")
        ),
        "{human}"
    );
    assert_eq!(
        row(other),
        line(
            b,
            "Candidates 0 · Protected 2 (top reason: active process) · Reclaimed 0 bytes"
        ),
        "{human}"
    );
    assert!(!human.contains(" ms"), "{human}");

    // A paused root keeps its figures and says Paused.
    lab.daemon.json(&["sweep", "roots", "pause", other]);
    let human = lab.ok(&["sweep", "roots", "list"]);
    let paused = row_of(&human, other);
    assert!(
        paused.starts_with(&format!("{other} · Paused · last scan "))
            && paused.ends_with(
                "Candidates 0 · Protected 2 (top reason: active process) · Reclaimed 0 bytes"
            ),
        "{human}"
    );
}
