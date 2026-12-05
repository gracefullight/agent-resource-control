//! TRF-019 items 10-11: a BUILD under the Build window of one is granted
//! and runs once while a DEV_SERVER long lease is held, on the `arcctl exec`
//! route and through the installed Claude Code hook.
use crate::{
    common::{assert_released_once, jobs, permits, record, Env, Held},
    fixture::diagnostics_json,
    journey::{eventually, output_with_input},
    runtime::child_watchdog,
};
use serde_json::{json, Value};
use std::{fs, process::Command};

#[derive(Clone, Copy, Debug)]
pub enum Route {
    Exec,
    Hook,
}

/// The recorded Claude Code 2.1.327 PreToolUse event carrying `command`.
fn pre_tool_use(env: &Env, command: &str) -> Value {
    let mut event: Value = serde_json::from_str(include_str!(
        "../../../arc-cli/tests/fixtures/agent_hooks/claude-recorded-2.1.327-cargo-build.json"
    ))
    .unwrap();
    event["cwd"] = json!(env.project);
    event["tool_input"]["command"] = json!(command);
    event
}

/// Install the Claude hook into the sandbox HOME and return its command.
fn install_hook(env: &Env) -> String {
    let install = child_watchdog::output(
        env.s
            .arcctl(&env.f, &env.project)
            .args(["hooks", "install", "claude", "--scope", "user"]),
        "install Claude hook",
    )
    .unwrap();
    assert!(install.status.success(), "{install:?}");
    let settings: Value =
        serde_json::from_slice(&fs::read(env.s.home.join(".claude/settings.json")).unwrap())
            .unwrap();
    settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The command the vendor's shell executes after the installed hook saw
/// `command`; only the command is replaced and no approval is emitted.
fn rewritten(env: &Env, hook: &str, command: &str) -> String {
    let event = pre_tool_use(env, command);
    let response = output_with_input(
        &mut env.s.shell(&env.f, &env.project, hook),
        &serde_json::to_vec(&event).unwrap(),
        "installed hook",
    );
    assert!(response.status.success(), "{response:?}");
    let response: Value = serde_json::from_slice(&response.stdout).unwrap();
    let output = &response["hookSpecificOutput"];
    assert!(output.get("permissionDecision").is_none(), "{response}");
    let rewritten = output["updatedInput"]["command"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(rewritten.contains(" hook-exec "), "{rewritten}");
    assert!(rewritten.ends_with(&format!("-- {command}")), "{rewritten}");
    rewritten
}

/// The held child of `argv` on `route`, in `tty` mode.
fn command(env: &Env, route: Route, hook: Option<&str>, argv: &[&str], name: &str) -> Command {
    let marker = env.marker(name);
    match route {
        Route::Exec => env.exec(argv, "tty", &marker),
        Route::Hook => {
            let source = rewritten(env, hook.unwrap(), &argv.join(" "));
            let mut shell = env.s.shell(&env.f, &env.project, &source);
            shell
                .env("ARC_FIXTURE_MODE", "tty")
                .env("ARC_FIXTURE_MARKER", &marker)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null());
            shell
        }
    }
}

pub fn build_beside_a_held_lease(route: Route) {
    let env = Env::start(&[], &["vite", "cargo"]);
    let hook = matches!(route, Route::Hook).then(|| install_hook(&env));
    let db = env.db();

    // The dev server runs under its long lease.
    let dev = Held::spawn(
        command(&env, route, hook.as_deref(), &["vite", "dev"], "dev"),
        env.marker("dev"),
        "dev server started under its lease",
    );
    let dev_jobs = jobs(&db, "DEV_SERVER");
    assert_eq!(dev_jobs.len(), 1, "{route:?}: {dev_jobs:?}");
    let (dev_job, dev_record, dev_state) = dev_jobs[0].clone();
    assert_eq!(dev_record, record("DEV_SERVER", "VITE_DEV"), "{route:?}");
    assert_eq!(dev_state, "RUNNING", "{route:?}");
    let lease = permits(&db, "DEV_SERVER");
    assert_eq!(lease.len(), 1, "{lease:?}");
    assert_eq!(
        (lease[0].1.as_str(), lease[0].3),
        ("ACTIVE", None),
        "{lease:?}"
    );

    // The BUILD window of one is free beside the lease: the build is granted
    // and starts while the lease is held.
    let build = Held::spawn(
        command(&env, route, hook.as_deref(), &["cargo", "build"], "build"),
        env.marker("build"),
        "build granted beside the dev-server lease",
    );
    let built = permits(&db, "BUILD");
    assert_eq!(built.len(), 1, "{built:?}");
    assert_eq!(built[0].1, "ACTIVE", "{built:?}");
    let lease = permits(&db, "DEV_SERVER");
    assert_eq!(
        (lease[0].1.as_str(), lease[0].3),
        ("ACTIVE", None),
        "lease held at the grant"
    );
    assert!(
        built[0].2 >= lease[0].2,
        "the build was granted after the lease"
    );
    // `arcctl job diagnostics` shows the held lease at this moment and the
    // Build window of one the build was granted under.
    let shown = diagnostics_json(&env.f, &env.s, &dev_job);
    assert_eq!(
        shown["classification"]["classification"], "DEV_SERVER",
        "{shown}"
    );
    assert_eq!(shown["classification"]["reason"], "VITE_DEV", "{shown}");
    let admission = &shown["admission"];
    assert_eq!(admission["state"], "RUNNING", "{shown}");
    assert_eq!(admission["permit_active"], true, "{shown}");
    assert_eq!(
        admission["reservation"],
        json!({"cpu_millis": 500, "memory_bytes": 536_870_912}),
        "{shown}"
    );
    let (build_job, build_record, _) = jobs(&db, "BUILD")[0].clone();
    assert_eq!(build_record, record("BUILD", "CARGO_BUILD"));
    let window =
        &diagnostics_json(&env.f, &env.s, &build_job)["decision_history"]["policy"]["classes"][0];
    assert_eq!(
        (&window["class"], &window["window"]),
        (&json!("BUILD"), &json!(1))
    );

    // The build ends first; the lease outlives it and is then released once.
    build.release("build");
    eventually("build permit released", || {
        permits(&db, "BUILD")[0].1 == "RELEASED"
    });
    assert_eq!(
        permits(&db, "DEV_SERVER")[0].1,
        "ACTIVE",
        "lease outlives the build"
    );
    dev.release("dev server");
    eventually("dev-server lease released", || {
        permits(&db, "DEV_SERVER")[0].1 == "RELEASED"
    });
    assert_released_once(&db, "DEV_SERVER", 1);
    assert_released_once(&db, "BUILD", 1);
    for class in ["DEV_SERVER", "BUILD"] {
        assert_eq!(jobs(&db, class)[0].2, "COMPLETED", "{class}");
    }
    drop(db);
    env.finish();
}
