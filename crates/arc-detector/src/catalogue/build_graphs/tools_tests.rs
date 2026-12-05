//! Rule tests of the Bazel, Buck2, Ninja, Meson and C/C++ recognizers
//! (DET-003 items 71, 73-75, 78-80; DET-010 items 16-19) through the
//! production registry's argv route.
use super::ENTRIES;
use crate::{registry::DEFAULT, Classification, JobClass as C, Locality, Reason as R, Uncertainty};
use std::ffi::OsString;

fn classify(command: &str) -> Classification {
    let argv: Vec<OsString> = command.split(' ').map(OsString::from).collect();
    DEFAULT.classify_argv(&argv)
}

#[track_caller]
fn recognized(command: &str, class: C, reason: R) {
    assert_eq!(
        classify(command),
        Classification {
            classification: class,
            locality: Locality::HostLocal,
            reason,
            uncertainty: Uncertainty::None,
        },
        "{command}"
    );
}

#[track_caller]
fn unknown(command: &str) {
    assert_eq!(
        classify(command),
        Classification {
            classification: C::Unknown,
            locality: Locality::Unknown,
            reason: R::UnresolvedCommand,
            uncertainty: Uncertainty::Observe,
        },
        "{command}"
    );
}

#[test]
fn catalogue_forms_classify_to_their_family_reason() {
    for (command, class, reason) in [
        ("bazel build //...", C::Build, R::BazelBuild),
        ("bazel test //...", C::Test, R::BazelTest),
        ("bazel build -c opt //app:bin", C::Build, R::BazelBuild),
        ("buck2 build //...", C::Build, R::Buck2Build),
        ("buck2 test //...", C::Test, R::Buck2Test),
        ("ninja", C::Build, R::NinjaBuild),
        ("ninja -C build", C::Build, R::NinjaBuild),
        ("ninja -C build -j8 all", C::Build, R::NinjaBuild),
        ("ninja -j 4 -k 0 -v app", C::Build, R::NinjaBuild),
        ("meson compile -C builddir", C::Build, R::MesonBuild),
        ("meson compile", C::Build, R::MesonBuild),
        ("clang -c main.c -o main.o", C::Build, R::ClangBuild),
        ("clang++ -std=c++20 main.cpp", C::Build, R::ClangBuild),
        ("gcc -c main.c -o main.o", C::Build, R::GccBuild),
        ("g++ -I include -o app main.cpp", C::Build, R::GccBuild),
        ("clang-tidy main.c", C::Lint, R::ClangTidyLint),
        (
            "clang-tidy -p build main.c -- -Iinclude",
            C::Lint,
            R::ClangTidyLint,
        ),
        ("cppcheck src", C::Lint, R::CppcheckLint),
        (
            "cppcheck --enable=all -I include src",
            C::Lint,
            R::CppcheckLint,
        ),
        ("/usr/bin/gcc -c main.c", C::Build, R::GccBuild),
    ] {
        recognized(command, class, reason);
    }
}

#[test]
fn reporting_tool_modes_and_unclaimed_binaries_are_unknown() {
    for command in [
        // DET-003 item 78: an arbitrary GoogleTest binary has no family.
        "./build/unit_tests",
        "./build/unit_tests --gtest_filter=Suite.*",
        "bazel run //app",
        "bazel query //...",
        "bazel build --help",
        "buck2 run //app",
        "bazel",
        "ninja -t clean",
        "ninja -n",
        "ninja --version",
        "ninja -C",
        "ninja -jx",
        "meson setup builddir",
        "meson compile --clean",
        "meson compile --help",
        "clang",
        "clang --version",
        "gcc -dumpversion",
        "gcc -print-search-dirs",
        "clang -### -c main.c",
        "gcc -o main.o",
        "clang-tidy --list-checks",
        "clang-tidy -- main.c",
        "clang-tidy --version",
        "cppcheck",
        "cppcheck --errorlist",
        "cppcheck --version",
    ] {
        unknown(command);
    }
}

#[test]
fn lane_b_entries_claim_only_their_heads() {
    let families: Vec<_> = ENTRIES.iter().map(|entry| entry.family).collect();
    assert_eq!(
        families,
        [
            "make",
            "just",
            "task",
            "bazel",
            "buck2",
            "ninja",
            "meson",
            "clang",
            "gcc",
            "clang-tidy",
            "cppcheck"
        ]
    );
    for entry in ENTRIES {
        for reason in entry.vocabulary {
            let class = crate::catalogue::vocabulary::class_of(*reason);
            assert!(class.is_some(), "{} {reason:?}", entry.family);
        }
    }
    assert!(DEFAULT.conflicts().is_empty());
    for (command, family) in [
        ("make", "make"),
        ("just build", "just"),
        ("task test", "task"),
        ("bazel test //...", "bazel"),
        ("meson compile", "meson"),
    ] {
        let words: Vec<String> = command.split(' ').map(str::to_owned).collect();
        assert_eq!(DEFAULT.claim(&words).map(|e| e.family), Some(family));
    }
    let words: Vec<String> = ["meson", "test"].map(str::to_owned).to_vec();
    assert!(DEFAULT.claim(&words).is_none());
}
