//! TRF-019 items 1-9: every listed form on the argv, shell and script
//! routes, and the forms the list does not name. Sources are cited in the
//! module documentation of `catalogue::long_running`.
use crate::{
    registry::DEFAULT,
    scripts::{
        cache::{ProjectFile, ProjectFileKind},
        MetadataError, MetadataFingerprint, MetadataStats, PackageMetadata, PackageSnapshot,
    },
    Classification, JobClass as C, Locality, Reason as R, Uncertainty,
};
use std::{collections::BTreeMap, ffi::OsString, path::Path};

/// `closing.md` TRF-019 items 1-8, each with its expected record.
pub(crate) const FORMS: &[(&str, C, R)] = &[
    ("vite", C::DevServer, R::ViteDev),
    ("vite dev", C::DevServer, R::ViteDev),
    ("vite serve", C::DevServer, R::ViteDev),
    ("next dev", C::DevServer, R::NextDev),
    ("webpack serve", C::DevServer, R::WebpackServe),
    ("webpack --watch", C::Watch, R::WebpackWatch),
    ("webpack -w", C::Watch, R::WebpackWatch),
    ("tsc --watch", C::Watch, R::TscWatch),
    ("tsc -w", C::Watch, R::TscWatch),
    ("cargo watch -x check", C::Watch, R::CargoWatch),
];

fn argv(command: &str) -> Vec<OsString> {
    command.split(' ').map(OsString::from).collect()
}

fn record(class: C, reason: R) -> Classification {
    Classification {
        classification: class,
        locality: Locality::HostLocal,
        reason,
        uncertainty: Uncertainty::None,
    }
}

#[test]
fn every_listed_form_classifies_to_its_long_lease_record_through_the_registry() {
    for (command, class, reason) in FORMS {
        let expected = record(*class, *reason);
        assert_eq!(DEFAULT.classify_argv(&argv(command)), expected, "{command}");
        assert!(expected.is_consistent() && crate::long_lease::is_long_lease(&expected));
        assert!(!expected.is_catalogue_tool(), "{command}");
        assert_eq!(
            expected.legacy(),
            Classification::unknown(R::UnresolvedCommand)
        );
    }
}

#[test]
fn existing_catalogue_forms_and_unlisted_long_running_forms_are_unchanged() {
    for (command, class, reason) in [
        ("vite build", C::Build, R::ViteBuild),
        ("webpack", C::Build, R::WebpackBuild),
        ("tsc --noEmit", C::Typecheck, R::TscNoemit),
        ("vitest run", C::Test, R::VitestTest),
        ("cargo build", C::Build, R::CargoBuild),
        ("cargo check", C::Build, R::CargoCheck),
    ] {
        assert_eq!(
            DEFAULT.classify_argv(&argv(command)),
            record(class, reason),
            "{command}"
        );
    }
    for command in [
        "vite build --watch",
        "vite preview",
        "vite --port 3000",
        "next",
        "next build",
        "next dev --turbo",
        "webpack watch",
        "webpack serve --open",
        "webpack --watch --mode development",
        "tsc -w --noEmit",
        "tsc --watch --noEmit",
        "tsc --build --watch",
        "cargo watch --version",
        "cargo watch -x",
        "cargo watch -x -c",
        "cargo watch --poll",
        "vitest",
        "vitest watch",
    ] {
        let result = DEFAULT.classify_argv(&argv(command));
        assert_eq!(result.classification, C::Unknown, "{command}: {result:?}");
        assert_eq!(result.uncertainty, Uncertainty::Observe, "{command}");
    }
    for command in [
        "cargo watch",
        "cargo watch -c -q -w src -x check -x test",
        "cargo watch --clear --exec check --shell date",
    ] {
        assert_eq!(
            DEFAULT.classify_argv(&argv(command)),
            record(C::Watch, R::CargoWatch),
            "{command}"
        );
    }
}

