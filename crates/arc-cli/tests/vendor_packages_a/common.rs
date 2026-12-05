//! The production-path journeys Lane A runs for each of its three native
//! packages (VND-003 items 1-2), through the shared harness: built `arcctl`,
//! a real daemon, the offline `cargo` stub and a temporary HOME. A vendor
//! module supplies its documented layout and event facts ([`PackageVendor`]);
//! the journeys here are the same for every vendor.
//!
//! Each journey waits on observed state under the harness's 60 s watchdog,
//! kills every background child on drop, and removes its fixture directory
//! with the daemon fixture.
use crate::vendor_lane_support::{
    assert_unchanged, eventually, existing_hook::event_key, json, snapshot, Lane,
};
use arc_ipc::plugins::VendorId;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Output,
};

/// Reads the hook command from a parsed hook file.
type HookReader = fn(&Value) -> String;

/// One Lane A vendor's documented package facts.
pub struct PackageVendor {
    pub id: VendorId,
    /// Every generated file path, in the format's order.
    pub generated: &'static [&'static str],
    /// The user-scope package root, relative to HOME.
    pub user_root: &'static str,
    /// The workspace-scope package root, relative to the workspace; `None`
    /// when the vendor documents no workspace location.
    pub workspace_root: Option<&'static str>,
    /// The settings file the install registers, relative to the scope base;
    /// `None` when the format edits no settings file.
    pub settings: Option<&'static str>,
    /// The hook file within the package and how to read its command; `None`
    /// when the package carries no hook (Qwen Code's context extension).
    pub hook: Option<(&'static str, HookReader)>,
    /// The vendor's PreToolUse event for `command` in `cwd`.
    pub event: fn(&Path, &str, &str, &str) -> Value,
    /// The managed command in the hook's reply to `event`.
    pub reply: fn(&Value, &Value) -> String,
    /// The jobs-table predicate that attributes a job to this vendor: the
    /// original vendors use `vendor`, the extension vendors `vendor_ext`.
    pub attribution: &'static str,
    /// Parse every generated file against the vendor's documented allowed
    /// key set and layout.
    pub check_files: fn(&BTreeMap<String, Vec<u8>>),
}

const SESSION: &str = "5f0c2a9e-arc-pkg-a-session-7d41";
const TOOL_CALL: &str = "toolu_pkg_a_01HZX3K9";

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// Put the built `arcctl` on the fixture PATH as bare `arcctl`, the name a
/// package hook records. Idempotent within one fixture.
/// Link the built arcctl as bare `arcctl` on the fixture PATH.
pub fn arcctl_on_path(lane: &Lane) {
    let _ = symlink(
        env!("CARGO_BIN_EXE_arcctl"),
        lane.daemon.fixture.root.join("bin/arcctl"),
    );
}

/// The `Undo:` line of an install notice, verbatim.
fn undo_line(notice: &str) -> String {
    notice
        .lines()
        .find_map(|line| line.strip_prefix("Undo: "))
        .unwrap_or_else(|| panic!("no Undo line: {notice}"))
        .to_owned()
}

/// The documented file set in the sorted order [`tree`] returns.
fn sorted(paths: &[&'static str]) -> Vec<&'static str> {
    let mut out = paths.to_vec();
    out.sort_unstable();
    out
}

/// Read every file under `root` as (relative `/`-separated path, bytes).
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    fn walk(root: &Path, rel: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(root.join(rel)).unwrap() {
            let entry = entry.unwrap();
            let path = rel.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, out);
            } else {
                let key = path.to_str().unwrap().replace('\\', "/");
                out.insert(key, fs::read(root.join(&path)).unwrap());
            }
        }
    }
    if root.is_dir() {
        walk(root, Path::new(""), &mut out);
    }
    out
}

/// VND-003 item 1: `plugins package` generates exactly the documented files,
/// every one parses against the documented allowed key set, and a second
/// generation is byte for byte identical (no timestamp, host path or user
/// value).
pub fn generation(lane: &Lane, vendor: &PackageVendor) {
    let id = vendor.id.as_str();
    let first = lane.scratch("pkg-first");
    let second = lane.scratch("pkg-second");
    let output = lane.arcctl_ok(&["plugins", "package", id, "--out", first.to_str().unwrap()]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains(&format!("Wrote the {} package", vendor.id.display_name())),
        "{stdout}"
    );
    let files = tree(&first);
    let paths: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(paths, sorted(vendor.generated), "the documented file set");
    (vendor.check_files)(&files);
    lane.arcctl_ok(&["plugins", "package", id, "--out", second.to_str().unwrap()]);
    assert_eq!(tree(&second), files, "generation is byte-deterministic");
}

