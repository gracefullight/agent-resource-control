//! The vendor lane extends this registered real-daemon router test module.
use super::{daemon_bridge_support::RealDaemon, meter_router::Router, serialization};
use serde_json::json;

#[path = "../../../../../crates/arc-daemon/tests/support/child_watchdog.rs"]
mod watchdog;
// Identity-checked descendant cleanup shared with the daemon journey fixtures.
#[allow(dead_code)] // Only the identity-checked tree cleanup is used here.
#[path = "../../../../../crates/arc-daemon/tests/traffic_cli/process_cleanup.rs"]
mod process_cleanup;

/// A fixture-owned wrapper whose managed child may run in its own process
/// group. On timeout or unwind the wrapper's whole descendant tree is killed,
/// each process only after its current identity matches, before `Owned`
/// kills and reaps what remains of the wrapper's group.
struct Tree(watchdog::Owned);

impl Tree {
    fn spawn(command: &mut std::process::Command) -> Self {
        Self(watchdog::Owned::spawn(command).unwrap())
    }

    fn wait(&mut self, label: &str) -> std::process::ExitStatus {
        drop(self.0.child.stdin.take());
        let pid = self.0.child.id();
        self.0
            .wait_for_with_cleanup(label, watchdog::WATCHDOG, || cleanup_tree(pid))
            .unwrap()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        drop(self.0.child.stdin.take());
        if matches!(self.0.child.try_wait(), Ok(None)) {
            cleanup_tree(self.0.child.id());
        }
    }
}

fn cleanup_tree(pid: u32) {
    match process_cleanup::capture(pid) {
        Ok(Some(wrapper)) => {
            let errors = process_cleanup::kill_tree(&wrapper, 0);
            if !errors.is_empty() {
                eprintln!("vendor fixture cleanup: {}", errors.join("; "));
            }
        }
        Ok(None) => {}
        Err(error) => eprintln!("vendor fixture cleanup: {error}"),
    }
}

#[test]
fn seam_vendor_real_daemon_registered_router_health() {
    let _serial = serialization::serial();
    let mut case = RealDaemon::isolated("phase1-vendor-seam");
    let router = Router::new(case.bridge.clone());
    let health = router.call("daemon_health", json!({})).unwrap();
    assert_eq!(health["data"]["daemon"], "running");
    assert_eq!(health["data"]["protocol_version"], 1);
    case.stop("phase1-vendor-seam");
}