#[test]
fn the_registry_has_no_conflict_and_claims_each_form_once() {
    assert_eq!(DEFAULT.conflicts(), Vec::new());
    for (command, family) in [
        ("vite", "vite"),
        ("vite dev", "vite"),
        ("next dev", "next-dev"),
        ("webpack serve", "webpack"),
        ("tsc -w", "tsc"),
        ("cargo watch -x check", "cargo-watch"),
    ] {
        let words: Vec<String> = command.split(' ').map(str::to_owned).collect();
        assert_eq!(DEFAULT.claim(&words).unwrap().family, family, "{command}");
    }
    // Every recognized reason is a declared long-lease pair, never a
    // catalogue reason, and every declared pair is reached by a form.
    for (reason, class) in crate::long_lease::VOCABULARY {
        assert!(crate::catalogue::vocabulary::class_of(reason).is_none());
        assert!(
            FORMS.iter().any(|(_, c, r)| (*c, *r) == (class, reason)),
            "{reason:?}"
        );
    }
    assert!(super::ENTRIES
        .iter()
        .all(|entry| entry.vocabulary.is_empty()));
}

/// A Make recipe is classified leaf by leaf through the registry and then
/// aggregated: one listed form is that form, two are UNRESOLVED_COMPOUND
/// (never DEV_SERVER/COMPOUND_LOCAL, an inconsistent record).
#[test]
fn a_compound_of_long_running_leaves_is_unresolved_never_an_inconsistent_record() {
    let make = |recipe: &str| {
        let file = ProjectFile {
            kind: ProjectFileKind::Makefile,
            name: ProjectFileKind::Makefile
                .names()
                .last()
                .unwrap()
                .to_string(),
            contents: format!("dev:\n\t{recipe}\n"),
        };
        DEFAULT.analyze_argv(&argv("make dev"), None, &[file]).0
    };
    assert_eq!(make("vite"), record(C::DevServer, R::ViteDev));
    for recipe in ["vite && vite", "tsc -w; tsc -w", "vite && cargo build"] {
        let result = make(recipe);
        assert!(result.is_consistent(), "{recipe}: {result:?}");
        assert_eq!(result.classification, C::Unknown, "{recipe}: {result:?}");
    }
}

struct Scripts(BTreeMap<String, String>);
impl PackageMetadata for Scripts {
    fn package(
        &mut self,
        _: &Path,
        budget: &mut MetadataStats,
    ) -> Result<PackageSnapshot, MetadataError> {
        budget.lookup()?;
        Ok(PackageSnapshot {
            package_dir: "/project".into(),
            scripts: self.0.clone(),
            fingerprint: MetadataFingerprint {
                bytes: 1,
                sha256: [0; 32],
            },
        })
    }
    fn revalidate(
        &mut self,
        _: &[PackageSnapshot],
        _: &mut MetadataStats,
    ) -> Result<(), MetadataError> {
        unreachable!("pure analysis does not revalidate")
    }
}

fn script(command: &str, scripts: &[(&str, &str)]) -> Classification {
    let mut metadata = Scripts(
        scripts
            .iter()
            .map(|(name, body)| ((*name).to_owned(), (*body).to_owned()))
            .collect(),
    );
    crate::analyze_script_argv(&argv(command), Path::new("/project"), &mut metadata).classification
}

/// TRF-019 item 9: a Bun script whose one leaf is a listed form reports the
/// leaf's record; the existing script classes keep their BUN_SCRIPT_* reason.
#[test]
fn a_bun_script_resolving_to_one_listed_form_reports_the_leaf_record() {
    assert_eq!(
        script("bun run dev", &[("dev", "vite")]),
        record(C::DevServer, R::ViteDev)
    );
    for (body, class, reason) in FORMS {
        assert_eq!(
            script("bun run dev", &[("dev", body)]),
            record(*class, *reason),
            "{body}"
        );
    }
    assert_eq!(
        script("bun run build", &[("build", "vite build")]),
        record(C::Build, R::BunScriptBuild)
    );
    assert_eq!(
        script("bun run check", &[("check", "tsc --noEmit")]),
        record(C::Typecheck, R::BunScriptTypecheck)
    );
    for body in ["vite && vite build", "vite && tsc -w", "tsc -w --noEmit"] {
        let result = script("bun run dev", &[("dev", body)]);
        assert_eq!(result.classification, C::Unknown, "{body}: {result:?}");
    }
}
