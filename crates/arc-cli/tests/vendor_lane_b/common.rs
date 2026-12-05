//! Lane B's shared steps over the contract harness: consent and dry run,
//! the verbatim Undo, the Guard redirect under a held Build permit, the
//! duplicate delivery, the vendor host step, switch-OFF, fail-open,
//! attribution without raw ids, health and launch.
use crate::vendor_lane_support::{assert_unchanged, eventually, json, snapshot, Lane, Ran};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Output,
};

/// The text before the managed command in every Guard denial.
pub const REDIRECT: &str = "Run exactly this command instead, unchanged: ";

/// `arcctl` on the fixture PATH, so a printed `arcctl ...` line runs verbatim.
pub fn link_arcctl(lane: &Lane) {
    let link = lane.daemon.fixture.root.join("bin/arcctl");
    if !link.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_arcctl"), link).unwrap();
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// `--dry-run` prints the notice and writes nothing; the install prints
/// the notice before its first write. Returns the notice's Undo command.
pub fn install_with_consent(lane: &Lane, args: &[&str], files: &[PathBuf]) -> String {
    let before = snapshot(files);
    let mut dry = args.to_vec();
    dry.push("--dry-run");
    let output = lane.arcctl_ok(&dry);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("Nothing has been written yet"), "{stderr}");
    assert!(stderr.contains("Dry run: nothing was written."), "{stderr}");
    assert_eq!(snapshot(files), before, "the dry run wrote nothing");
    let output = lane.arcctl_ok(args);
    let stderr = text(&output.stderr);
    let notice = stderr.find("Nothing has been written yet").expect("notice");
    let installed = stderr.find("Installed the ARC hook").expect("result line");
    assert!(
        notice < installed,
        "the notice precedes the write: {stderr}"
    );
    assert_ne!(snapshot(files), before, "the install wrote");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("Undo: "))
        .expect("an Undo line")
        .to_owned()
}

/// Run a printed command verbatim in the vendor shell; it must succeed.
pub fn run_verbatim(lane: &Lane, command: &str) {
    link_arcctl(lane);
    let output = lane
        .daemon
        .output(&mut lane.shell(&lane.project, command), "printed command");
    assert!(output.status.success(), "{command}: {output:?}");
}

/// The managed command a Guard denial names, verbatim.
pub fn managed_from(reason: &str) -> String {
    let (_, managed) = reason
        .trim_end()
        .rsplit_once(REDIRECT)
        .unwrap_or_else(|| panic!("no managed command: {reason}"));
    assert!(managed.contains(" -- cargo build"), "{managed}");
    managed.to_owned()
}

/// The managed command waits on a held Build permit, then starts exactly
/// once with the direct run's argv, cwd, environment, streams and status.
pub fn runs_once_under_the_held_permit(lane: &Lane, managed: &str, expected: &Ran) {
    let starts = lane.stub.count();
    let holder = lane.hold_build_permit();
    let mut run = lane.spawn(&lane.project, managed, &[]);
    eventually("the managed build is queued behind the holder", || {
        lane.queued() == 1
    });
    assert_eq!(lane.stub.count(), starts, "the managed build waits");
    holder.release();
    let status = run.wait("managed build");
    assert_eq!(lane.stub.count(), starts + 1, "exactly one start");
    let ran = lane.stub.last(run.stdout(), run.stderr(), status.code());
    assert!(assert_unchanged(ran, expected), "it waited in the queue");
}

/// The managed command a repeated delivery named runs as a duplicate:
/// ARC never suppresses the command, and no second job is recorded.
pub fn duplicate_joins_the_same_job(lane: &Lane, again: &str) {
    let (jobs, starts) = (lane.jobs(), lane.stub.count());
    let mut run = lane.spawn(&lane.project, again, &[]);
    assert_eq!(run.wait("duplicate delivery").code(), Some(7));
    assert_eq!(lane.stub.count(), starts + 1);
    assert_eq!(lane.jobs(), jobs, "the duplicate joins the existing job");
}

/// The installed hook with `event` on stdin and `extra` environment.
pub fn hook_with(lane: &Lane, command: &str, event: &[u8], extra: &[(&str, &Path)]) -> Output {
    let input = lane.scratch("event.json");
    fs::write(&input, event).unwrap();
    let mut shell = lane.shell(
        &lane.project,
        &format!("exec <'{}'\n{command}", input.display()),
    );
    for (name, value) in extra {
        shell.env(name, value);
    }
    lane.daemon.output(&mut shell, "installed hook")
}