// This exercises the registered Tauri handler against the same kind of
// installed-hook observations as the daemon acceptance test. The SQLite
// query is independent of both the storage aggregator and the projection.
#[test]
fn registered_vendor_resources_reconcile_installed_hooks_remote_and_nested_jobs() {
    use serde_json::Value;
    use std::{
        fs,
        io::Write,
        os::unix::fs::symlink,
        path::Path,
        process::{Command, Stdio},
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };
    let _serial = serialization::serial();
    // Each vendor job below is held until its job-tree sample is stored.
    let mut case = RealDaemon::isolated_fastest_active("phase1-vendor-hooks");
    let root = &case.fixture.root;
    let project = root.join("project");
    let bin = root.join("bin");
    for directory in ["objects/info", "objects/pack", "refs/heads", "refs/tags"] {
        fs::create_dir_all(project.join(".git").join(directory)).unwrap();
    }
    fs::create_dir_all(root.join("gh")).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::write(project.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(
        project.join(".git/config"),
        "[remote \"origin\"]\n url = https://github.com/example/app.git\n",
    )
    .unwrap();
    fs::write(root.join("gh/hosts.yml"), "github.com:\n  user: fixture\n").unwrap();
    // Deterministic Git inputs: no system file and an empty global one, so
    // the classifier reads only the project's origin (as the daemon Sandbox).
    fs::create_dir_all(root.join("xdg")).unwrap();
    fs::write(root.join("gitconfig-global"), "").unwrap();
    for name in ["cargo", "gh"] {
        symlink(case.fixture.binary("arc-exec-fixture"), bin.join(name)).unwrap();
    }
    let marker = root.join("vendor-starts");
    let configure = |program: &Path| {
        let mut command = Command::new(program);
        case.isolate(&mut command);
        case.profile_command(&mut command);
        command
            .current_dir(&project)
            .env("PATH", &bin)
            .env("GH_CONFIG_DIR", root.join("gh"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", root.join("gitconfig-global"))
            .env("XDG_CONFIG_HOME", root.join("xdg"))
            .env("ARC_FIXTURE_MODE", "echo")
            .env("ARC_FIXTURE_MARKER", &marker);
        command
    };
    let read_sql = |sql: &str| -> Value {
        let mut command = configure(Path::new("/usr/bin/sqlite3"));
        command
            .args(["-readonly", "-json", "-cmd", ".timeout 5000"])
            .arg(&case.fixture.database)
            .arg(sql);
        let output = watchdog::output(&mut command, "vendor SQLite verification").unwrap();
        assert!(output.status.success(), "{output:?}");
        if output.stdout.is_empty() {
            json!([])
        } else {
            serde_json::from_slice(&output.stdout).unwrap()
        }
    };
    let with_input =
        |mut command: Command, input: &[u8], label: &str| -> (std::process::ExitStatus, Vec<u8>) {
            let stdout = root.join(format!("{label}.out"));
            let stderr = root.join(format!("{label}.err"));
            command
                .stdin(Stdio::piped())
                .stdout(fs::File::create(&stdout).unwrap())
                .stderr(fs::File::create(&stderr).unwrap());
            let mut owner = Tree::spawn(&mut command);
            owner
                .0
                .child
                .stdin
                .take()
                .unwrap()
                .write_all(input)
                .unwrap();
            let status = owner.wait(label);
            (status, fs::read(stdout).unwrap())
        };

    let mut commands = Vec::new();
    for (adapter, settings_path, fixture) in [
        ("claude", ".claude/settings.json", include_str!("../../../../../crates/arc-cli/tests/fixtures/agent_hooks/claude-recorded-2.1.327-cargo-build.json")),
        ("codex", ".codex/hooks.json", include_str!("../../../../../crates/arc-cli/tests/fixtures/agent_hooks/codex-pre-tool-use.json")),
        ("cursor", ".cursor/hooks.json", include_str!("../../../../../crates/arc-cli/tests/fixtures/agent_hooks/cursor/recorded/preToolUse-cargo-build-rewrite.json")),
    ] {
        let mut install = configure(&case.fixture.binary("arcctl"));
        install.args(["hooks", "install", adapter, "--scope", "user"]);
        let output = watchdog::output(&mut install, "install vendor hook").unwrap();
        assert!(output.status.success(), "{adapter}: {output:?}");
        let settings: Value = serde_json::from_slice(&fs::read(root.join(settings_path)).unwrap()).unwrap();
        let installed = if adapter == "cursor" { &settings["hooks"]["preToolUse"][0]["command"] }
            else { &settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"] };
        let mut event: Value = serde_json::from_str(fixture).unwrap();
        event["cwd"] = json!(project);
        event["tool_input"]["command"] = json!("cargo build");
        if adapter == "codex" { event["tool_input"]["workdir"] = json!(project); }
        let mut hook = configure(Path::new("/bin/sh"));
        hook.args(["-c", installed.as_str().unwrap()]);
        let (status, bytes) = with_input(hook, &serde_json::to_vec(&event).unwrap(), &format!("hook-{adapter}"));
        assert!(status.success(), "{adapter}");
        let reply: Value = serde_json::from_slice(&bytes).unwrap();
        let command = if adapter == "cursor" { &reply["updated_input"]["command"] }
            else { &reply["hookSpecificOutput"]["updatedInput"]["command"] };
        let command = command.as_str().unwrap().to_owned();
        let vendor = if adapter == "claude" { "claude-code" } else { adapter };
        assert!(command.contains(&format!(" --arc-vendor {vendor} ")), "{command}");
        let mut shell = configure(Path::new("/bin/sh"));
        shell.args(["-c", &command]).stdin(Stdio::piped())
            .stdout(fs::File::create(root.join(format!("run-{adapter}.out"))).unwrap())
            .stderr(fs::File::create(root.join(format!("run-{adapter}.err"))).unwrap());
        let mut owner = Tree::spawn(&mut shell);
        use std::os::fd::AsRawFd;
        let flags = unsafe { libc::fcntl(owner.0.child.stdin.as_ref().unwrap().as_raw_fd(), libc::F_GETFD) };
        assert!(flags & libc::FD_CLOEXEC != 0);
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let sql = format!("SELECT count(*) AS n FROM jobs j JOIN job_meter_summaries m ON m.job_id=j.id WHERE COALESCE(j.vendor_codex,j.vendor)='{vendor}' AND m.relation='canonical_root' AND json_extract(m.process_tree_json,'$.memory_peak_bytes.value') IS NOT NULL AND json_extract(m.process_tree_json,'$.disk_write_bytes.value') IS NOT NULL");
            if read_sql(&sql)[0]["n"] == 1 { break; }
            assert!(owner.0.child.try_wait().unwrap().is_none(), "{vendor} exited before sampling");
            assert!(Instant::now() < deadline, "{vendor} sample watchdog");
            std::thread::sleep(Duration::from_millis(50));
        }
        owner.0.child.stdin.take().unwrap().write_all(b"input\n").unwrap();
        assert_eq!(owner.wait("sampled vendor job").code(), Some(17));
        commands.push((adapter, event, installed.as_str().unwrap().to_owned()));
    }

    // A different Claude hook event runs inside a managed shell root.
    let (_, mut nested_event, installed) = commands.remove(0);
    nested_event["tool_use_id"] = json!("desktop-nested-vendor-control");
    let mut hook = configure(Path::new("/bin/sh"));
    hook.args(["-c", &installed]);
    let (status, bytes) = with_input(
        hook,
        &serde_json::to_vec(&nested_event).unwrap(),
        "nested-hook",
    );
    assert!(status.success());
    let nested: Value = serde_json::from_slice(&bytes).unwrap();
    let nested = nested["hookSpecificOutput"]["updatedInput"]["command"]
        .as_str()
        .unwrap();
    let mut outer = configure(&case.fixture.binary("arcctl"));
    outer.args(["exec", "--", "/bin/sh", "-c", nested]);
    assert_eq!(
        with_input(outer, b"input\n", "nested-job").0.code(),
        Some(17)
    );
    let mut remote = configure(&case.fixture.binary("arcctl"));
    remote.args(["exec", "--", "gh", "workflow", "run", "build.yml"]);
    assert_eq!(
        with_input(remote, b"input\n", "remote-job").0.code(),
        Some(17)
    );
    assert_eq!(fs::read_to_string(&marker).unwrap().lines().count(), 5);
    // The remote control is classified as remote CI, not merely unknown.
    let classes = read_sql(
        "SELECT count(*) AS jobs, count(CASE WHEN job_class='REMOTE_CI' THEN 1 END) AS remote FROM jobs",
    );
    assert_eq!(
        classes,
        json!([{"jobs":6,"remote":1}]),
        "remote control classification"
    );

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let unsettled = read_sql("SELECT count(*) AS n FROM job_meter_summaries m WHERE m.process_tree_json IS NOT NULL AND (json_extract(m.process_tree_json,'$.terminal')=0 OR (m.report_json IS NOT NULL AND json_extract(m.process_tree_json,'$.waited_cpu_core_seconds.basis')!='waited_rusage'))");
        if unsettled[0]["n"] == 0 {
            break;
        }
        assert!(Instant::now() < deadline, "terminal tree watchdog");
        std::thread::sleep(Duration::from_millis(50));
    }
    let nested = read_sql("SELECT count(*) AS n FROM jobs j JOIN job_meter_summaries m ON m.job_id=j.id WHERE j.vendor='claude-code' AND m.relation='included_in_root'");
    assert_eq!(nested[0]["n"], 1);
    let latest = read_sql("SELECT max(registered_at_ms) AS ms FROM job_lifecycle")[0]["ms"]
        .as_u64()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
        <= u128::from(latest)
    {
        assert!(Instant::now() < deadline, "vendor range clock watchdog");
        std::thread::yield_now();
    }
    let router = Router::new(case.bridge.clone());
    let reply = router.call("meter_vendor_resources", json!({})).unwrap();
    let data = &reply["data"];
    assert_eq!(data["remote_jobs"], 1);
    assert_eq!(data["active_sessions"]["availability"], "unavailable");
    let (from, to) = (
        data["from_ms"].as_u64().unwrap(),
        data["to_ms"].as_u64().unwrap(),
    );
    let sql = format!("SELECT COALESCE(j.vendor_codex,j.vendor,'none') AS vendor, count(*) AS jobs, count(CASE WHEN COALESCE(m.relation,'unverified')!='included_in_root' THEN 1 END) AS eligible, SUM(CASE WHEN m.relation='canonical_root' THEN COALESCE(CASE WHEN json_extract(m.process_tree_json,'$.cpu_core_seconds.basis')='tree_samples' THEN json_extract(m.process_tree_json,'$.cpu_core_seconds.value') END, CASE WHEN m.report_json IS NOT NULL THEN json_extract(m.report_json,'$.cpu_core_seconds.total') END) END) AS cpu, MAX(CASE WHEN m.relation='canonical_root' THEN json_extract(m.process_tree_json,'$.memory_peak_bytes.value') END) AS peak, SUM(CASE WHEN m.relation='canonical_root' THEN json_extract(m.process_tree_json,'$.disk_write_bytes.value') END) AS writes FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id LEFT JOIN job_meter_summaries m ON m.job_id=j.id WHERE j.job_class NOT IN ('REMOTE_CI','REMOTE_EXEC') AND l.registered_at_ms>={from} AND l.registered_at_ms<{to} GROUP BY 1 ORDER BY 1");
    let expected = read_sql(&sql);
    let groups = data["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 4);
    let expected = expected.as_array().unwrap();
    assert_eq!(expected.len(), groups.len());
    for row in expected {
        let group = groups
            .iter()
            .find(|g| g["vendor"] == row["vendor"])
            .unwrap();
        assert_eq!(group["jobs"], row["jobs"]);
        assert_eq!(group["cpu_core_seconds"]["eligible_jobs"], row["eligible"]);
        if row["vendor"] == "claude-code" {
            assert_eq!(row["jobs"], 2);
            assert_eq!(row["eligible"], 1);
        }
        if row["vendor"] != "none" {
            assert!(row["cpu"].as_f64().is_some_and(|value| value > 0.0));
            assert!(row["peak"].as_i64().is_some_and(|value| value > 0));
            assert!(row["writes"].as_i64().is_some_and(|value| value > 0));
        }
        for (metric, sql_key) in [
            ("cpu_core_seconds", "cpu"),
            ("memory_peak_bytes", "peak"),
            ("disk_write_bytes", "writes"),
        ] {
            let actual = group[metric]["value"].as_f64();
            let expected = row[sql_key].as_f64();
            match (actual, expected) {
                (None, None) => (),
                (Some(a), Some(b)) => assert!(
                    (a - b).abs() <= 1e-9 * b.abs().max(1.0),
                    "{metric}: {a} vs {b}"
                ),
                other => panic!("{metric}: {other:?}"),
            }
        }
    }
    case.stop("phase1-vendor-hooks");
}
