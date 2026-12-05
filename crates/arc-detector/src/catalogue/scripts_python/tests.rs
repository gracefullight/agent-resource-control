//! Lane C rule tests: every family's accepted forms, its refusals, its
//! registry claim and the package-runner shorthands through the resolver.
use crate::{
    registry::{Registry, DEFAULT},
    scripts::{
        MetadataError, MetadataFingerprint, MetadataStats, PackageMetadata, PackageSnapshot,
        ScriptIssue,
    },
    Classification, JobClass as C, Locality, Reason as R, Uncertainty,
};
use std::{collections::BTreeMap, ffi::OsString, path::Path};

fn argv(command: &str) -> Vec<OsString> {
    command.split(' ').map(OsString::from).collect()
}
fn words(command: &str) -> Vec<String> {
    command.split(' ').map(str::to_owned).collect()
}

/// Every Lane C direct form of the DET-003 list and further accepted
/// spellings, with the family that claims it.
const FORMS: &[(&str, &str, C, R)] = &[
    ("vite build", "vite", C::Build, R::ViteBuild),
    (
        "vite build --mode production --outDir dist",
        "vite",
        C::Build,
        R::ViteBuild,
    ),
    ("webpack", "webpack", C::Build, R::WebpackBuild),
    (
        "webpack build --mode production -c webpack.config.js",
        "webpack",
        C::Build,
        R::WebpackBuild,
    ),
    (
        "webpack ./src/index.js --output-path dist",
        "webpack",
        C::Build,
        R::WebpackBuild,
    ),
    (
        "esbuild src/index.ts --bundle --outdir=dist",
        "esbuild",
        C::Build,
        R::EsbuildBuild,
    ),
    (
        "esbuild a.ts b.ts --minify --external:react --platform=node",
        "esbuild",
        C::Build,
        R::EsbuildBuild,
    ),
    ("tsup", "tsup", C::Build, R::TsupBuild),
    (
        "tsup src/index.ts --format esm --dts",
        "tsup",
        C::Build,
        R::TsupBuild,
    ),
    ("vitest run", "vitest", C::Test, R::VitestTest),
    (
        "vitest run src --reporter=dot",
        "vitest",
        C::Test,
        R::VitestTest,
    ),
    ("vitest --run --coverage", "vitest", C::Test, R::VitestTest),
    ("jest", "jest", C::Test, R::JestTest),
    ("jest --ci --coverage src", "jest", C::Test, R::JestTest),
    ("playwright test", "playwright", C::Test, R::PlaywrightTest),
    (
        "playwright test e2e --project chromium --workers 2",
        "playwright",
        C::Test,
        R::PlaywrightTest,
    ),
    ("cypress run", "cypress", C::Test, R::CypressTest),
    (
        "cypress run --browser chrome --spec cypress/e2e/a.cy.ts",
        "cypress",
        C::Test,
        R::CypressTest,
    ),
    ("biome check", "biome", C::Lint, R::BiomeLint),
    (
        "biome check . --error-on-warnings",
        "biome",
        C::Lint,
        R::BiomeLint,
    ),
    ("eslint .", "eslint", C::Lint, R::EslintLint),
    (
        "eslint src --max-warnings 0 --cache",
        "eslint",
        C::Lint,
        R::EslintLint,
    ),
    ("tsc --noEmit", "tsc", C::Typecheck, R::TscNoemit),
    (
        "tsc --noEmit -p tsconfig.json",
        "tsc",
        C::Typecheck,
        R::TscNoemit,
    ),
    ("oxlint", "oxlint", C::Lint, R::OxlintLint),
    (
        "oxlint src --deny-warnings",
        "oxlint",
        C::Lint,
        R::OxlintLint,
    ),
    ("python -m build", "python-build", C::Build, R::PythonBuild),
    (
        "python3 -m build --wheel --outdir dist .",
        "python-build",
        C::Build,
        R::PythonBuild,
    ),
    ("uv build", "uv", C::Build, R::UvBuild),
    ("uv build --wheel -o dist", "uv", C::Build, R::UvBuild),
    ("poetry build", "poetry", C::Build, R::PoetryBuild),
    (
        "poetry build --format wheel",
        "poetry",
        C::Build,
        R::PoetryBuild,
    ),
    ("hatch build", "hatch", C::Build, R::HatchBuild),
    ("hatch build -t wheel", "hatch", C::Build, R::HatchBuild),
    ("tox", "tox", C::Test, R::ToxTest),
    ("tox run -e py312 -- -k smoke", "tox", C::Test, R::ToxTest),
    ("nox", "nox", C::Test, R::NoxTest),
    ("nox -s tests -- -x", "nox", C::Test, R::NoxTest),
    ("ruff check .", "ruff", C::Lint, R::RuffLint),
    (
        "ruff check src --select E,F --fix",
        "ruff",
        C::Lint,
        R::RuffLint,
    ),
    ("mypy .", "mypy", C::Typecheck, R::Mypy),
    (
        "mypy src --strict --config-file mypy.ini",
        "mypy",
        C::Typecheck,
        R::Mypy,
    ),
    ("pyright", "pyright", C::Typecheck, R::Pyright),
    (
        "pyright -p pyrightconfig.json src",
        "pyright",
        C::Typecheck,
        R::Pyright,
    ),
    ("pylint src", "pylint", C::Lint, R::PylintLint),
    (
        "pylint src tests --disable=C0114 -j 2",
        "pylint",
        C::Lint,
        R::PylintLint,
    ),
];