/// VND-003 item 2: while the vendor's `arcctl hooks install` entry handles
/// the same tool calls, the package install refuses with an actionable
/// message naming `arcctl hooks uninstall`, and writes nothing.
pub fn double_hook_refusal(lane: &Lane, vendor: &PackageVendor) {
    let id = vendor.id.as_str();
    lane.arcctl_ok(&["hooks", "install", id, "--scope", "user"]);
    let root = lane.home().join(vendor.user_root);
    let output = lane.arcctl(&["plugins", "install", id, "--scope", "user"]);
    assert!(!output.status.success(), "{output:?}");
    let message = stderr(&output);
    assert!(
        message.contains("PLUGINS_INSTALL_HOOK_PRESENT"),
        "{message}"
    );
    assert!(
        message.contains(&format!("arcctl hooks uninstall {id} --scope user")),
        "{message}"
    );
    assert!(message.contains("Nothing was written."), "{message}");
    assert!(!root.exists(), "the refusal wrote no package");
    lane.arcctl_ok(&["hooks", "uninstall", id, "--scope", "user"]);
}

/// The scope arguments of an install or uninstall.
fn scope_args(scope: &str, workspace: Option<&Path>) -> Vec<String> {
    let mut args = vec!["--scope".to_owned(), scope.to_owned()];
    if let Some(dir) = workspace {
        args.push("--workspace".to_owned());
        args.push(dir.display().to_string());
    }
    args
}

/// Install the package in `scope`, asserting the consent notice precedes any
/// write, a dry run writes nothing, and the installed layout needs no manual
/// edit. Returns the verbatim Undo line and the package root.
pub fn install(
    lane: &Lane,
    vendor: &PackageVendor,
    scope: &str,
    workspace: Option<&Path>,
) -> (String, PathBuf) {
    let id = vendor.id.as_str();
    let base = match scope {
        "user" => lane.home().to_path_buf(),
        _ => workspace.unwrap().to_path_buf(),
    };
    let relative = match scope {
        "user" => vendor.user_root,
        _ => vendor.workspace_root.expect("a workspace root"),
    };
    let root = base.join(relative);
    let settings = vendor.settings.map(|file| base.join(file));
    let mut args = vec!["plugins".to_owned(), "install".to_owned(), id.to_owned()];
    args.extend(scope_args(scope, workspace));

    // A dry run prints the notice and writes nothing.
    let mut dry = args.clone();
    dry.push("--dry-run".to_owned());
    let dry_refs: Vec<&str> = dry.iter().map(String::as_str).collect();
    let mut targets = vec![root.clone()];
    targets.extend(settings.clone());
    let before = snapshot(&targets);
    let dry = stderr(&lane.arcctl_ok(&dry_refs));
    assert!(dry.contains("Nothing has been written yet."), "{dry}");
    assert!(dry.contains(&root.display().to_string()), "{dry}");
    assert!(dry.ends_with("Dry run: nothing was written.\n"), "{dry}");
    assert_eq!(snapshot(&targets), before, "a dry run writes nothing");

    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = stderr(&lane.arcctl_ok(&refs));
    let notice = output
        .find("ARC package install notice for ")
        .expect(&output);
    let done = output
        .find("Installed the ARC package for ")
        .expect(&output);
    assert!(notice < done, "the notice precedes the write: {output}");
    assert!(output[notice..done].contains(&root.display().to_string()));
    assert!(
        output.contains("Next step: arcctl plugins health"),
        "{output}"
    );

    // The installed package is the generated package, in the documented
    // location, with no manual edit.
    let installed = tree(&root);
    let paths: Vec<&str> = installed.keys().map(String::as_str).collect();
    assert_eq!(paths, sorted(vendor.generated), "the installed file set");
    (vendor.check_files)(&installed);
    if let Some(command) = hook_command(vendor, &root) {
        assert_eq!(
            command,
            format!("arcctl hooks run {id}"),
            "the documented hook"
        );
    }
    if let Some(path) = &settings {
        let value: Value = serde_json::from_slice(&fs::read(path).unwrap())
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(
            value.is_object(),
            "the settings registration is a JSON object"
        );
    }
    (undo_line(&output), root)
}

