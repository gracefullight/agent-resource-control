//! The VND-017 community adapter contract suite (task-3 owns this file;
//! contract `.arc-verify/phase-2-packages-sdk/contract.md`). The fixture is
//! an Acme Host adapter built only from `packages/plugin-sdk` types
//! (`tests/fixtures/community_adapter/`), for a host outside the 11
//! official vendors. It runs the same parameterized cases as the official
//! adapters through the shared harness: rewrite under a held Build permit,
//! a duplicate joins one job, switch OFF passes through, fail-open, and an
//! install and uninstall round trip. Its jobs keep `vendor`, `vendor_codex`
//! and `vendor_ext` NULL, so they are never attributed to an official
//! vendor, and the adapter stays out of the plugins list and catalogue.
use super::{bun, json, Lane};
use crate::instrumentation;
use serde_json::{json, Value};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

/// The fixture adapter's community id; never an official spelling.
pub const ADAPTER_ID: &str = "acme-agent";
/// The raw ids the fixture delivers; neither may reach the database.
pub const SESSION: &str = "acme-private-session-0001";
pub const CALL: &str = "acme-private-call-0001";

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/community_adapter"
);

/// The adapter source, for the SDK-only import assertion.
pub fn adapter_source() -> &'static str {
    include_str!("../fixtures/community_adapter/adapter.ts")
}

/// The host's documented extension root in the fixture HOME.
pub fn extensions(lane: &Lane) -> PathBuf {
    lane.home().join(".acme/extensions")
}

/// The SDK contract file the adapter imports, verbatim from the repo.
const SDK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packages/plugin-sdk/src/adapter-contract.ts"
);

/// The adapter's repo-relative SDK import resolves identically from the
/// installed copy, so the fixture root (outside HOME, like the linked
/// arcctl) carries the SDK contract file verbatim at
/// `packages/plugin-sdk/src/adapter-contract.ts`; idempotent per fixture.
fn provide_sdk(lane: &Lane) {
    let sdk = lane.daemon.fixture.root.join("packages/plugin-sdk/src");
    fs::create_dir_all(&sdk).unwrap();
    fs::write(sdk.join("adapter-contract.ts"), fs::read(SDK).unwrap()).unwrap();
}

/// The host installs the SDK-only adapter package (the fixture directory)
/// into its documented layout, `~/.acme/extensions/<id>/src/adapter.ts`:
/// bun runs `host.ts install`; the test writes no adapter file itself.
pub fn install(lane: &Lane) -> PathBuf {
    provide_sdk(lane);
    let output = host(lane, &["install", FIXTURES], &[], None);
    assert!(output.status.success(), "host install: {output:?}");
    extensions(lane).join(ADAPTER_ID).join("src")
}

/// The host uninstalls the adapter: bun runs `host.ts uninstall <id>`,
/// which removes `~/.acme/extensions/<id>` and nothing else.
pub fn uninstall(lane: &Lane) {
    let output = host(lane, &["uninstall", ADAPTER_ID], &[], None);
    assert!(output.status.success(), "host uninstall: {output:?}");
}

/// The built `arcctl` on the fixture PATH, so the adapter's bare `arcctl`
/// resolves; idempotent per fixture.
pub fn link_arcctl(lane: &Lane) {
    let link = lane.daemon.fixture.root.join("bin/arcctl");
    if !link.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_arcctl"), link).unwrap();
    }
}

/// One bash call of the fixture host; `run` lets the host run the command.
/// A redelivery repeats the exact same ids.
pub fn call(lane: &Lane, command: &str, run: bool) -> Value {
    json!({
        "command": command,
        "cwd": lane.project,
        "sessionId": SESSION,
        "toolCallId": CALL,
        "run": run,
    })
}

/// Run the bun-run Acme Host with `args`, as the user's host process:
/// cleared environment, the fixture HOME, the explicit PATH (fixture bin,
/// system tools, bun's directory), `extra` environment and `socket` as the
/// ARC socket (None: the fixture daemon), in the project.
fn host(lane: &Lane, args: &[&str], extra: &[(&str, &str)], socket: Option<&Path>) -> Output {
    let bun = bun();
    let mut path = OsString::from(&lane.daemon.path);
    path.push(":");
    path.push(bun.parent().unwrap());
    let mut command = Command::new(&bun);
    command
        .arg("--no-install")
        .arg(format!("{FIXTURES}/host.ts"))
        .args(args)
        .env_clear()
        .env("HOME", lane.home())
        // No Bun transpiler cache under the fixture HOME: its entries depend on
        // source sizes, not on what the host did, and would break HOME snapshots.
        .env("BUN_RUNTIME_TRANSPILER_CACHE_PATH", "0")
        .env("PATH", path)
        .env(
            arc_core::ARC_SOCKET_PATH,
            socket.unwrap_or(&lane.daemon.fixture.socket),
        )
        .env(arc_core::ARC_DB_PATH, &lane.daemon.fixture.database)
        .current_dir(&lane.project)
        .stdin(Stdio::null());
    for (name, value) in extra {
        command.env(name, value);
    }
    instrumentation::forward(&mut command);
    lane.daemon.output(&mut command, "bun Acme Host")
}