#[test]
fn every_family_classifies_its_one_shot_forms_by_the_executed_tool() {
    for (command, family, class, reason) in FORMS {
        let entry = DEFAULT.claim(&words(command)).expect(command);
        assert_eq!(entry.family, *family, "{command}");
        assert_eq!(entry.vocabulary, &[*reason], "{command}");
        let result = DEFAULT.classify_argv(&argv(command));
        assert_eq!(
            result,
            Classification {
                classification: *class,
                locality: Locality::HostLocal,
                reason: *reason,
                uncertainty: Uncertainty::None,
            },
            "{command}"
        );
        assert!(
            result.is_consistent() && result.is_catalogue_tool(),
            "{command}"
        );
    }
}

#[test]
fn watch_serve_interactive_and_unlisted_forms_stay_unknown_observe() {
    // `vite`, `vite dev`, `webpack serve`, `webpack --watch` and `webpack -w`
    // are TRF-019 long-lease forms (`catalogue::long_running::tests`).
    for command in [
        "vite build --watch",
        "webpack watch",
        "webpack info",
        "esbuild",
        "esbuild src/a.ts --watch",
        "esbuild src/a.ts --serve",
        "esbuild src/a.ts --outdir dist",
        "tsup --watch",
        "tsup --onSuccess node",
        "vitest",
        "vitest watch",
        "vitest run --watch",
        "vitest --ui",
        "jest --watch",
        "jest --watchAll",
        "playwright test --ui",
        "playwright test --debug",
        "playwright codegen",
        "cypress open",
        "cypress run --record",
        "biome check --watch",
        "biome lint",
        "eslint --init",
        "eslint --print-config a.js",
        "tsc",
        "tsc -w --noEmit",
        "tsc --build --noEmit",
        "oxlint --lsp",
        "python -m build --mystery",
        "python -m http.server",
        "uv run pytest",
        "uv build --watch",
        "poetry install",
        "hatch run test",
        "tox --notest",
        "tox devenv",
        "tox exec -- python",
        "nox --list",
        "nox --install-only",
        "ruff format",
        "ruff check --watch",
        "ruff check --add-noqa",
        "mypy --install-types",
        "mypy -c x",
        "pyright --watch",
        "pyright --verifytypes pkg",
        "pylint",
        "eslint ",
    ] {
        let result = DEFAULT.classify_argv(&argv(command));
        assert_eq!(result.classification, C::Unknown, "{command}: {result:?}");
        assert_eq!(result.uncertainty, Uncertainty::Observe, "{command}");
        assert!(!result.is_catalogue_tool(), "{command}");
    }
}

#[test]
fn core_python_and_bun_families_and_runner_syntax_answers_are_unchanged() {
    let core_only = Registry::new(&[]);
    for command in [
        "pytest",
        "python -m pytest -q",
        "python3 -m unittest",
        "python -m frob",
        "bun test",
        "bun run build",
        "npm run build",
        "npm test",
        "npm install",
        "/usr/local/bin/npm run build",
        "pnpm run build",
        "pnpm build",
        "pnpm -r run build",
        "yarn build",
        "yarn workspaces foreach -A run build",
    ] {
        assert_eq!(
            DEFAULT.analyze_argv(&argv(command), None, &[]).0,
            core_only.analyze_argv(&argv(command), None, &[]).0,
            "{command}"
        );
    }
    for (command, family) in [
        ("npm run build", "npm-scripts"),
        ("npm test", "npm-scripts"),
        ("pnpm build", "pnpm-scripts"),
        ("pnpm run test", "pnpm-scripts"),
        ("yarn test", "yarn-scripts"),
    ] {
        assert_eq!(
            DEFAULT.claim(&words(command)).unwrap().family,
            family,
            "{command}"
        );
    }
    // The claimed keys are exactly the forms the resolver resolves.
    for command in [
        "npm run build",
        "npm run-script test",
        "npm test",
        "npm t",
        "npm tst",
        "npm build",
        "npm run deploy",
        "pnpm run build",
        "pnpm run test",
        "pnpm build",
        "pnpm test",
        "pnpm t",
        "pnpm tst",
        "pnpm deploy",
        "yarn run build",
        "yarn run test",
        "yarn build",
        "yarn test",
        "yarn t",
        "yarn run-script build",
    ] {
        assert_eq!(
            DEFAULT.claim(&words(command)).is_some(),
            crate::scripts::resolver::is_runner_shorthand(&words(command)),
            "{command}"
        );
    }
    // Any other script keeps its previous route: no lane C claim.
    for command in [
        "npm run deploy",
        "pnpm run deploy",
        "yarn lint",
        "npm install",
    ] {
        assert!(DEFAULT.claim(&words(command)).is_none(), "{command}");
    }
    assert_eq!(
        DEFAULT.claim(&words("python -m pytest")).unwrap().family,
        "python"
    );
    assert_eq!(DEFAULT.conflicts(), Vec::new());
}

