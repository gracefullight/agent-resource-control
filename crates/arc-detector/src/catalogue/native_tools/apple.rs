//! Swift/iOS (SRS L691): `xcodebuild` build and test actions, `swiftlint`
//! and SwiftFormat lint (`swiftformat --lint`, the lint mode its
//! documentation names). `swift build` and `swift test` stay with the core
//! SwiftPM family.
use super::{arguments, recognized, unresolved, Tasks};
use crate::{
    registry::{Context, Entry},
    Classification, JobClass as C, Reason as R,
};

pub(super) const XCODEBUILD: Entry = Entry {
    family: "xcodebuild",
    heads: &["xcodebuild"],
    subcommands: &[],
    recognize: xcodebuild,
    vocabulary: &[R::XcodebuildBuild, R::XcodebuildTest],
};
pub(super) const SWIFTLINT: Entry = Entry {
    family: "swiftlint",
    heads: &["swiftlint"],
    subcommands: &[],
    recognize: swiftlint,
    vocabulary: &[R::SwiftlintLint],
};
pub(super) const SWIFTFORMAT: Entry = Entry {
    family: "swiftformat",
    heads: &["swiftformat"],
    subcommands: &[],
    recognize: swiftformat,
    vocabulary: &[R::SwiftformatLint],
};

/// xcodebuild options whose value is the next word.
const XCODE_VALUES: &[&str] = &[
    "-project",
    "-workspace",
    "-scheme",
    "-target",
    "-configuration",
    "-sdk",
    "-arch",
    "-destination",
    "-destination-timeout",
    "-derivedDataPath",
    "-resultBundlePath",
    "-xcconfig",
    "-testPlan",
    "-only-testing",
    "-skip-testing",
    "-toolchain",
    "-jobs",
    "-xctestrun",
    "-testProductsPath",
    "-clonedSourcePackagesDirPath",
    "-packageCachePath",
    "-parallel-testing-worker-count",
    "-maximum-concurrent-test-device-destinations",
    "-maximum-concurrent-test-simulator-destinations",
    "-test-iterations",
    "-retry-tests-on-failure",
];
/// Informational modes and actions that never build or test.
const XCODE_REFUSED: &[&str] = &[
    "-list",
    "-showsdks",
    "-showBuildSettings",
    "-showdestinations",
    "-showTestPlans",
    "-version",
    "-help",
    "-usage",
    "-license",
    "-checkFirstLaunchStatus",
    "-runFirstLaunch",
    "-exportArchive",
    "-exportLocalizations",
    "-importLocalizations",
    "-create-xcframework",
    "-resolvePackageDependencies",
];

fn xcode_action(action: &str) -> Result<Option<(C, R)>, ()> {
    Ok(Some(match action {
        "clean" => return Ok(None),
        "build" | "build-for-testing" => (C::Build, R::XcodebuildBuild),
        "test" | "test-without-building" => (C::Test, R::XcodebuildTest),
        _ => return Err(()),
    }))
}

fn xcodebuild(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let mut actions = Tasks::default();
    let (mut named, mut at) = (false, 0);
    while let Some(word) = args.get(at) {
        at += 1;
        if XCODE_REFUSED.contains(&word.as_str()) || word.is_empty() {
            return Ok(unresolved());
        }
        if word.starts_with('-') {
            if XCODE_VALUES.contains(&word.as_str()) {
                if args.get(at).is_none_or(|value| value.is_empty()) {
                    return Ok(unresolved());
                }
                at += 1;
            }
            continue;
        }
        // A build setting assignment (`CODE_SIGNING_ALLOWED=NO`).
        if word.contains('=') {
            continue;
        }
        named = true;
        match xcode_action(word) {
            Ok(action) => actions.add(action),
            Err(()) => actions.reject(),
        }
    }
    // `build` is the documented default action.
    if !named {
        actions.add(Some((C::Build, R::XcodebuildBuild)));
    }
    Ok(actions.result())
}

const HELP: &[&str] = &["-h", "--help", "--version", "help", "version"];

/// SwiftLint subcommands other than `lint` and `analyze`.
const SWIFTLINT_OTHER: &[&str] = &["rules", "generate-docs", "baseline", "reporters"];

fn swiftlint(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let subcommand = args.iter().find(|word| !word.starts_with('-'));
    Ok(
        if args.iter().any(|word| HELP.contains(&word.as_str()))
            || subcommand.is_some_and(|word| SWIFTLINT_OTHER.contains(&word.as_str()))
        {
            unresolved()
        } else {
            recognized(C::Lint, R::SwiftlintLint)
        },
    )
}

fn swiftformat(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let refused = |word: &String| HELP.contains(&word.as_str()) || word == "--inferoptions";
    Ok(
        if !args.iter().any(|word| word == "--lint") || args.iter().any(refused) {
            unresolved()
        } else {
            recognized(C::Lint, R::SwiftformatLint)
        },
    )
}
