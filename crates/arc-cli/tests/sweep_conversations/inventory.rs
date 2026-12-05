//! SWP-001 (integration wave): one inventory across every ownership-proven
//! kind. Each resource is born on its own user path against one daemon: a
//! `arcctl launch` descendant that outlives its session (process), `git
//! worktree add` and a `--user-data-dir` browser run through `arcctl exec`
//! (Worktree, browser), and one hook-observed agent turn whose managed
//! `cargo build` writes `target/` (conversation and cache).
use crate::{
    child_watchdog, coordination,
    lab::{claude_transcript, Lab},
    sweep_daemon::SweepDaemon,
};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};

const GIT: &str = "/usr/bin/git";
/// The managed build: writes a rebuildable `target/` in its directory.
const CARGO: &str =
    "#!/bin/sh\n/bin/mkdir -p target && /usr/bin/head -c 65536 /dev/zero > target/blob\nexit 0\n";
/// A browser stub that creates the profile it is pointed at.
const BROWSER: &str = "#!/bin/sh\nfor a; do case \"$a\" in --user-data-dir=*) d=${a#*=};; esac; done\n/bin/mkdir -p \"$d/Default\" && printf cookie-db > \"$d/Default/Cookies\"\nexit 0\n";
/// The agent: leaves a sleeping child in its group, then exits.
const AGENT: &str = "/bin/sleep 300 & echo $! > \"$D/child.tmp\"; /bin/mv \"$D/child.tmp\" \"$D/child.pid\"; exit 0";
/// Past every kind's age rule (40 days on the sweep clock).
const AGED_MS: u64 = 40 * 24 * 60 * 60 * 1000;
const KINDS: [&str; 5] = ["process", "worktree", "browser", "conversation", "cache"];

/// The orphaned child, killed on drop while its identity still names it.
struct Orphan(ProcessIdentity);
impl Drop for Orphan {
    fn drop(&mut self) {
        if probe_live(&self.0) == IdentityStatus::VerifiedMatch {
            // SAFETY: kill has no memory preconditions; identity verified.
            unsafe { libc::kill(self.0.pid as i32, libc::SIGKILL) };
        }
    }
}

fn run(command: &mut Command, label: &str) {
    command.env("GIT_CONFIG_NOSYSTEM", "1");
    let output = child_watchdog::output(command, label).unwrap();
    assert!(output.status.success(), "{label}: {output:?}");
}

fn git(lab: &Lab, dir: &Path, args: &[&str]) {
    let mut command = lab.command(GIT);
    command.args([
        "-c",
        "user.name=ARC",
        "-c",
        "user.email=a@example.invalid",
        "-C",
    ]);
    command.arg(dir).args(args);
    run(&mut command, "git");
}

