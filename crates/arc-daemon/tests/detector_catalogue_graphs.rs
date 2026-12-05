//! Lane B target (DET-003 C/C++ forms, DET-010 make/just/task tracing,
//! bazel and buck2) through built `arcctl classify` and `arcctl exec`
//! against a real daemon. Every case is a labelled case of
//! `detector_corpus/lane_b.json`; each is classified (no stub start) and
//! then executed through `arcctl exec`, whose recorded job must carry the
//! same four fields. Project files are read only through the bounded
//! project-file cache. Every wait is on observed state; the 60 s deadlines
//! are watchdogs only.
#[path = "detector_catalogue_graphs/admission.rs"]
mod admission;
#[path = "detector_catalogue_graphs/cases.rs"]
mod cases;
#[path = "detector_corpus/harness.rs"]
mod harness;
#[path = "support/journey.rs"]
mod journey;
#[allow(dead_code)] // The shared fixture also serves unrelated workloads.
#[path = "support/runtime.rs"]
mod runtime;
mod support;

use harness::{fields, Harness};
use std::{fs, os::unix::fs::MetadataExt, path::Path, time::Duration};

/// The stub record: classification started no tool.
fn assert_nothing_started(h: &Harness) {
    assert_eq!(h.starts(), 0, "classification started a tool stub");
}

fn expect(class: &str, locality: &str, reason: &str, uncertainty: &str) -> [String; 4] {
    [class, locality, reason, uncertainty].map(str::to_owned)
}

/// CMake and CTest on the classify route, and the bounded project-file
/// cache a build-graph program reads: captured, reused while unchanged and
/// invalidated by an edit. No tool is started.
#[test]
fn seam_cmake_ctest_and_project_file_cache_on_the_production_route() {
    let _serial = support::serial();
    let h = Harness::start();
    for program in ["cmake", "ctest", "make"] {
        h.stub(program);
    }
    let dir = h.s.project("graph-project");
    for (command, expected) in [
        (
            "cmake --build build",
            expect("BUILD", "HOST_LOCAL", "CMAKE_BUILD", "NONE"),
        ),
        ("ctest", expect("TEST", "HOST_LOCAL", "CTEST", "NONE")),
    ] {
        assert_eq!(fields(&h.classify(&dir, command)), expected, "{command}");
    }
    let cache = |value: &serde_json::Value| value["analysis"]["cache"].clone();
    std::fs::write(dir.join("Makefile"), "check:\n\tcargo test --workspace\n").unwrap();
    assert_eq!(cache(&h.classify(&dir, "make check")), "miss");
    assert_eq!(cache(&h.classify(&dir, "make check")), "hit");
    std::fs::write(dir.join("Makefile"), "check:\n\tcargo clippy --workspace\n").unwrap();
    assert_eq!(cache(&h.classify(&dir, "make check")), "miss");
    assert_eq!(cache(&h.classify(&dir, "make check")), "hit");
    assert_nothing_started(&h);
    h.finish();
}

/// DET-010 items 1-10 and DET-003 items 72 and 77: `make` (bare, `all`,
/// `test`, `check`), `just build|test` and `task build|test` trace their
/// recipe leaves into the leaf's single-class record, COMPOUND_LOCAL,
/// UNRESOLVED_COMPOUND or COMPOUND_MIXED on both routes (DEC-011: the
/// executed tool decides, so items 3 and 9 share `check` and differ).
#[test]
fn make_just_and_task_targets_trace_recipe_leaves_on_both_routes() {
    let _serial = support::serial();
    let h = Harness::start();
    let cases = cases::select(&[
        "det003-72-",
        "det003-77-",
        "det010-01-",
        "det010-02-",
        "det010-03-",
        "det010-04-",
        "det010-05-",
        "det010-06-",
        "det010-07-",
        "det010-08-",
        "det010-09-",
        "det010-10-",
    ]);
    assert_eq!(cases.len(), 12);
    cases::check_both_routes(&h, &cases);
    h.finish();
}

/// DET-010 items 11-15: a dynamic expansion, a variable, an include, a
/// cycle and an over-limit graph are UNKNOWN/OBSERVE with the existing
/// UNRESOLVED_EXPANSION, UNRESOLVED_SCRIPT and INVOCATION_LIMIT reasons.
#[test]
fn graph_refusals_are_unknown_observe_with_existing_reasons() {
    let _serial = support::serial();
    let h = Harness::start();
    let cases = cases::select(&[
        "det010-11-",
        "det010-12-",
        "det010-13-",
        "det010-14-",
        "det010-15-",
    ]);
    assert_eq!(cases.len(), 5);
    cases::check_both_routes(&h, &cases);
    h.finish();
}

