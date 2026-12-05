//! Lane A rule tests: every closing-list form through the production
//! registry, the refusals of each grammar, budget charging and the
//! registry invariants for this slice.
use super::ENTRIES;
use crate::{registry::DEFAULT, Classification, JobClass as C, Locality, Reason as R, Uncertainty};
use std::ffi::OsString;

fn classify(command: &str) -> Classification {
    let argv: Vec<OsString> = command.split(' ').map(OsString::from).collect();
    DEFAULT.classify_argv(&argv)
}

#[track_caller]
fn local(command: &str, class: C, reason: R) {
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
fn unknown(command: &str, reason: R) {
    let result = classify(command);
    assert_eq!(
        (result.classification, result.reason, result.uncertainty),
        (C::Unknown, reason, Uncertainty::Observe),
        "{command}"
    );
    assert_eq!(result.locality, Locality::Unknown, "{command}");
}

/// Every Lane A form of the DET-003 closing list (items 31-33, 35, 39,
/// 41, 43-64, 66, 68, 69, 81-85), except `go install`, which the frozen
/// core Go grammar refuses before a lane entry is consulted (see
/// `go_install_recognizer_is_build_go_install`).
pub(crate) const CLOSING_LIST: &[(&str, C, R)] = &[
    ("cargo check", C::Build, R::CargoCheck),
    ("cargo doc", C::Build, R::CargoDoc),
    ("cargo package", C::Build, R::CargoPackage),
    ("cargo nextest run", C::Test, R::CargoNextest),
    ("gotestsum", C::Test, R::GotestsumTest),
    ("golangci-lint run", C::Lint, R::GolangciLint),
    ("staticcheck ./...", C::Lint, R::StaticcheckLint),
    ("gradle build", C::Build, R::GradleBuild),
    ("mvn package", C::Build, R::MavenBuild),
    ("mvn compile", C::Build, R::MavenBuild),
    ("gradle test", C::Test, R::GradleTest),
    ("mvn test", C::Test, R::MavenTest),
    ("gradle checkstyleMain", C::Lint, R::GradleLint),
    ("mvn checkstyle:check", C::Lint, R::MavenLint),
    ("gradle spotbugsMain", C::Lint, R::GradleLint),
    ("mvn spotbugs:check", C::Lint, R::MavenLint),
    ("./gradlew assemble", C::Build, R::GradleBuild),
    ("./gradlew assembleDebug", C::Build, R::GradleBuild),
    ("./gradlew bundleRelease", C::Build, R::GradleBuild),
    ("./gradlew compileKotlin", C::Build, R::GradleBuild),
    ("./gradlew test", C::Test, R::GradleTest),
    ("./gradlew testDebugUnitTest", C::Test, R::GradleTest),
    ("./gradlew connectedAndroidTest", C::Test, R::GradleTest),
    ("detekt", C::Lint, R::DetektLint),
    ("ktlint", C::Lint, R::KtlintLint),
    ("./gradlew lint", C::Lint, R::GradleLint),
    ("xcodebuild build -scheme App", C::Build, R::XcodebuildBuild),
    ("xcodebuild test -scheme App", C::Test, R::XcodebuildTest),
    ("swiftlint", C::Lint, R::SwiftlintLint),
    ("swiftformat --lint .", C::Lint, R::SwiftformatLint),
    ("dotnet build", C::Build, R::DotnetBuild),
    ("msbuild App.sln", C::Build, R::MsbuildBuild),
    ("dotnet publish", C::Build, R::DotnetBuild),
    ("dotnet test", C::Test, R::DotnetTest),
    ("dotnet format --verify-no-changes", C::Lint, R::DotnetLint),
];

#[test]
fn every_closing_list_form_classifies_through_the_registry() {
    for (command, class, reason) in CLOSING_LIST {
        local(command, *class, *reason);
        let claimed = DEFAULT
            .claim(&command.split(' ').map(str::to_owned).collect::<Vec<_>>())
            .unwrap_or_else(|| panic!("{command} is unclaimed"));
        assert!(claimed.vocabulary.contains(reason), "{command}");
        assert_eq!(
            crate::catalogue::vocabulary::class_of(*reason),
            Some(*class)
        );
    }
}

#[test]
fn go_install_recognizer_is_build_go_install() {
    let words: Vec<String> = ["go", "install", "./..."].map(str::to_owned).to_vec();
    let mut budget = crate::budget::Budget::default();
    let mut cx = crate::registry::Context {
        budget: &mut budget,
        registry: &DEFAULT,
        endpoint: None,
        files: &[],
        depth: 0,
    };
    assert_eq!(
        (super::toolchains::GO_INSTALL.recognize)(&words, &mut cx),
        Ok(Classification::recognized(C::Build, R::GoInstall))
    );
    assert!(budget.work > 0, "every word is charged");
}

#[test]
fn task_prefixes_project_paths_and_options_follow_the_tool_grammar() {
    for (command, class, reason) in [
        ("./gradlew :app:assembleRelease", C::Build, R::GradleBuild),
        ("./gradlew clean build --offline", C::Build, R::GradleBuild),
        (
            "gradle -p sub --console plain build",
            C::Build,
            R::GradleBuild,
        ),
        (
            "gradle test --tests com.example.FooTest",
            C::Test,
            R::GradleTest,
        ),
        ("gradle build -x test", C::Build, R::GradleBuild),
        (
            "./gradlew connectedDebugAndroidTest",
            C::Test,
            R::GradleTest,
        ),
        ("./gradlew lintDebug", C::Lint, R::GradleLint),
        (
            "gradle -Dorg.gradle.debug=true checkstyleTest",
            C::Lint,
            R::GradleLint,
        ),
        (
            "./mvnw -B -o clean package -DskipTests",
            C::Build,
            R::MavenBuild,
        ),
        ("mvn -pl core -am install", C::Build, R::MavenBuild),
        ("mvn -T 4 test", C::Test, R::MavenTest),
        (
            "detekt --input src --config detekt.yml",
            C::Lint,
            R::DetektLint,
        ),
        ("ktlint src/**/*.kt", C::Lint, R::KtlintLint),
        (
            "dotnet test App.Tests.csproj --no-build",
            C::Test,
            R::DotnetTest,
        ),
        (
            "dotnet publish -c Release -r osx-arm64",
            C::Build,
            R::DotnetBuild,
        ),
        ("dotnet format", C::Lint, R::DotnetLint),
        (
            "msbuild App.sln -t:Rebuild -p:Configuration=Release",
            C::Build,
            R::MsbuildBuild,
        ),
        ("msbuild", C::Build, R::MsbuildBuild),
        (
            "xcodebuild -scheme App -destination platform=macOS build",
            C::Build,
            R::XcodebuildBuild,
        ),
        ("xcodebuild -scheme App", C::Build, R::XcodebuildBuild),
        (
            "xcodebuild clean test -scheme App",
            C::Test,
            R::XcodebuildTest,
        ),
        (
            "xcodebuild test-without-building -scheme App",
            C::Test,
            R::XcodebuildTest,
        ),
        (
            "xcodebuild build CODE_SIGNING_ALLOWED=NO",
            C::Build,
            R::XcodebuildBuild,
        ),
        ("swiftlint lint --strict Sources", C::Lint, R::SwiftlintLint),
        (
            "swiftlint analyze --compiler-log-path build.log",
            C::Lint,
            R::SwiftlintLint,
        ),
        (
            "cargo check --workspace --all-targets",
            C::Build,
            R::CargoCheck,
        ),
        ("cargo doc --no-deps", C::Build, R::CargoDoc),
        ("cargo nextest r --workspace", C::Test, R::CargoNextest),
        (
            "gotestsum --format testname -- -run TestX ./...",
            C::Test,
            R::GotestsumTest,
        ),
        ("golangci-lint run --fix ./...", C::Lint, R::GolangciLint),
        ("staticcheck -checks all ./...", C::Lint, R::StaticcheckLint),
    ] {
        local(command, class, reason);
    }
}

#[test]
fn watch_help_dry_run_unknown_tasks_and_other_subcommands_stay_unknown() {
    for command in [
        "gradle",
        "gradle --continuous test",
        "./gradlew -t build",
        "./gradlew --dry-run build",
        "./gradlew --help",
        "./gradlew bootRun",
        "./gradlew tasks",
        "./gradlew testClasses",
        "./gradlew installDebug",
        "./gradlew clean",
        "gradle build -x",
        "mvn",
        "mvn clean",
        "mvn deploy",
        "mvn verify",
        "mvn --version",
        "mvn exec:java",
        "detekt --generate-config",
        "ktlint installGitPreCommitHook",
        "ktlint --version",
        "dotnet run",
        "dotnet watch test",
        "dotnet build --help",
        "dotnet",
        "msbuild -t:Test",
        "msbuild /t:Clean",
        "msbuild -preprocess:out.xml",
        "msbuild -version",
        "xcodebuild -list",
        "xcodebuild -showBuildSettings",
        "xcodebuild archive -scheme App",
        "xcodebuild analyze -scheme App",
        "xcodebuild -scheme",
        "swiftlint rules",
        "swiftlint version",
        "swiftformat .",
        "swiftformat --lint --help",
        "cargo doc --open",
        "cargo package --list",
        "cargo nextest list",
        "cargo nextest",
        "cargo check --help",
        "gotestsum --watch",
        "gotestsum --raw-command -- go test ./...",
        "gotestsum tool slowest",
        "golangci-lint",
        "golangci-lint linters",
        "golangci-lint run --help",
        "staticcheck -explain SA1000",
        "staticcheck -version",
    ] {
        unknown(command, R::UnresolvedCommand);
    }
}

#[test]
fn tasks_of_different_classes_in_one_invocation_are_an_unresolved_compound() {
    for command in [
        "./gradlew assembleDebug lint",
        "./gradlew build test",
        "mvn compile test",
        "mvn package checkstyle:check",
        "xcodebuild build test -scheme App",
    ] {
        unknown(command, R::UnresolvedCompound);
    }
}

#[test]
fn product_names_without_a_separate_invocation_are_unregistered() {
    // Error Prone is a `javac` plugin and the .NET analyzers run inside the
    // compiler; neither has an invocation of its own, so their names are
    // simply unregistered heads.
    for command in ["error-prone", "errorprone", "analyzers", "javac"] {
        unknown(command, R::UnresolvedCommand);
    }
}

#[test]
fn lane_entries_add_no_registry_conflict_and_only_catalogue_vocabulary() {
    assert!(DEFAULT.conflicts().is_empty(), "{:?}", DEFAULT.conflicts());
    let mut families = std::collections::BTreeSet::new();
    for entry in ENTRIES {
        assert!(families.insert(entry.family), "{}", entry.family);
        assert!(!entry.vocabulary.is_empty(), "{}", entry.family);
        for reason in entry.vocabulary {
            assert!(
                crate::catalogue::vocabulary::class_of(*reason).is_some(),
                "{}: {reason:?}",
                entry.family
            );
        }
    }
    // The classify route keeps the daemon's result for shell-decided
    // families; these lane families must not reuse such a family name.
    for name in [
        "cargo",
        "go",
        "bun-test",
        "bun-scripts",
        "gh",
        "ssh",
        "docker",
    ] {
        assert!(!families.contains(name), "{name}");
    }
}

#[test]
fn recognition_is_charged_and_refuses_an_exhausted_budget() {
    let argv: Vec<OsString> = ["./gradlew", "assembleDebug"].map(OsString::from).to_vec();
    let (result, stats) = DEFAULT.analyze_argv(&argv, None, &[]);
    assert_eq!(result.reason, R::GradleBuild);
    assert!(stats.work > "assembleDebug".len());

    let long = format!("gradle {}", vec!["build"; 1000].join(" "));
    let result = classify(&long);
    assert_eq!(
        result.reason,
        R::GradleBuild,
        "a bounded repeat stays one class"
    );

    let huge = format!("gradle {}", "a".repeat(crate::MAX_WORK));
    let result = classify(&huge);
    assert_eq!(result.classification, C::Unknown);
}
