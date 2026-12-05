//! Lane C target (DET-003 JS/TS and Python forms, and the npm, pnpm and
//! Yarn shorthands through the script resolver) through built `arcctl
//! classify` and `arcctl exec` against a real daemon. Every program is an
//! offline stub; classification starts none. Waits are on observed state;
//! the 60 s deadlines are diagnostic watchdogs.
#[path = "detector_catalogue_scripts/admission.rs"]
mod admission;
#[path = "detector_corpus/harness.rs"]
mod harness;
#[path = "support/journey.rs"]
mod journey;
#[path = "detector_catalogue_scripts/routes.rs"]
mod routes;
#[allow(dead_code)] // The shared fixture also serves unrelated workloads.
#[path = "support/runtime.rs"]
mod runtime;
mod support;

use harness::{fields, Harness};

/// The stub record: classification started no tool.
fn assert_nothing_started(h: &Harness) {
    assert_eq!(h.starts(), 0, "classification started a tool stub");
}

fn expect(class: &str, locality: &str, reason: &str, uncertainty: &str) -> [String; 4] {
    [class, locality, reason, uncertainty].map(str::to_owned)
}

/// `bun test` and a resolved Bun script on the classify route, with no
/// tool started.
#[test]
fn seam_bun_forms_classify_on_the_production_route() {
    let _serial = support::serial();
    let h = Harness::start();
    h.stub("bun");
    let dir = h.s.project("bun-project");
    std::fs::write(
        dir.join("package.json"),
        r#"{"name":"single","scripts":{"test":"bun test"}}"#,
    )
    .unwrap();
    for (command, expected) in [
        ("bun test", expect("TEST", "HOST_LOCAL", "BUN_TEST", "NONE")),
        (
            "bun run test",
            expect("TEST", "HOST_LOCAL", "BUN_SCRIPT_TEST", "NONE"),
        ),
    ] {
        assert_eq!(fields(&h.classify(&dir, command)), expected, "{command}");
    }
    assert_nothing_started(&h);
    h.finish();
}

/// DET-003 items 2-4 and the npm, pnpm and Yarn test shorthands: each
/// resolves its `package.json` script through the existing script resolver
/// and is classified by the leaf tool (`vite build`, `vitest run`), on the
/// classify and exec routes, with the package manager never started by
/// classification.
#[test]
fn package_runner_shorthands_resolve_through_the_script_resolver() {
    let _serial = support::serial();
    let h = Harness::start();
    routes::check(&h, routes::SHORTHANDS);
    h.finish();
}

/// A package script with a local build leaf and a proven remote CI leaf
/// (SRS L727): classify, the exec record and the job diagnostics agree on
/// MIXED, and the package manager is never started by classification.
#[test]
fn package_runner_script_with_a_remote_ci_leaf_agrees_on_every_route() {
    let _serial = support::serial();
    let h = Harness::start();
    routes::check(&h, routes::REMOTE_LEAF);
    h.finish();
}

/// DET-003 items 5-8 and 10-17 on the classify and exec routes.
#[test]
fn js_ts_tool_forms_classify_on_both_routes() {
    let _serial = support::serial();
    let h = Harness::start();
    routes::check(&h, routes::JS_TS);
    h.finish();
}

/// DET-003 items 18-21 and 24-29 on the classify and exec routes.
#[test]
fn python_tool_forms_classify_on_both_routes() {
    let _serial = support::serial();
    let h = Harness::start();
    routes::check(&h, routes::PYTHON);
    h.finish();
}

#[test]
fn admission_build_waits_for_a_held_permit_then_runs_once() {
    let _serial = support::serial();
    admission::scenario("BUILD", "VITE_BUILD", &["tsup"], &["vite", "build"]);
}

#[test]
fn admission_test_waits_for_a_held_permit_then_runs_once() {
    let _serial = support::serial();
    admission::scenario("TEST", "VITEST_TEST", &["jest"], &["vitest", "run"]);
}

#[test]
fn admission_lint_waits_for_a_held_permit_then_runs_once() {
    let _serial = support::serial();
    admission::scenario("LINT", "ESLINT_LINT", &["oxlint"], &["eslint", "."]);
}

#[test]
fn admission_typecheck_waits_for_a_held_permit_then_runs_once() {
    let _serial = support::serial();
    admission::scenario(
        "TYPECHECK",
        "TSC_NOEMIT",
        &["pyright"],
        &["tsc", "--noEmit"],
    );
}
