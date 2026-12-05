//! Existing negotiated usage-query seam for the vendor lane.
#[test]
fn seam_vendor_query_preserves_range_and_legacy_grouping() {
    use arc_ipc::meter::usage::{Bucket, GroupBy, GroupByV2, UsageQueryV2};

    let query = UsageQueryV2 {
        by: GroupByV2::Vendor,
        from_ms: 100,
        to_ms: 200,
        bucket: Bucket::Hour,
    };
    assert!(query.is_valid());
    let legacy = query.v1().expect("vendor grouping exists in v1");
    assert_eq!(legacy.by, GroupBy::Vendor);
    assert_eq!((legacy.from_ms, legacy.to_ms), (100, 200));
    let mut invalid = query;
    invalid.to_ms = invalid.from_ms;
    assert!(!invalid.is_valid());
}

use super::{hook, journey, recompute, runtime, stage, summary, Fixture, Sandbox, Vendor};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn codex_command(f: &Fixture, s: &Sandbox, project: &Path) -> String {
    let output = runtime::child_watchdog::output(
        s.arcctl(f, project)
            .args(["hooks", "install", "codex", "--scope", "user"]),
        "install Codex hook",
    )
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    let settings: Value =
        serde_json::from_slice(&std::fs::read(s.home.join(".codex/hooks.json")).unwrap()).unwrap();
    let installed = settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    let mut event: Value = serde_json::from_str(include_str!(
        "../../../arc-cli/tests/fixtures/agent_hooks/codex-pre-tool-use.json"
    ))
    .unwrap();
    event["cwd"] = json!(project);
    event["tool_input"]["command"] = json!("cargo build");
    event["tool_input"]["workdir"] = json!(project);
    let output = journey::output_with_input(
        &mut s.shell(f, project, installed),
        &serde_json::to_vec(&event).unwrap(),
        "installed Codex hook",
    );
    assert!(output.status.success(), "{output:?}");
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        response["hookSpecificOutput"]["permissionDecision"],
        "allow"
    );
    let mut updated = response["hookSpecificOutput"]["updatedInput"].clone();
    let command = updated["command"].as_str().unwrap().to_owned();
    updated["command"] = event["tool_input"]["command"].clone();
    assert_eq!(updated, event["tool_input"]);
    assert!(command.contains(" --arc-vendor codex "), "{command}");
    command
}