/// SWP-001 items 1-2: with every kind's deleting switch OFF, the agent
/// resources of all five ownership-proven kinds (a child process, a
/// Worktree, a browser profile, a conversation record and a cache) are
/// listed by one `sweep inventory` read, and none of them is removed.
#[test]
fn swp_001_one_inventory_lists_every_owned_kind_with_the_deleting_switches_off() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare().with_env("ARC_GIT_PATH", GIT);
    let browser = prepared.stub("agent-browser", BROWSER);
    let lab = Lab::with(prepared);
    fs::write(lab.daemon.bin.join("cargo"), CARGO).unwrap();
    for kind in [
        "processes",
        "worktrees",
        "browsers",
        "conversations",
        "cache",
    ] {
        lab.switch(&format!("sweeper.{kind}"), false);
    }

    // Conversation and cache: one hook-observed turn running `cargo build`.
    let session = "7b6a5c4d-3e2f-4a1b-8c9d-0e1f2a3b4c5d";
    let record = lab.transcript(session, claude_transcript(session).as_bytes());
    lab.turn(session, &record);
    assert!(lab.project.join("target/blob").is_file());
    // Worktree: `git worktree add` through `arcctl exec`.
    let repo = lab.home.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&lab, &repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("README.md"), b"fixture\n").unwrap();
    git(&lab, &repo, &["add", "README.md"]);
    git(&lab, &repo, &["commit", "-q", "-m", "init"]);
    let worktree = lab.home.join("wts/agent-wt");
    let mut exec = lab.command(env!("CARGO_BIN_EXE_arcctl"));
    exec.args(["exec", "--", GIT, "-C"]).arg(&repo);
    exec.args(["worktree", "add", "-q", "-b", "agent-wt"])
        .arg(&worktree);
    run(&mut exec, "arcctl exec git worktree add");
    // Browser: a profile its managed run created, from a session that ends.
    let profile = lab.home.join("agent/profile");
    let mut exec = lab.command("/bin/sh");
    let script = r#""$0" "$@"; s=$?; exit $s"#;
    exec.args(["-c", script, env!("CARGO_BIN_EXE_arcctl"), "exec", "--"]);
    exec.arg(&browser)
        .arg(format!("--user-data-dir={}", profile.display()));
    run(&mut exec, "arcctl exec browser");
    // Process: a launch descendant that outlives its closed session.
    let dir = lab.daemon.fixture.root.join("launch");
    fs::create_dir_all(&dir).unwrap();
    let mut launch = lab.command(env!("CARGO_BIN_EXE_arcctl"));
    launch
        .env("D", &dir)
        .args(["launch", "claude", "--", "/bin/sh", "-c", AGENT]);
    // Files, not pipes: the orphan inherits them and must not hold an EOF.
    let err = dir.join("launch.err");
    launch.stdin(Stdio::null()).stdout(Stdio::null());
    launch.stderr(fs::File::create(&err).unwrap());
    // SAFETY: setsid is async-signal-safe and touches only this child.
    unsafe {
        launch.pre_exec(|| match libc::setsid() {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        })
    };
    let mut launcher = launch.spawn().unwrap();
    let status = child_watchdog::wait_child(&mut launcher, "arcctl launch").unwrap();
    assert!(status.success(), "{}", fs::read_to_string(&err).unwrap());
    let pid: u32 = fs::read_to_string(dir.join("child.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let orphan = Orphan(ProcessIdentity::capture(pid).unwrap());
    crate::lab::until("every kind's birth and the session close", || {
        let births = lab.query(&format!(
            "SELECT sweep_kind AS k FROM resource_births UNION SELECT sweep_kind FROM resource_births_gc
             UNION SELECT 'closed' FROM audit_events WHERE event_type='session.closed'
             AND entity_id=(SELECT session_key FROM resource_births WHERE pid={pid})"
        ));
        let seen: BTreeSet<&str> = births.iter().filter_map(|r| r["k"].as_str()).collect();
        (KINDS.iter().all(|k| seen.contains(k)) && seen.contains("closed")).then_some(())
    });

    fs::write(
        lab.daemon.fixture.root.join("clock-shift"),
        AGED_MS.to_string(),
    )
    .unwrap();
    for kind in KINDS {
        lab.ok(&["sweep", "scan", "--kind", kind, "--json"]);
    }
    let inventory = lab.daemon.json(&["sweep", "inventory"]);
    let entries = inventory["entries"].as_array().unwrap();
    let listed: BTreeSet<&str> = entries.iter().filter_map(|e| e["kind"].as_str()).collect();
    assert!(KINDS.iter().all(|k| listed.contains(k)), "{inventory}");
    let text = lab.ok(&["sweep", "inventory"]);
    for kind in KINDS {
        assert!(text.contains(&format!(" · {kind} · ")), "{kind}: {text}");
    }
    let removed = |e: &&Value| matches!(e["state"].as_str(), Some("DELETING" | "VERIFIED"));
    assert!(!entries.iter().any(|e| removed(&e)), "{inventory}");
    assert!(record.is_file() && lab.project.join("target/blob").is_file());
    assert!(worktree.join(".git").is_file() && profile.join("Default/Cookies").is_file());
    assert_eq!(probe_live(&orphan.0), IdentityStatus::VerifiedMatch);
}
