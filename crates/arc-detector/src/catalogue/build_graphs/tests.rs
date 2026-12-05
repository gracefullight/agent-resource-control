//! Rule and parser tests of the Make, Just and Task graph recognizers
//! (DET-010 items 1-15, DET-003 items 72 and 77) through the production
//! registry's argv route with a captured project file.
use super::MAX_GRAPH_EDGES;
use crate::{
    registry::DEFAULT,
    scripts::cache::{ProjectFile, ProjectFileKind},
    Classification, JobClass as C, Locality, Reason as R, Uncertainty,
};
use std::ffi::OsString;

fn file(kind: ProjectFileKind, contents: &str) -> ProjectFile {
    let name = kind.names().last().unwrap().to_owned();
    ProjectFile {
        kind,
        name,
        contents: contents.to_owned(),
    }
}

fn classify(command: &str, files: &[ProjectFile]) -> Classification {
    let argv: Vec<OsString> = command.split(' ').map(OsString::from).collect();
    DEFAULT.analyze_argv(&argv, None, files).0
}

fn make(command: &str, contents: &str) -> Classification {
    classify(command, &[file(ProjectFileKind::Makefile, contents)])
}
fn just(command: &str, contents: &str) -> Classification {
    classify(command, &[file(ProjectFileKind::Justfile, contents)])
}
fn task(command: &str, contents: &str) -> Classification {
    classify(command, &[file(ProjectFileKind::Taskfile, contents)])
}

#[track_caller]
fn is(result: Classification, class: C, reason: R) {
    assert_eq!(
        (result.classification, result.reason),
        (class, reason),
        "{result:?}"
    );
    let local = if class == C::Unknown {
        Locality::Unknown
    } else if class == C::Mixed {
        Locality::Mixed
    } else {
        Locality::HostLocal
    };
    assert_eq!(result.locality, local, "{result:?}");
    let observe = class == C::Unknown;
    assert_eq!(
        result.uncertainty == Uncertainty::Observe,
        observe,
        "{result:?}"
    );
}

#[test]
fn make_targets_trace_their_recipe_leaves() {
    let file = ".PHONY: all test check\n# targets\nall:\n\tcargo build\n\ntest:\n\t@go test ./...\ncheck:\n\t-cargo clippy\n";
    is(make("make all", file), C::Build, R::CargoBuild);
    is(make("make test", file), C::Test, R::GoTest);
    is(make("make check", file), C::Lint, R::CargoClippy);
    // Bare `make` builds the default goal, the first target.
    is(make("make", file), C::Build, R::CargoBuild);
    is(make("gmake all", file), C::Build, R::CargoBuild);
    // DET-003 items 72 and 77.
    let cpp = "all:\n\tcmake --build build\ntest: all\n\tctest --test-dir build\n";
    is(make("make", cpp), C::Build, R::CmakeBuild);
    let tests_only = "test:\n\tctest --test-dir build\n";
    is(make("make test", tests_only), C::Test, R::Ctest);
    // Prerequisites run first, each once; their leaves join the compound.
    is(make("make test", cpp), C::Unknown, R::UnresolvedCompound);
    let chain = "ci: a b\na: b\n\tcargo build\nb:\n\tgo build ./...\n";
    is(make("make ci", chain), C::Build, R::CompoundLocal);
    is(make("make a b", chain), C::Build, R::CompoundLocal);
    // A multi-target rule gives each target the recipe.
    is(
        make("make two", "one two:\n\tcargo test\n"),
        C::Test,
        R::CargoTest,
    );
}

#[test]
fn make_compounds_follow_the_leaves_not_the_target_name() {
    // DET-010 items 8-10 (DEC-011: `check` differs from item 3).
    let ci = "ci:\n\tcargo build\n\tgo build ./...\n";
    is(make("make ci", ci), C::Build, R::CompoundLocal);
    let check = "check:\n\tcargo clippy\n\tcargo test\n";
    is(make("make check", check), C::Unknown, R::UnresolvedCompound);
    let release =
        "release:\n\tcargo build\n\tgh workflow run release.yml --repo github.com/example/project\n";
    is(make("make release", release), C::Mixed, R::CompoundMixed);
    let chained = "check:\n\tcargo build && go build ./...\n";
    is(make("make check", chained), C::Build, R::CompoundLocal);
    // An unrecognized leaf (an arbitrary test binary) is UNKNOWN.
    let gtest = "test:\n\t./build/unit_tests\n";
    is(make("make test", gtest), C::Unknown, R::UnresolvedCommand);
}