/// DET-010 items 16-19: `bazel build|test //...` and `buck2 build|test //...`.
#[test]
fn bazel_and_buck2_forms_classify_on_both_routes() {
    let _serial = support::serial();
    let h = Harness::start();
    let cases = cases::select(&["det010-16-", "det010-17-", "det010-18-", "det010-19-"]);
    assert_eq!(cases.len(), 4);
    cases::check_both_routes(&h, &cases);
    h.finish();
}

/// DET-003 items 71, 73-75 and 78-80: ninja, meson compile, clang, gcc,
/// clang-tidy and cppcheck; an arbitrary GoogleTest binary stays
/// UNKNOWN/UNRESOLVED_COMMAND/OBSERVE.
#[test]
fn c_and_cpp_tool_forms_classify_on_both_routes() {
    let _serial = support::serial();
    let h = Harness::start();
    let cases = cases::select(&[
        "det003-71-",
        "det003-73-",
        "det003-74-",
        "det003-75-",
        "det003-78-",
        "det003-79-",
        "det003-80-",
    ]);
    assert_eq!(cases.len(), 7);
    cases::check_both_routes(&h, &cases);
    h.finish();
}

/// Write the same bytes again and move the mtime: a new identity only.
fn touch_identical(path: &Path) {
    let bytes = fs::read(path).unwrap();
    let before = fs::metadata(path).unwrap().modified().unwrap();
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(before + Duration::from_secs(5)).unwrap();
    drop(file);
    assert_ne!(fs::metadata(path).unwrap().modified().unwrap(), before);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

/// Replace the file by rename: a new inode with new content.
fn replace(path: &Path, text: &str) {
    let before = fs::metadata(path).unwrap();
    let next = path.with_extension("next");
    fs::write(&next, text).unwrap();
    fs::rename(&next, path).unwrap();
    let after = fs::metadata(path).unwrap();
    assert_ne!((before.dev(), before.ino()), (after.dev(), after.ino()));
}

/// The Makefile is read only through the bounded project-file cache: an
/// unchanged file is a hit, a new mtime over the same bytes stays a hit
/// (the digest decides), and an in-place edit or a rename to a new inode is
/// a miss that changes the result on both routes. No stub is started by
/// classification, and the exec route agrees after every change.
#[test]
fn project_file_edits_invalidate_the_cache_and_change_the_result() {
    let _serial = support::serial();
    let h = Harness::start();
    h.stub("make");
    let dir = h.s.project("cache-project");
    let makefile = dir.join("Makefile");
    let view = |command: &str| {
        let value = h.classify(&dir, command);
        (
            value["analysis"]["cache"].as_str().unwrap().to_owned(),
            fields(&value),
        )
    };
    let test = expect("TEST", "HOST_LOCAL", "CARGO_TEST", "NONE");
    let lint = expect("LINT", "HOST_LOCAL", "CARGO_CLIPPY", "NONE");
    let build = expect("BUILD", "HOST_LOCAL", "CARGO_BUILD", "NONE");
    fs::write(&makefile, "check:\n\tcargo test --workspace\n").unwrap();
    assert_eq!(view("make check"), ("miss".into(), test.clone()));
    assert_eq!(view("make check"), ("hit".into(), test.clone()));
    assert_eq!(cases::exec(&h, &dir, "make check"), test);
    touch_identical(&makefile);
    assert_eq!(view("make check"), ("hit".into(), test.clone()));
    fs::write(&makefile, "check:\n\tcargo clippy --workspace\n").unwrap();
    assert_eq!(view("make check"), ("miss".into(), lint.clone()));
    assert_eq!(view("make check"), ("hit".into(), lint.clone()));
    assert_eq!(cases::exec(&h, &dir, "make check"), lint);
    replace(&makefile, "check:\n\tcargo build --workspace\n");
    assert_eq!(view("make check"), ("miss".into(), build.clone()));
    assert_eq!(cases::exec(&h, &dir, "make check"), build);
    // A higher-precedence file appearing replaces the selection.
    fs::write(dir.join("GNUmakefile"), "check:\n\tcargo test\n").unwrap();
    assert_eq!(view("make check"), ("miss".into(), test.clone()));
    assert_eq!(cases::exec(&h, &dir, "make check"), test);
    assert_nothing_started(&h);
    h.finish();
}

#[test]
fn admission_build_waits_for_a_held_permit_then_runs_once() {
    admission::scenario("ninja -C build", "BUILD", "NINJA_BUILD");
}

#[test]
fn admission_test_waits_for_a_held_permit_then_runs_once() {
    admission::scenario("bazel test //...", "TEST", "BAZEL_TEST");
}

#[test]
fn admission_lint_waits_for_a_held_permit_then_runs_once() {
    admission::scenario("cppcheck src", "LINT", "CPPCHECK_LINT");
}
