//! JVM and Kotlin/Android (SRS L689-L690): Gradle and the Gradle wrapper,
//! Maven and its wrapper, detekt and ktlint.
//!
//! Gradle tasks are classified by name, with the task-name prefix rule of
//! the SRS wildcards (`assemble*`, `bundle*`, `test*`): a prefix matches the
//! bare name or the name followed by an upper-case word (`assembleDebug`,
//! `testDebugUnitTest`). A project path (`:app:assembleDebug`) is stripped.
//! Checkstyle, SpotBugs and Android Lint map to their documented tasks
//! (`checkstyleMain`, `spotbugsMain`, `lint`) and Maven goals
//! (`checkstyle:check`, `spotbugs:check`).
use super::{arguments, prefixed, recognized, unresolved, Tasks};
use crate::{
    registry::{Context, Entry},
    Classification, JobClass as C, Reason as R,
};

pub(super) const GRADLE: Entry = Entry {
    family: "gradle",
    heads: &["gradle", "gradlew"],
    subcommands: &[],
    recognize: gradle,
    vocabulary: &[R::GradleBuild, R::GradleTest, R::GradleLint],
};
pub(super) const MAVEN: Entry = Entry {
    family: "maven",
    heads: &["mvn", "mvnw"],
    subcommands: &[],
    recognize: maven,
    vocabulary: &[R::MavenBuild, R::MavenTest, R::MavenLint],
};
pub(super) const DETEKT: Entry = Entry {
    family: "detekt",
    heads: &["detekt", "detekt-cli"],
    subcommands: &[],
    recognize: detekt,
    vocabulary: &[R::DetektLint],
};
pub(super) const KTLINT: Entry = Entry {
    family: "ktlint",
    heads: &["ktlint"],
    subcommands: &[],
    recognize: ktlint,
    vocabulary: &[R::KtlintLint],
};

/// Gradle options whose value is the next word.
const GRADLE_VALUES: &[&str] = &[
    "-p",
    "--project-dir",
    "-b",
    "--build-file",
    "-c",
    "--settings-file",
    "-g",
    "--gradle-user-home",
    "-I",
    "--init-script",
    "-x",
    "--exclude-task",
    "--include-build",
    "--project-cache-dir",
    "--console",
    "--warning-mode",
    "--priority",
    "--tests",
    "-D",
    "-P",
    "-F",
    "--dependency-verification",
];
/// Gradle modes that never run the named tasks' job kind.
const GRADLE_REFUSED: &[&str] = &[
    "-t",
    "--continuous",
    "-m",
    "--dry-run",
    "-h",
    "-?",
    "--help",
    "-v",
    "--version",
    "--status",
    "--stop",
    "--foreground",
    "--",
];

fn gradle_task(path: &str) -> Result<Option<(C, R)>, ()> {
    let name = path.rsplit(':').next().unwrap_or_default();
    let build = (C::Build, R::GradleBuild);
    let test = (C::Test, R::GradleTest);
    let lint = (C::Lint, R::GradleLint);
    Ok(Some(match name {
        "clean" => return Ok(None),
        "build" | "compileKotlin" | "compileJava" => build,
        "detekt" | "ktlintCheck" => lint,
        _ if prefixed(name, "assemble") || prefixed(name, "bundle") => build,
        _ if prefixed(name, "compile") && !name.ends_with("Classes") => build,
        _ if prefixed(name, "test") && !name.ends_with("Classes") => test,
        _ if name.starts_with("connected") && name.ends_with("AndroidTest") => test,
        _ if prefixed(name, "lint")
            || prefixed(name, "checkstyle")
            || prefixed(name, "spotbugs") =>
        {
            lint
        }
        _ => return Err(()),
    }))
}

fn gradle(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let mut tasks = Tasks::default();
    let mut at = 0;
    while let Some(word) = args.get(at) {
        at += 1;
        if GRADLE_REFUSED.contains(&word.as_str()) || word.is_empty() {
            return Ok(unresolved());
        }
        if word.starts_with('-') {
            if GRADLE_VALUES.contains(&word.as_str()) {
                if args.get(at).is_none_or(|value| value.is_empty()) {
                    return Ok(unresolved());
                }
                at += 1;
            }
            continue;
        }
        match gradle_task(word) {
            Ok(task) => tasks.add(task),
            Err(()) => tasks.reject(),
        }
    }
    Ok(tasks.result())
}

/// Maven options whose value is the next word.
const MAVEN_VALUES: &[&str] = &[
    "-f",
    "--file",
    "-s",
    "--settings",
    "-gs",
    "--global-settings",
    "-t",
    "--toolchains",
    "-gt",
    "--global-toolchains",
    "-pl",
    "--projects",
    "-rf",
    "--resume-from",
    "-T",
    "--threads",
    "-P",
    "--activate-profiles",
    "-D",
    "--define",
    "-l",
    "--log-file",
    "-b",
    "--builder",
];
const MAVEN_REFUSED: &[&str] = &[
    "-h",
    "--help",
    "-v",
    "--version",
    "-emp",
    "--encrypt-master-password",
    "-ep",
    "--encrypt-password",
    "--",
];

fn maven_goal(goal: &str) -> Result<Option<(C, R)>, ()> {
    Ok(Some(match goal {
        "clean" => return Ok(None),
        "compile" | "test-compile" | "package" | "install" => (C::Build, R::MavenBuild),
        "test" => (C::Test, R::MavenTest),
        "checkstyle:check" | "spotbugs:check" => (C::Lint, R::MavenLint),
        _ => return Err(()),
    }))
}

fn maven(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let mut goals = Tasks::default();
    let mut at = 0;
    while let Some(word) = args.get(at) {
        at += 1;
        if MAVEN_REFUSED.contains(&word.as_str()) || word.is_empty() {
            return Ok(unresolved());
        }
        if word.starts_with('-') {
            if MAVEN_VALUES.contains(&word.as_str()) {
                if args.get(at).is_none_or(|value| value.is_empty()) {
                    return Ok(unresolved());
                }
                at += 1;
            }
            continue;
        }
        match maven_goal(word) {
            Ok(goal) => goals.add(goal),
            Err(()) => goals.reject(),
        }
    }
    Ok(goals.result())
}

const HELP: &[&str] = &["-h", "--help", "-v", "-V", "--version"];

fn detekt(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let refused = |word: &String| {
        HELP.contains(&word.as_str()) || matches!(word.as_str(), "-gc" | "--generate-config")
    };
    Ok(if args.iter().any(refused) {
        unresolved()
    } else {
        recognized(C::Lint, R::DetektLint)
    })
}

/// ktlint's non-lint subcommands (install hooks, write an editor config).
const KTLINT_SUBCOMMANDS: &[&str] = &[
    "installGitPreCommitHook",
    "installGitPrePushHook",
    "generateEditorConfig",
    "printAST",
];

fn ktlint(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let subcommand = args.iter().find(|word| !word.starts_with('-'));
    Ok(
        if args.iter().any(|word| HELP.contains(&word.as_str()))
            || subcommand.is_some_and(|word| KTLINT_SUBCOMMANDS.contains(&word.as_str()))
        {
            unresolved()
        } else {
            recognized(C::Lint, R::KtlintLint)
        },
    )
}