#[test]
fn make_refusals_are_unknown_observe_with_existing_reasons() {
    let e = R::UnresolvedExpansion;
    let s = R::UnresolvedScript;
    for (contents, reason) in [
        // DET-010 items 11-14.
        ("build:\n\tcargo $(shell cat mode)\n", e),
        ("CARGO = cargo\nbuild:\n\t$(CARGO) build\n", e),
        ("include common.mk\nbuild:\n\tcargo build\n", s),
        ("build: a\na: build\n\tcargo build\n", s),
        // Other variables, conditionals and exports.
        ("build:\n\tcargo build\nMODE := debug\n", e),
        ("ifdef CI\nbuild:\n\tcargo build\nendif\n", e),
        ("export RUSTFLAGS\nbuild:\n\tcargo build\n", e),
        ("build: MODE = release\nbuild:\n\tcargo build\n", e),
        ("build:\n\tcargo build $$HOME\n", e),
        // Unsupported rule forms and structure.
        ("-include local.mk\nbuild:\n\tcargo build\n", s),
        ("%.o: %.c\n\tgcc -c x.c\nbuild:\n\tcargo build\n", s),
        ("build::\n\tcargo build\n", s),
        ("build: ; cargo build\n", s),
        ("build: | out\n\tcargo build\nout:\n\tcargo build\n", s),
        (".ONESHELL:\nbuild:\n\tcargo build\n", s),
        ("build:\n\tcargo build \\\n\t--release\n", s),
        ("build:\n\tcargo build\nbuild:\n\tcargo test\n", s),
        ("\tcargo build\nbuild:\n\tcargo build\n", s),
        ("build:\n    cargo build\n", s),
        // A prerequisite with no rule may come from an implicit rule.
        ("build: main.o\n\tcargo build\n", s),
        // Nothing to run.
        ("build:\n", s),
    ] {
        is(make("make build", contents), C::Unknown, reason);
    }
    let file = "build:\n\tcargo build\n";
    is(make("make missing", file), C::Unknown, s);
    is(make("make -f other.mk build", file), C::Unknown, s);
    is(make("make -C sub build", file), C::Unknown, s);
    is(make("make MODE=release build", file), C::Unknown, e);
    is(make("make", ""), C::Unknown, s);
    // No captured file (absent, unreadable, or selected by MAKEFLAGS).
    is(classify("make build", &[]), C::Unknown, s);
    is(
        classify("make build", &[file_of(ProjectFileKind::Justfile)]),
        C::Unknown,
        s,
    );
}

fn file_of(kind: ProjectFileKind) -> ProjectFile {
    file(kind, "build:\n    cargo build\n")
}

#[test]
fn graph_bound_is_invocation_limit() {
    // DET-010 item 15: one more traversed edge than the bound.
    let deps: Vec<String> = (0..=MAX_GRAPH_EDGES).map(|n| format!("t{n}")).collect();
    let mut over = format!("build: {}\n\tcargo build\n", deps.join(" "));
    for dep in &deps {
        over.push_str(&format!("{dep}:\n"));
    }
    is(make("make build", &over), C::Unknown, R::InvocationLimit);
    // Exactly at the bound the graph traces.
    let at: Vec<&str> = deps
        .iter()
        .take(MAX_GRAPH_EDGES)
        .map(String::as_str)
        .collect();
    let mut bounded = format!("build: {}\n\tcargo build\n", at.join(" "));
    for dep in &at {
        bounded.push_str(&format!("{dep}:\n"));
    }
    is(make("make build", &bounded), C::Build, R::CargoBuild);
    // A long self-recursive chain hits the nesting bound, never a loop.
    let nested = "build:\n\tmake build\n";
    is(make("make build", nested), C::Unknown, R::NestingLimit);
}