/// The hook command recorded in an installed package, when it has one.
pub fn hook_command(vendor: &PackageVendor, root: &Path) -> Option<String> {
    let (file, read) = vendor.hook?;
    let value: Value = serde_json::from_slice(&fs::read(root.join(file)).unwrap()).unwrap();
    Some(read(&value))
}

/// VND-003 item 2, the production path: the installed user package's hook,
/// run as the vendor runs it, answers a documented `cargo build` event
/// through the real daemon. The rewrite waits on a held Build permit, then
/// runs exactly once with the direct run's argv, cwd, environment, streams
/// and exit status; a duplicated delivery names the same event key.
pub fn hook_journey(lane: &Lane, vendor: &PackageVendor) {
    let id = vendor.id.as_str();
    let root = lane.home().join(vendor.user_root);
    let hook = hook_command(vendor, &root).expect("a hook-bearing package");
    // The package hook is bare `arcctl`, resolved on the vendor's PATH.
    arcctl_on_path(lane);

    let expected = lane.direct("cargo build");
    assert_eq!(lane.stub.count(), 1);
    let event = (vendor.event)(&lane.project, SESSION, TOOL_CALL, "cargo build");
    let reply = lane.run_hook(&hook, &json(&event), &lane.project);
    assert!(reply.status.success(), "{reply:?}");
    let reply: Value = serde_json::from_slice(&reply.stdout).unwrap();
    let managed = (vendor.reply)(&reply, &event);
    // The package hook is bare `arcctl`, so the rewrite names the PATH-resolved
    // arcctl (the fixture symlink), not the build path; the journey is the same.
    assert!(managed.contains(" hook-exec --arc-event "), "{managed}");
    assert!(
        managed.contains(&format!(" --arc-vendor {id} ")),
        "{managed}"
    );
    assert!(managed.ends_with(" -- cargo build"), "{managed}");
    assert_eq!(lane.stub.count(), 1, "the hook itself ran nothing");

    let holder = lane.hold_build_permit();
    let mut run = lane.spawn(&lane.project, &managed, &[]);
    eventually("the managed build is queued behind the holder", || {
        lane.queued() == 1
    });
    assert_eq!(lane.stub.count(), 1, "the managed build waits");
    holder.release();
    let status = run.wait("managed build");
    assert_eq!(lane.stub.count(), 2, "exactly one start");
    let ran = lane.stub.last(run.stdout(), run.stderr(), status.code());
    assert!(assert_unchanged(ran, &expected), "it waited in the queue");
    let attributed = format!(
        "SELECT count(*) FROM jobs WHERE {} AND session_key IS NOT NULL",
        vendor.attribution
    );
    assert_eq!(
        lane.sqlite(&attributed),
        "1",
        "one job attributed to the vendor"
    );

    // A duplicated delivery of the same event names the same event key.
    let again = lane.run_hook(&hook, &json(&event), &lane.project);
    let again: Value = serde_json::from_slice(&again.stdout).unwrap();
    let duplicate = (vendor.reply)(&again, &event);
    assert_eq!(
        event_key(&duplicate),
        event_key(&managed),
        "one event, one key"
    );
}

/// Run the printed Undo commands verbatim, with `arcctl` on PATH, and assert
/// every snapshotted user file returns to its original bytes (or absence).
pub fn undo_verbatim(lane: &Lane, undos: &[String], before: &[(PathBuf, Option<Vec<u8>>)]) {
    arcctl_on_path(lane);
    for undo in undos {
        let output = lane
            .daemon
            .output(&mut lane.shell(&lane.project, undo), "verbatim undo");
        assert!(output.status.success(), "{undo}: {output:?}");
    }
    let paths: Vec<PathBuf> = before.iter().map(|(path, _)| path.clone()).collect();
    assert_eq!(snapshot(&paths), before, "original bytes restored");
}
