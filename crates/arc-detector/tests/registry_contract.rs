//! DET-013 registry contract: lookup by family entry, extension without core
//! edits, unregistered heads, unique claims and the catalogue vocabulary.
use arc_detector::{
    catalogue::vocabulary::{class_of, classifications, VOCABULARY},
    registry::{Context, Entry, Registry, CORE, DEFAULT},
    scripts::cache::{ProjectFile, ProjectFileKind},
    Classification, JobClass, Locality, Reason, Uncertainty,
};
use std::ffi::OsString;

fn argv(command: &str) -> Vec<OsString> {
    command.split(' ').map(OsString::from).collect()
}
fn words(command: &str) -> Vec<String> {
    command.split(' ').map(str::to_owned).collect()
}

#[test]
fn every_existing_family_resolves_through_the_registry_unchanged() {
    for (command, family, class, reason) in [
        ("go build ./...", "go", JobClass::Build, Reason::GoBuild),
        ("go test ./...", "go", JobClass::Test, Reason::GoTest),
        ("go vet ./...", "go", JobClass::Lint, Reason::GoVet),
        (
            "swift build",
            "swiftpm",
            JobClass::Build,
            Reason::SwiftBuild,
        ),
        ("swift test", "swiftpm", JobClass::Test, Reason::SwiftTest),
        (
            "cmake --build build",
            "cmake",
            JobClass::Build,
            Reason::CmakeBuild,
        ),
        ("ctest", "ctest", JobClass::Test, Reason::Ctest),
        ("cargo build", "cargo", JobClass::Build, Reason::CargoBuild),
        ("cargo test", "cargo", JobClass::Test, Reason::CargoTest),
        ("cargo clippy", "cargo", JobClass::Lint, Reason::CargoClippy),
        (
            "cargo fmt --check",
            "cargo",
            JobClass::Lint,
            Reason::CargoFmt,
        ),
        ("pytest", "pytest", JobClass::Test, Reason::PythonPytest),
        (
            "python -m pytest",
            "python",
            JobClass::Test,
            Reason::PythonPytest,
        ),
        (
            "python3 -m unittest",
            "python",
            JobClass::Test,
            Reason::PythonUnittest,
        ),
        ("bun test", "bun-test", JobClass::Test, Reason::BunTest),
        ("gh run view", "gh", JobClass::RemoteCi, Reason::GhRunView),
    ] {
        let claimed = DEFAULT.claim(&words(command)).expect(command);
        assert_eq!(claimed.family, family, "{command}");
        assert!(claimed.vocabulary.contains(&reason), "{command}");
        let result = DEFAULT.classify_argv(&argv(command));
        assert_eq!(
            (result.classification, result.reason),
            (class, reason),
            "{command}"
        );
        // The registry route and the public syntax-only API agree exactly.
        assert_eq!(
            DEFAULT.analyze_argv(&argv(command), None, &[]),
            arc_detector::analyze_argv(&argv(command)),
            "{command}"
        );
    }
    // A Bun script needs package metadata: the syntax-only route keeps
    // UNRESOLVED_SCRIPT, and the resolver family is still registered.
    assert_eq!(
        DEFAULT.claim(&words("bun run test")).unwrap().family,
        "bun-scripts"
    );
    assert_eq!(
        DEFAULT.classify_argv(&argv("bun run test")).reason,
        Reason::UnresolvedScript
    );
}

fn frob(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    Ok(match words.get(1) {
        Some(verb) if cx.eq(verb, "build")? => {
            Classification::recognized(JobClass::Build, Reason::GradleBuild)
        }
        _ => Classification::unresolved(Reason::UnresolvedCommand),
    })
}
fn cargo_check(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    Ok(match words.get(1) {
        Some(verb) if cx.eq(verb, "check")? => {
            Classification::recognized(JobClass::Build, Reason::CargoCheck)
        }
        _ => Classification::unresolved(Reason::UnresolvedExpansion),
    })
}
/// A test-only graph family: the recipe of the requested target, read from
/// the captured project file, is classified leaf by leaf by the core.
fn graph(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    let target = format!("{}:", words.get(1).ok_or(Reason::UnresolvedScript)?);
    let recipe: Vec<String> = cx
        .project_file(ProjectFileKind::Makefile)
        .ok_or(Reason::UnresolvedScript)?
        .contents
        .lines()
        .skip_while(|line| *line != target)
        .skip(1)
        .take_while(|line| line.starts_with('\t'))
        .map(|line| line.trim().to_owned())
        .collect();
    let mut leaves = Vec::new();
    for line in &recipe {
        leaves.extend(cx.classify_line(line)?);
    }
    cx.aggregate(&leaves)
}