#[test]
fn just_recipes_trace_their_leaves() {
    let file = "# recipes\nbuild:\n    cargo build\n\ntest: build\n    @cargo test\n\n@lint:\n\t-cargo clippy\n";
    is(just("just build", file), C::Build, R::CargoBuild);
    is(just("just lint", file), C::Lint, R::CargoClippy);
    // DET-010 item 5: a recipe with no dependency.
    is(
        just("just test", "test:\n    cargo test\n"),
        C::Test,
        R::CargoTest,
    );
    is(just("just test", file), C::Unknown, R::UnresolvedCompound);
    is(just("just", file), C::Build, R::CargoBuild);
    let e = R::UnresolvedExpansion;
    let s = R::UnresolvedScript;
    for (contents, reason) in [
        ("mode := 'debug'\nbuild:\n    cargo build\n", e),
        ("build:\n    cargo build --profile {{mode}}\n", e),
        ("build:\n    cargo build $MODE\n", e),
        ("set shell := ['bash', '-c']\nbuild:\n    cargo build\n", e),
        (
            "export RUSTFLAGS := '-D warnings'\nbuild:\n    cargo build\n",
            e,
        ),
        ("build target:\n    cargo build\n", e),
        ("import 'common.just'\nbuild:\n    cargo build\n", s),
        ("mod tools\nbuild:\n    cargo build\n", s),
        ("alias b := build\nbuild:\n    cargo build\n", e),
        ("[linux]\nbuild:\n    cargo build\n", s),
        ("build: (dep 'x')\n    cargo build\n", s),
        (
            "build: a && b\n    cargo build\na:\n    cargo test\nb:\n    cargo test\n",
            s,
        ),
        ("build:\n    #!/usr/bin/env bash\n    cargo build\n", s),
        (
            "build: build2\n    cargo build\nbuild2: build\n    cargo test\n",
            s,
        ),
        ("build:\n    cargo build\nbuild:\n    cargo test\n", s),
        ("    cargo build\nbuild:\n    cargo build\n", s),
        ("build: missing\n    cargo build\n", s),
    ] {
        is(just("just build", contents), C::Unknown, reason);
    }
    is(just("just --justfile x build", file), C::Unknown, s);
    is(just("just mode=release build", file), C::Unknown, e);
    is(classify("just build", &[]), C::Unknown, s);
}

const TASKFILE: &str = "version: '3'\n\ntasks:\n  build:\n    desc: Build everything\n    cmds:\n      - go build ./...\n  test:\n    cmds:\n      - 'go test ./...'\n  check:\n    deps: [lint]\n    cmds:\n      - \"go test ./...\"\n  lint:\n    cmds:\n    - go vet ./...\n  default:\n    deps:\n      - build\n";