/// The vendor's own step around its installed hook, as its documentation
/// describes it: deliver `event`, then, unless `blocks` reads the reply as
/// the documented block, run the call's `tool_input.command` once in the
/// vendor shell. Returns the hook's reply and the tool's output, if it ran.
pub fn vendor_host(
    lane: &Lane,
    hook: &str,
    event: &Value,
    extra: &[(&str, &Path)],
    blocks: fn(&Output) -> bool,
) -> (Output, Option<Output>) {
    let reply = hook_with(lane, hook, &json(event), extra);
    if blocks(&reply) {
        return (reply, None);
    }
    let tool = event["tool_input"]["command"].as_str().unwrap();
    let ran = lane
        .daemon
        .output(&mut lane.shell(&lane.project, tool), "vendor tool");
    (reply, Some(ran))
}

/// The host's tool run of `cargo build` is the direct run, unchanged, and
/// the stub started exactly once more.
fn ran_unchanged(lane: &Lane, ran: Option<Output>, starts: usize, expected: &Ran) {
    let ran = ran.expect("the call passed through and its tool ran");
    assert_eq!(lane.stub.count(), starts + 1, "exactly one start");
    assert_eq!(
        &lane.stub.last(ran.stdout, ran.stderr, ran.status.code()),
        expected
    );
}

/// With the vendor's switch OFF, `deliver` passes the call through: no
/// hook output, exit 0, the tool runs once unchanged and no job is
/// recorded; then the switch is restored.
pub fn switch_off_passes_through(
    lane: &Lane,
    vendor: &str,
    expected: &Ran,
    deliver: impl Fn() -> (Output, Option<Output>),
) {
    let (jobs, starts) = (lane.jobs(), lane.stub.count());
    lane.arcctl_ok(&["plugins", "disable", vendor]);
    let (reply, ran) = deliver();
    assert!(reply.status.success(), "{reply:?}");
    assert!(reply.stdout.is_empty(), "{reply:?}");
    ran_unchanged(lane, ran, starts, expected);
    assert_eq!(lane.jobs(), jobs, "ARC records nothing");
    lane.arcctl_ok(&["plugins", "enable", vendor]);
}

/// With no daemon at the socket, `deliver` fails open the same way.
pub fn fails_open(
    lane: &Lane,
    expected: &Ran,
    deliver: impl Fn(&Path) -> (Output, Option<Output>),
) {
    let starts = lane.stub.count();
    let missing = lane.scratch("no-daemon.sock");
    let (reply, ran) = deliver(&missing);
    assert!(reply.status.success(), "{reply:?}");
    assert!(reply.stdout.is_empty(), "{reply:?}");
    ran_unchanged(lane, ran, starts, expected);
}

/// Neither raw id is in the daemon's database files, and `count` jobs are
/// attributed to `vendor` with a session digest.
pub fn attributed_without_raw_ids(lane: &Lane, vendor: &str, count: usize, raw: &[&str]) {
    let attributed = format!(
        "SELECT count(*) FROM jobs WHERE vendor_ext='{vendor}' AND session_key IS NOT NULL"
    );
    assert_eq!(lane.sqlite(&attributed), count.to_string());
    let database = &lane.daemon.fixture.database;
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut path = database.as_os_str().to_os_string();
        path.push(suffix);
        let Ok(bytes) = fs::read(PathBuf::from(path)) else {
            continue;
        };
        for id in raw {
            assert!(
                !bytes.windows(id.len()).any(|w| w == id.as_bytes()),
                "raw id {id} stored in {}{suffix}",
                database.display()
            );
        }
    }
}

/// `arcctl plugins health --json` passes for `vendor`.
pub fn health_passes(lane: &Lane, vendor: &str) {
    let output = lane.arcctl(&["plugins", "health", "--json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let entry = report["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["vendor"] == vendor)
        .unwrap_or_else(|| panic!("{report}"));
    assert_eq!(entry["health"]["state"], "pass", "{entry}");
    assert!(entry["probe_job_id"].is_string(), "{entry}");
}

/// `arcctl launch <vendor> -- <program> ...` runs the fixture agent once
/// with its argv, cwd and exit status, recorded under the vendor.
pub fn launch_runs_the_agent_under_arc(lane: &Lane, vendor: &str, program: &str) {
    let record = lane.scratch("agent-record");
    let agent = lane.daemon.fixture.root.join("bin").join(program);
    fs::write(
        &agent,
        format!(
            "#!/bin/sh\nprintf '%s|' \"$@\" >> '{0}'\npwd >> '{0}'\nprintf 'agent-out\\n'\nexit 3\n",
            record.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    let jobs = lane.jobs();
    let output = lane.arcctl(&["launch", vendor, "--", program, "--task", "two words"]);
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert_eq!(text(&output.stdout), "agent-out\n");
    let project = fs::canonicalize(&lane.project).unwrap();
    assert_eq!(
        fs::read_to_string(&record).unwrap(),
        format!("--task|two words|{}\n", project.display())
    );
    assert_eq!(lane.jobs(), jobs + 1, "one launch job");
    let stored = lane.sqlite(
        "SELECT COALESCE(vendor_codex,vendor,vendor_ext) FROM jobs ORDER BY rowid DESC LIMIT 1",
    );
    assert_eq!(stored, vendor);
}