const EXTRA: [Entry; 3] = [
    Entry {
        family: "test-frob",
        heads: &["frobtool"],
        subcommands: &[],
        recognize: frob,
        vocabulary: &[Reason::GradleBuild],
    },
    Entry {
        family: "test-cargo-check",
        heads: &["cargo"],
        subcommands: &["check", "frob"],
        recognize: cargo_check,
        vocabulary: &[Reason::CargoCheck],
    },
    Entry {
        family: "test-graph",
        heads: &["fixturemake"],
        subcommands: &[],
        recognize: graph,
        vocabulary: &[],
    },
];

#[test]
fn a_registered_entry_classifies_its_tool_without_core_edits() {
    let lanes: [&[Entry]; 1] = [&EXTRA];
    let registry = Registry::new(&lanes);
    let built = registry.classify_argv(&argv("frobtool build"));
    assert_eq!(
        built,
        Classification {
            classification: JobClass::Build,
            locality: Locality::HostLocal,
            reason: Reason::GradleBuild,
            uncertainty: Uncertainty::None,
        }
    );
    // A claimed unowned head decides its own UNKNOWN.
    assert_eq!(
        registry.classify_argv(&argv("frobtool run")).reason,
        Reason::UnresolvedCommand
    );
    // A core head offers only the forms it leaves UNKNOWN; a lane UNKNOWN
    // never replaces the core family's own result.
    assert_eq!(
        registry.classify_argv(&argv("cargo check")).reason,
        Reason::CargoCheck
    );
    assert_eq!(
        registry.classify_argv(&argv("cargo frob")),
        DEFAULT.classify_argv(&argv("cargo frob"))
    );
    assert_eq!(
        registry.classify_argv(&argv("cargo build")).reason,
        Reason::CargoBuild
    );
    // Recipe leaves are classified by the core through the context.
    let file = |contents: &str| ProjectFile {
        kind: ProjectFileKind::Makefile,
        name: "Makefile".into(),
        contents: contents.into(),
    };
    let one = [file("test:\n\tcargo test\n")];
    let same = [file("ci:\n\tcargo build\n\tgo build ./...\n")];
    let mixed = [file("deploy:\n\tcargo build && gh run view\n")];
    let unknown = [file("ci:\n\tcargo clippy\n\tgo test ./...\n")];
    for (files, target, class, reason) in [
        (&one, "test", JobClass::Test, Reason::CargoTest),
        (&same, "ci", JobClass::Build, Reason::CompoundLocal),
        (&mixed, "deploy", JobClass::Mixed, Reason::CompoundMixed),
        (
            &unknown,
            "ci",
            JobClass::Unknown,
            Reason::UnresolvedCompound,
        ),
    ] {
        let (result, stats) =
            registry.analyze_argv(&argv(&format!("fixturemake {target}")), None, files);
        assert_eq!((result.classification, result.reason), (class, reason));
        assert!(stats.max_depth >= 1, "{stats:?}");
    }
    // Without a captured file the family refuses: UNKNOWN/OBSERVE.
    let refused = registry.classify_argv(&argv("fixturemake test"));
    assert_eq!(refused.reason, Reason::UnresolvedScript);
    assert_eq!(refused.uncertainty, Uncertainty::Observe);
    // The production registry does not know the test-only heads.
    assert_eq!(
        DEFAULT
            .classify_argv(&argv("frobtool build"))
            .classification,
        JobClass::Unknown
    );
}

#[test]
fn an_unregistered_tool_is_unknown_observe() {
    for command in ["frobnicate build", "frobnicate"] {
        assert!(DEFAULT.claim(&words(command)).is_none(), "{command}");
        assert!(!DEFAULT.claims_program("frobnicate"));
        let result = DEFAULT.classify_argv(&argv(command));
        assert_eq!(
            result,
            Classification {
                classification: JobClass::Unknown,
                locality: Locality::Unknown,
                reason: Reason::UnresolvedCommand,
                uncertainty: Uncertainty::Observe,
            },
            "{command}"
        );
    }
}

#[test]
fn no_two_entries_claim_the_same_head_and_key() {
    assert_eq!(DEFAULT.conflicts(), Vec::new());
    let mut families: Vec<_> = DEFAULT.entries().map(|e| e.family).collect();
    let count = families.len();
    families.sort_unstable();
    families.dedup();
    assert_eq!(families.len(), count, "family ids are unique");
    // The check itself detects a duplicate key and an all-forms overlap.
    const CLASH: [Entry; 2] = [
        Entry {
            family: "clash-go",
            heads: &["go"],
            subcommands: &["build"],
            recognize: frob,
            vocabulary: &[],
        },
        Entry {
            family: "clash-swift",
            heads: &["swift"],
            subcommands: &[],
            recognize: frob,
            vocabulary: &[],
        },
    ];
    let lanes: [&[Entry]; 1] = [&CLASH];
    assert_eq!(
        Registry::new(&lanes).conflicts(),
        vec![("go", "build"), ("swift", "")]
    );
}