#[derive(Default)]
struct Memory(BTreeMap<String, String>);
impl PackageMetadata for Memory {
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
fn resolve(scripts: &[(&str, &str)], command: &str) -> crate::scripts::ScriptResolution {
    let mut memory = Memory(
        scripts
            .iter()
            .map(|(n, b)| (n.to_string(), b.to_string()))
            .collect(),
    );
    crate::analyze_script_argv(&argv(command), Path::new("/project"), &mut memory)
}

#[test]
fn package_runner_shorthands_resolve_their_script_leaves() {
    let scripts = [
        ("build", "vite build"),
        ("test", "vitest run"),
        ("lint", "biome check ."),
    ];
    for (command, class, reason) in [
        ("npm run build", C::Build, R::BunScriptBuild),
        ("npm run-script build", C::Build, R::BunScriptBuild),
        ("pnpm build", C::Build, R::BunScriptBuild),
        ("pnpm run build", C::Build, R::BunScriptBuild),
        ("yarn build", C::Build, R::BunScriptBuild),
        ("yarn run build", C::Build, R::BunScriptBuild),
        ("npm test", C::Test, R::BunScriptTest),
        ("npm t", C::Test, R::BunScriptTest),
        ("pnpm test", C::Test, R::BunScriptTest),
        ("yarn test", C::Test, R::BunScriptTest),
        (
            "npm run build -- --mode production",
            C::Build,
            R::BunScriptBuild,
        ),
    ] {
        let result = resolve(&scripts, command);
        assert_eq!(
            (
                result.classification.classification,
                result.classification.reason
            ),
            (class, reason),
            "{command}: {result:?}"
        );
        assert_eq!(result.issue, None, "{command}");
    }
    // Outside the build and test shorthands the previous route stands.
    for command in [
        "npm run lint",
        "pnpm run lint",
        "yarn run lint",
        "yarn lint",
    ] {
        let result = resolve(&scripts, command);
        assert_eq!(
            result.classification,
            crate::classify_argv(&argv(command)),
            "{command}"
        );
        assert_eq!(result.issue, None, "{command}");
    }
    // The leaf decides, never the script name.
    let swapped = resolve(&[("build", "vitest run")], "pnpm build");
    assert_eq!(swapped.classification.classification, C::Test);
    // A nested call of the same runner resolves; npm runs pre/post hooks.
    let nested = resolve(
        &[
            ("build", "npm run compile"),
            ("compile", "vite build"),
            ("precompile", "biome check"),
        ],
        "npm run build",
    );
    assert_eq!(nested.issue, Some(ScriptIssue::Mixed), "{nested:?}");
    let chained = resolve(
        &[("build", "npm run compile"), ("compile", "vite build")],
        "npm run build",
    );
    assert_eq!(chained.classification.reason, R::BunScriptBuild);
}

#[test]
fn package_runner_forms_the_resolver_cannot_prove_stay_unresolved() {
    let scripts = [("build", "vite build"), ("prebuild", "vite build")];
    // pnpm and Yarn hook behaviour depends on version and configuration.
    for command in ["pnpm build", "yarn build", "yarn run build"] {
        let result = resolve(&scripts, command);
        assert_eq!(
            result.classification.classification,
            C::Unknown,
            "{command}"
        );
        assert_eq!(result.issue, Some(ScriptIssue::Unsupported), "{command}");
    }
    // npm runs the hook, a same-class leaf.
    assert_eq!(
        resolve(&scripts, "npm run build")
            .classification
            .classification,
        C::Build
    );
    // Unread options, forwarded pnpm/Yarn arguments, a missing script, a
    // runner nested in a Bun body and unknown leaves: UNKNOWN/OBSERVE.
    for (scripts, command) in [
        (&[("build", "vite build")][..], "npm run build --mode x"),
        (&[("build", "vite build")][..], "pnpm build --mode x"),
        (&[("build", "vite build")][..], "yarn build --mode x"),
        (&[("build", "vite build")][..], "npm run"),
        (&[("build", "vite build")][..], "npm run ./x"),
        (&[("build", "vite build")][..], "npm run missing"),
        (
            &[("build", "npm run compile"), ("compile", "vite build")][..],
            "bun run build",
        ),
        (&[("build", "pnpm build")][..], "npm run build"),
        (&[("build", "echo hi")][..], "npm run build"),
        (&[("build", "npm run build")][..], "npm run build"),
    ] {
        let result = resolve(scripts, command);
        assert_eq!(
            result.classification.classification,
            C::Unknown,
            "{command}: {result:?}"
        );
        assert_eq!(
            result.classification.uncertainty,
            Uncertainty::Observe,
            "{command}"
        );
    }
}