fn sampled_run(
    f: &Fixture,
    s: &Sandbox,
    project: &Path,
    command: &str,
    vendor: &str,
    marker: &Path,
) {
    let mut shell = s.shell(f, project, command);
    shell
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_MARKER", marker);
    let mut run = stage::Run::start(&mut shell, &f.root, &format!("vendor-{vendor}"));
    let db = journey::database(f);
    run.until("recorded sampled vendor resource values", || {
        db.query_row(
            "SELECT count(*) FROM jobs j JOIN job_meter_summaries m ON m.job_id=j.id
             WHERE COALESCE(j.vendor_codex,j.vendor)=?1 AND m.relation='canonical_root'
               AND json_extract(m.process_tree_json,'$.memory_peak_bytes.value') IS NOT NULL
               AND json_extract(m.process_tree_json,'$.disk_write_bytes.value') IS NOT NULL",
            [vendor],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    });
    run.input(b"input\n");
    assert_eq!(run.finish(vendor).status.code(), Some(17));
}

/// Run a managed command to exit with `input\n` on its standard input.
fn managed_run(command: &mut std::process::Command, root: &Path, name: &str) -> stage::Finished {
    let mut run = stage::Run::start(command, root, name);
    run.assert_stdin_cloexec();
    run.input(b"input\n");
    run.finish(name)
}

#[derive(Debug)]
struct Expected {
    jobs: u64,
    eligible: u64,
    cpu: Option<f64>,
    peak: Option<i64>,
    writes: Option<i64>,
}

fn expected(db: &Connection, vendor: &str, from: u64, to: u64) -> Expected {
    db.query_row(
        "SELECT count(*), count(CASE WHEN COALESCE(m.relation,'unverified')!='included_in_root' THEN 1 END),
         SUM(CASE WHEN m.relation='canonical_root' THEN COALESCE(
           CASE WHEN json_extract(m.process_tree_json,'$.cpu_core_seconds.basis')='tree_samples'
             THEN json_extract(m.process_tree_json,'$.cpu_core_seconds.value') END,
           CASE WHEN m.report_json IS NOT NULL THEN json_extract(m.report_json,'$.cpu_core_seconds.total') END) END),
         MAX(CASE WHEN m.relation='canonical_root' THEN json_extract(m.process_tree_json,'$.memory_peak_bytes.value') END),
         SUM(CASE WHEN m.relation='canonical_root' THEN json_extract(m.process_tree_json,'$.disk_write_bytes.value') END)
         FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id
         LEFT JOIN job_meter_summaries m ON m.job_id=j.id
         WHERE COALESCE(j.vendor_codex,j.vendor,'none')=?1 AND j.job_class NOT IN ('REMOTE_CI','REMOTE_EXEC')
           AND l.registered_at_ms>=?2 AND l.registered_at_ms<?3",
        rusqlite::params![vendor, from as i64, to as i64], |r| Ok(Expected {
            jobs: r.get::<_, i64>(0)? as u64, eligible: r.get::<_, i64>(1)? as u64,
            cpu: r.get(2)?, peak: r.get(3)?, writes: r.get(4)?,
        }),
    ).unwrap()
}

/// Installed hooks and offline tools exercise the actual daemon's negotiated
/// vendor summary; SQL independently recomputes each recorded contribution.
#[test]
fn dec_010_item_2_vendor_cost() {
    let _serial = super::support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    let project = s.project("vendor-resources");
    s.stub("cargo");
    s.stub("gh");
    std::fs::write(
        s.home.join("gh/hosts.yml"),
        "github.com:\n  user: fixture\n",
    )
    .unwrap();
    std::fs::write(
        project.join(".git/config"),
        "[remote \"origin\"]\n url = https://github.com/example/app.git\n",
    )
    .unwrap();
    let marker = f.root.join("vendor-starts");
    let mut daemon = f.spawn_isolated("");
    let claude = Vendor::Claude.install(&f, &s, &project);
    let claude_event = hook::claude_event(&project, "cargo build");
    let claude_command = Vendor::Claude.returned_command(&f, &s, &project, &claude, &claude_event);
    let cursor = Vendor::Cursor.install(&f, &s, &project);
    let cursor_command =
        Vendor::Cursor.returned_command(&f, &s, &project, &cursor, &Vendor::Cursor.recorded());
    let codex_command = codex_command(&f, &s, &project);
    for (vendor, command) in [
        ("claude-code", &claude_command),
        ("cursor", &cursor_command),
        ("codex", &codex_command),
    ] {
        sampled_run(&f, &s, &project, command, vendor, &marker);
    }
    assert_eq!(journey::starts(&marker), 3);

    // Run a distinct hook event inside an explicitly managed outer shell.
    // Both jobs are recorded; the inner report is included in the root.
    let mut nested_event = claude_event.clone();
    nested_event["tool_use_id"] = json!("nested-vendor-resource-control");
    let nested_command = Vendor::Claude.returned_command(&f, &s, &project, &claude, &nested_event);
    let mut nested = s.arcctl(&f, &project);
    nested.args(["exec", "--", "/bin/sh", "-c", &nested_command]);
    nested
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_MARKER", &marker);
    // Both managed runs are owned by a descendant-aware run: a timeout or
    // unwind kills the separately grouped managed child as well.
    let output = managed_run(&mut nested, &f.root, "nested-vendor");
    assert_eq!(output.status.code(), Some(17), "nested vendor command");
    assert_eq!(journey::starts(&marker), 4);
    let mut remote = s.arcctl(&f, &project);
    remote.args(["exec", "--", "gh", "workflow", "run", "build.yml"]);
    remote
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_MARKER", &marker);
    let output = managed_run(&mut remote, &f.root, "remote-vendor");
    assert_eq!(output.status.code(), Some(17), "remote control");
    assert_eq!(
        journey::starts(&marker),
        5,
        "the tool must run exactly once"
    );
    let child: Value =
        serde_json::from_slice(output.stdout.strip_prefix(b"input\n").unwrap()).unwrap();
    assert_eq!(
        child["args"],
        json!([b"workflow".to_vec(), b"run".to_vec(), b"build.yml".to_vec()])
    );
    let db = journey::database(&f);
    let remote: i64 = db
        .query_row(
            "SELECT count(*) FROM jobs WHERE job_class='REMOTE_CI'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(remote, 1, "the gh control must be recorded as remote CI");
    recompute::settle(&db);
    let nested: i64 = db.query_row("SELECT count(*) FROM jobs j JOIN job_meter_summaries m ON m.job_id=j.id WHERE j.vendor='claude-code' AND m.relation='included_in_root'", [], |r| r.get(0)).unwrap();
    assert_eq!(nested, 1, "nested job must really be included in a root");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let range = (now - 86_400_000, now + 1);
    let printed = summary(&f, &s, &project, "vendor", range, "day");
    let groups = printed["groups"].as_array().unwrap();
    for vendor in ["claude-code", "codex", "cursor", "none"] {
        let expected = expected(&db, vendor, range.0, range.1);
        let matching: Vec<_> = groups.iter().filter(|g| g["vendor"] == vendor).collect();
        assert!(!matching.is_empty(), "{vendor}: {printed}");
        let locals: Vec<_> = matching.iter().map(|g| &g["local"]).collect();
        let sum_count = |key: &str| {
            locals
                .iter()
                .map(|l| l[key]["eligible_jobs"].as_u64().unwrap())
                .sum::<u64>()
        };
        let sum_float = |key: &str| {
            locals
                .iter()
                .filter_map(|l| l[key]["value"].as_f64())
                .reduce(|a, b| a + b)
        };
        let sum_int = |key: &str| {
            locals
                .iter()
                .filter_map(|l| l[key]["value"].as_i64())
                .reduce(|a, b| a + b)
        };
        let peak = locals
            .iter()
            .filter_map(|l| l["memory_peak_bytes"]["value"].as_i64())
            .max();
        assert_eq!(
            locals
                .iter()
                .map(|l| l["job.count"]["total"].as_u64().unwrap())
                .sum::<u64>(),
            expected.jobs,
            "{vendor}"
        );
        assert_eq!(sum_count("cpu_core_seconds"), expected.eligible, "{vendor}");
        recompute::same(vendor, sum_float("cpu_core_seconds"), expected.cpu);
        assert_eq!(peak, expected.peak, "{vendor}");
        assert_eq!(sum_int("disk_write_bytes"), expected.writes, "{vendor}");
        if vendor != "none" {
            assert!(
                expected.cpu.is_some_and(|value| value > 0.0)
                    && expected.peak.is_some_and(|value| value > 0)
                    && expected.writes.is_some_and(|value| value > 0),
                "{vendor}: {expected:?}"
            );
        }
        if vendor == "claude-code" {
            assert_eq!((expected.jobs, expected.eligible), (2, 1));
        }
        if vendor == "none" {
            assert_eq!(
                matching
                    .iter()
                    .map(|g| g["remote"]["job.count"]["total"].as_u64().unwrap())
                    .sum::<u64>(),
                1
            );
            assert!(matching
                .iter()
                .all(|g| g["remote"]["cpu_core_seconds"]["value"] == Value::Null));
        }
    }
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}