#[test]
fn every_vocabulary_row_is_consistent_with_a_valid_legacy_projection() {
    let mut reasons: Vec<_> = VOCABULARY.iter().map(|(r, _)| format!("{r:?}")).collect();
    reasons.sort();
    reasons.dedup();
    assert_eq!(
        reasons.len(),
        VOCABULARY.len(),
        "each reason is declared once"
    );
    for record in classifications() {
        let (class, reason) = (record.classification, record.reason);
        assert!(record.is_consistent(), "{record:?}");
        assert!(record.is_catalogue_tool() && !record.is_native_tool());
        assert_eq!(class_of(reason), Some(class));
        assert!(matches!(
            class,
            JobClass::Build | JobClass::Test | JobClass::Lint | JobClass::Typecheck
        ));
        assert_eq!(record.locality, Locality::HostLocal);
        assert!(!arc_detector::native::CLASSIFICATIONS.contains(&record));
        // Any other class with this reason is inconsistent.
        let mut forged = record;
        forged.classification = if class == JobClass::Build {
            JobClass::Test
        } else {
            JobClass::Build
        };
        assert!(!forged.is_consistent(), "{forged:?}");
        // Protocol-1: existing vocabulary only, as for native tools.
        let legacy = record.legacy();
        assert!(legacy.is_consistent() && !legacy.is_catalogue_tool());
        assert_eq!(legacy.reason, Reason::UnresolvedCommand);
        assert_eq!(legacy.legacy(), legacy);
        // Pre-v2 diagnostics readers: same class and locality, existing reason.
        let shown = record.catalogue_projection();
        assert!(shown.is_consistent() && !shown.is_catalogue_tool());
        assert_eq!(
            (shown.classification, shown.locality, shown.reason),
            (class, Locality::HostLocal, Reason::CompoundLocal)
        );
        assert_eq!(shown.catalogue_projection(), shown);
        // The additive wire form round-trips.
        let wire = serde_json::to_value(record).unwrap();
        assert_eq!(
            serde_json::from_value::<Classification>(wire).unwrap(),
            record
        );
    }
    // Core vocabularies are existing reasons, never catalogue reasons.
    for entry in CORE {
        assert!(entry.vocabulary.iter().all(|r| class_of(*r).is_none()));
    }
    // Lane vocabularies are declared catalogue reasons.
    for entry in DEFAULT.entries().skip(CORE.len()) {
        assert!(
            entry.vocabulary.iter().all(|r| class_of(*r).is_some()),
            "{}",
            entry.family
        );
    }
    let typecheck: Vec<_> = VOCABULARY
        .iter()
        .filter(|(_, c)| *c == JobClass::Typecheck)
        .map(|(r, _)| *r)
        .collect();
    assert_eq!(
        typecheck,
        [Reason::TscNoemit, Reason::Mypy, Reason::Pyright]
    );
}

fn go_frob(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    Ok(match words.get(2) {
        Some(arg) if cx.eq(arg, "known")? => {
            Classification::recognized(JobClass::Build, Reason::GoInstall)
        }
        _ => Classification::unresolved(Reason::UnresolvedExpansion),
    })
}

#[test]
fn head_lookup_offers_a_core_refusal_to_the_claiming_lane_entry() {
    // The Go grammar refuses `go install`; the registry looks the head and
    // key up in the lane table and the claiming `go-install` entry decides.
    let installed = DEFAULT.classify_argv(&argv("go install ./..."));
    assert_eq!(
        (installed.classification, installed.reason),
        (JobClass::Build, Reason::GoInstall)
    );
    assert_eq!(
        DEFAULT.claim(&words("go install ./...")).unwrap().family,
        "go-install"
    );
    // With no lane slice the same argv keeps the core refusal.
    let bare = Registry::new(&[]);
    assert_eq!(
        bare.classify_argv(&argv("go install ./...")).reason,
        Reason::UnresolvedCommand
    );
    // A refusal no lane claims is byte-identical, work counters included.
    for command in ["go frob ./...", "go", "swift frob"] {
        assert_eq!(
            DEFAULT.analyze_argv(&argv(command), None, &[]),
            bare.analyze_argv(&argv(command), None, &[]),
            "{command}"
        );
    }
    // A claiming lane may replace a core refusal only with a recognized
    // result; its UNKNOWN keeps the core family's own refusal.
    const GO: [Entry; 1] = [Entry {
        family: "test-go-frob",
        heads: &["go"],
        subcommands: &["frob"],
        recognize: go_frob,
        vocabulary: &[Reason::GoInstall],
    }];
    let lanes: [&[Entry]; 1] = [&GO];
    let registry = Registry::new(&lanes);
    assert_eq!(
        registry.classify_argv(&argv("go frob known")).reason,
        Reason::GoInstall
    );
    assert_eq!(
        registry.classify_argv(&argv("go frob other")),
        bare.classify_argv(&argv("go frob other"))
    );
}
