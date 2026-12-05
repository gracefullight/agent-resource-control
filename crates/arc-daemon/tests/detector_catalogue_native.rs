//! Lane A target (DET-003: JVM, Kotlin/Android, .NET, Apple, remaining Cargo
//! and Go forms) through built `arcctl classify` and `arcctl exec` against a
//! real daemon. Every case is a labelled `detector_corpus/lane_a.json` case;
//! each family test classifies its cases on every route (`routes.rs`), and
//! one admission test per introduced class (BUILD, TEST, LINT) runs a stub
//! named for the tool behind a held permit of that class (`admission.rs`).
#[path = "detector_catalogue_native/admission.rs"]
mod admission;
#[path = "detector_corpus/harness.rs"]
mod harness;
#[path = "support/journey.rs"]
mod journey;
#[path = "detector_catalogue_native/routes.rs"]
mod routes;
#[allow(dead_code)] // The shared fixture also serves unrelated workloads.
#[path = "support/runtime.rs"]
mod runtime;
mod support;

use admission::{waits_for_a_held_permit_then_runs_once, Admission};
use harness::{fields, Harness};

/// The stub record: classification started no tool.
fn assert_nothing_started(h: &Harness) {
    assert_eq!(h.starts(), 0, "classification started a tool stub");
}

fn expect(class: &str, locality: &str, reason: &str, uncertainty: &str) -> [String; 4] {
    [class, locality, reason, uncertainty].map(str::to_owned)
}

/// The registry's Go family on the classify route: the same records
/// `arcctl exec` admits today, with no tool started.
#[test]
fn seam_registry_go_forms_classify_on_the_production_route() {
    let _serial = support::serial();
    let h = Harness::start();
    h.stub("go");
    let dir = h.s.project("go-project");
    for (command, expected) in [
        (
            "go build ./...",
            expect("BUILD", "HOST_LOCAL", "GO_BUILD", "NONE"),
        ),
        (
            "go test ./...",
            expect("TEST", "HOST_LOCAL", "GO_TEST", "NONE"),
        ),
    ] {
        assert_eq!(fields(&h.classify(&dir, command)), expected, "{command}");
    }
    assert_nothing_started(&h);
    h.finish();
}

/// DET-003 items 31-33 and 35.
#[test]
fn remaining_cargo_forms_classify_on_both_routes() {
    routes::on_all_routes(&[
        "lane-a-cargo-check",
        "lane-a-cargo-doc",
        "lane-a-cargo-package",
        "lane-a-cargo-nextest-run",
    ]);
}

/// DET-003 items 39, 41, 43 and 44.
#[test]
fn remaining_go_forms_classify_on_both_routes() {
    routes::on_all_routes(&[
        "lane-a-gotestsum",
        "lane-a-golangci-lint-run",
        "lane-a-staticcheck",
        "lane-a-go-install",
    ]);
}

/// DET-003 items 45, 48, 50, 52, 54-60 and 63 (Checkstyle, SpotBugs and
/// Android Lint through their documented Gradle tasks).
#[test]
fn gradle_and_gradlew_forms_classify_on_both_routes() {
    routes::on_all_routes(&[
        "lane-a-gradle-build",
        "lane-a-gradle-test",
        "lane-a-gradle-checkstylemain",
        "lane-a-gradle-spotbugsmain",
        "lane-a-gradlew-assemble",
        "lane-a-gradlew-assembledebug",
        "lane-a-gradlew-bundlerelease",
        "lane-a-gradlew-compilekotlin",
        "lane-a-gradlew-test",
        "lane-a-gradlew-testdebugunittest",
        "lane-a-gradlew-connectedandroidtest",
        "lane-a-gradlew-lint",
    ]);
}

/// DET-003 items 46, 47, 49, 51 and 53.
#[test]
fn maven_forms_classify_on_both_routes() {
    routes::on_all_routes(&[
        "lane-a-mvn-package",
        "lane-a-mvn-compile",
        "lane-a-mvn-test",
        "lane-a-mvn-checkstyle-check",
        "lane-a-mvn-spotbugs-check",
    ]);
}

/// DET-003 items 61 and 62.
#[test]
fn detekt_and_ktlint_forms_classify_on_both_routes() {
    routes::on_all_routes(&["lane-a-detekt", "lane-a-ktlint"]);
}

/// DET-003 items 64, 66, 68 and 69.
#[test]
fn xcodebuild_swiftlint_and_swiftformat_forms_classify_on_both_routes() {
    routes::on_all_routes(&[
        "lane-a-xcodebuild-build-scheme-app",
        "lane-a-xcodebuild-test-scheme-app",
        "lane-a-swiftlint",
        "lane-a-swiftformat-lint",
    ]);
}

/// DET-003 items 81-85.
#[test]
fn dotnet_and_msbuild_forms_classify_on_both_routes() {
    routes::on_all_routes(&[
        "lane-a-dotnet-build",
        "lane-a-msbuild-app-sln",
        "lane-a-dotnet-publish",
        "lane-a-dotnet-test",
        "lane-a-dotnet-format-verify-no-changes",
    ]);
}

#[test]
fn admission_build_waits_for_a_held_permit_then_runs_once() {
    waits_for_a_held_permit_then_runs_once(Admission {
        argv: &[
            "gradle",
            "assembleDebug",
            "-Pmessage=two words",
            "--offline",
        ],
        class: "BUILD",
        reason: "GRADLE_BUILD",
        holder: "build",
    });
}

#[test]
fn admission_test_waits_for_a_held_permit_then_runs_once() {
    waits_for_a_held_permit_then_runs_once(Admission {
        argv: &["dotnet", "test", "--filter", "Category=two words"],
        class: "TEST",
        reason: "DOTNET_TEST",
        holder: "test",
    });
}

#[test]
fn admission_lint_waits_for_a_held_permit_then_runs_once() {
    waits_for_a_held_permit_then_runs_once(Admission {
        argv: &["swiftlint", "lint", "--strict", "Sources/two words"],
        class: "LINT",
        reason: "SWIFTLINT_LINT",
        holder: "clippy",
    });
}