/// Deliver `call` to every installed adapter through the bun-run host, with
/// `extra` environment and `socket` as the ARC socket (None: the fixture
/// daemon). The caller links arcctl first when the adapter should find it.
/// Returns the host's `{ adapters, decision, outcome, ran }`.
pub fn deliver(lane: &Lane, call: &Value, extra: &[(&str, &str)], socket: Option<&Path>) -> Value {
    let input = lane.scratch("acme-call.json");
    fs::write(&input, json(call)).unwrap();
    let output = host(lane, &["call", input.to_str().unwrap()], extra, socket);
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The managed command a `replace` decision names: the official hooks'
/// vendor-neutral rewrite, keyed by the envelope's event, with no vendor
/// attribution and no raw id.
pub fn managed(reply: &Value) -> String {
    assert_eq!(reply["adapters"], 1, "{reply}");
    assert_eq!(reply["outcome"], "answered", "{reply}");
    assert_eq!(reply["decision"]["kind"], "replace", "{reply}");
    let command = reply["decision"]["replacement"].as_str().unwrap();
    assert!(command.contains(" hook-exec --arc-event "), "{command}");
    assert!(command.ends_with(" -- cargo build"), "{command}");
    assert!(!command.contains("--arc-vendor"), "{command}");
    assert!(
        !command.contains(SESSION) && !command.contains(CALL),
        "{command}"
    );
    command.to_owned()
}

/// The `--arc-event` key of a managed command.
pub fn event_key(command: &str) -> &str {
    let (_, rest) = command
        .split_once(" --arc-event ")
        .unwrap_or_else(|| panic!("no event key: {command}"));
    &rest[..64]
}

/// Every job of the fixture is vendor-less: all three vendor columns NULL,
/// so none is attributed to any official `VendorId`; `keyed` of the `total`
/// jobs carry the community event key (a permit holder's `exec` job carries
/// none), and no raw fixture id reached the database or its journal.
pub fn assert_community_jobs(lane: &Lane, total: usize, keyed: usize) {
    assert_eq!(lane.sqlite("SELECT count(*) FROM jobs"), total.to_string());
    assert_eq!(
        lane.sqlite(
            "SELECT count(*) FROM jobs WHERE vendor IS NULL AND vendor_codex IS NULL AND vendor_ext IS NULL"
        ),
        total.to_string(),
        "every job keeps all vendor columns NULL"
    );
    assert_eq!(
        lane.sqlite("SELECT count(*) FROM job_lifecycle WHERE event_key IS NOT NULL"),
        keyed.to_string(),
        "the community event jobs"
    );
    let official = arc_ipc::plugins::VendorId::ALL
        .iter()
        .map(|vendor| format!("'{}'", vendor.as_str()))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(
        lane.sqlite(&format!(
            "SELECT count(*) FROM jobs WHERE COALESCE(vendor, vendor_codex, vendor_ext) IN ({official})"
        )),
        "0",
        "no job is attributed to an official vendor"
    );
    let database = &lane.daemon.fixture.database;
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = database.as_os_str().to_os_string();
        name.push(suffix);
        let Ok(bytes) = fs::read(PathBuf::from(name)) else {
            continue;
        };
        for id in [SESSION, CALL, ADAPTER_ID] {
            assert!(
                !bytes.windows(id.len()).any(|w| w == id.as_bytes()),
                "raw id {id} stored in {}{suffix}",
                database.display()
            );
        }
    }
}

/// The adapter is absent from `arcctl plugins list --json` and its
/// catalogue: a community id is not an official vendor entry.
pub fn assert_out_of_the_catalogue(lane: &Lane) {
    let output = lane.arcctl_ok(&["plugins", "list", "--json"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("acme"), "{text}");
}

/// Every import of the adapter source is the SDK contract file or a Node
/// builtin: the fixture is built only from the SDK.
pub fn assert_sdk_only() {
    for line in adapter_source().lines() {
        let Some(rest) = line.split("from \"").nth(1) else {
            continue;
        };
        let source = rest.trim_end_matches("\";");
        assert!(
            source.starts_with("node:")
                || source.ends_with("packages/plugin-sdk/src/adapter-contract.ts"),
            "the community adapter imports more than the SDK: {source}"
        );
    }
}