#[test]
fn task_targets_trace_their_leaves() {
    is(task("task build", TASKFILE), C::Build, R::GoBuild);
    is(task("task test", TASKFILE), C::Test, R::GoTest);
    is(task("task lint", TASKFILE), C::Lint, R::GoVet);
    is(
        task("task check", TASKFILE),
        C::Unknown,
        R::UnresolvedCompound,
    );
    is(task("task", TASKFILE), C::Build, R::GoBuild);
    is(
        task("task build lint", TASKFILE),
        C::Unknown,
        R::UnresolvedCompound,
    );
    let e = R::UnresolvedExpansion;
    let s = R::UnresolvedScript;
    let base = "version: '3'\ntasks:\n  build:\n";
    for (body, reason) in [
        ("    cmds:\n      - go build {{.CLI_ARGS}}\n", e),
        ("    cmds:\n      - go build $FLAGS\n", e),
        (
            "    vars:\n      MODE: debug\n    cmds:\n      - go build ./...\n",
            e,
        ),
        (
            "    env:\n      CGO: '0'\n    cmds:\n      - go build ./...\n",
            e,
        ),
        ("    dir: sub\n    cmds:\n      - go build ./...\n", s),
        (
            "    sources:\n      - '*.go'\n    cmds:\n      - go build ./...\n",
            s,
        ),
        ("    cmds:\n      - task: lint\n", s),
        ("    cmds:\n      - |\n        go build ./...\n", s),
        ("    cmds:\n      - go build ./... # all\n", s),
        ("    cmds:\n\t- go build ./...\n", s),
        (
            "    deps: [missing]\n    cmds:\n      - go build ./...\n",
            s,
        ),
        ("    deps: [build]\n    cmds:\n      - go build ./...\n", s),
        (
            "    cmds:\n      - go build ./...\n  build:\n    cmds:\n      - go test ./...\n",
            s,
        ),
        ("    cmds:\n      - go build ./...\n     extra: x\n", s),
        ("    cmds:\n", s),
    ] {
        is(
            task("task build", &format!("{base}{body}")),
            C::Unknown,
            reason,
        );
    }
    for (contents, reason) in [
        ("version: '3'\nincludes:\n  docs: ./docs\n", s),
        ("version: '3'\nvars:\n  MODE: debug\n", e),
        ("version: '3'\ndotenv: ['.env']\n", e),
        ("version: '3'\noutput: prefixed\n", s),
        ("version: '3'\ntasks:\n  build: go build ./...\n", s),
        ("- build\n", s),
        ("  build:\n    cmds:\n      - go build ./...\n", s),
    ] {
        is(task("task build", contents), C::Unknown, reason);
    }
    is(task("task build -- -v", TASKFILE), C::Unknown, s);
    is(task("task MODE=release build", TASKFILE), C::Unknown, e);
    is(
        task(
            "task",
            "version: '3'\ntasks:\n  build:\n    cmds:\n      - go build ./...\n",
        ),
        C::Unknown,
        s,
    );
    is(classify("task build", &[]), C::Unknown, s);
}

#[test]
fn graph_recognition_charges_its_work_and_executes_nothing() {
    let argv: Vec<OsString> = ["make", "all"].map(OsString::from).to_vec();
    let files = [file(ProjectFileKind::Makefile, "all:\n\tcargo build\n")];
    let (result, stats) = DEFAULT.analyze_argv(&argv, None, &files);
    is(result, C::Build, R::CargoBuild);
    assert!(stats.max_depth >= 1 && stats.invocations >= 2, "{stats:?}");
    // A huge single file exhausts the work budget rather than looping.
    let huge = "all:\n".to_owned() + &"\tcargo build\n".repeat(4000);
    let refused = make("make all", &huge);
    assert_eq!(refused.classification, C::Unknown);
    assert!(
        matches!(refused.reason, R::WorkLimit | R::InvocationLimit),
        "{refused:?}"
    );
}

#[test]
fn recipe_leaves_ignore_the_outer_invocations_endpoint_facts() {
    // The facts `arcctl exec` captures belong to `make release` itself, not
    // to the `gh` its recipe names: the trace is identical with and without
    // them, and the remote CI dispatch is never local.
    let release =
        "release:\n\tcargo build\n\tgh workflow run release.yml --repo github.com/example/project\n";
    let context = crate::EndpointContext {
        captured_at_ms: 10_000,
        ..Default::default()
    };
    let argv: Vec<OsString> = ["make", "release"].map(OsString::from).to_vec();
    let files = [file(ProjectFileKind::Makefile, release)];
    let (with, _) = crate::locality::analyze_argv_in(&DEFAULT, &argv, &context, 10_000, &files);
    assert_eq!(with, make("make release", release));
    is(with, C::Mixed, R::CompoundMixed);
    let ci = "ci:\n\tcargo build\n\tgo build ./...\n";
    let files = [file(ProjectFileKind::Makefile, ci)];
    let argv: Vec<OsString> = ["make", "ci"].map(OsString::from).to_vec();
    let (with, _) = crate::locality::analyze_argv_in(&DEFAULT, &argv, &context, 10_000, &files);
    is(with, C::Build, R::CompoundLocal);
}
