//! JS/TS tool families (SRS §8.3 L685): one registry entry per tool, each
//! classified by the tool that runs and its job kind. `vite build`, `biome
//! check`, `vitest` and `tsc` share the package-script leaf grammar, so a
//! direct invocation and a script leaf accept exactly the same forms.
use super::grammar::{charge, decide, Grammar, Operands};
use crate::{
    registry::{Context, Entry},
    scripts::resolver as leaf,
    Classification, JobClass as C, Reason as R,
};

type Outcome = Result<Classification, R>;

/// The TRF-019 long-running form of a shared head (`vite`, `webpack`,
/// `tsc`), whose reason is declared in `long_lease::VOCABULARY` rather than
/// in this lane's entry vocabulary.
fn long_running(words: &[String]) -> Option<Classification> {
    crate::catalogue::long_running::form(words)
}

/// `vite build`; the dev-server forms (`vite`, `vite dev`, `vite serve`)
/// are recognized by `catalogue::long_running` (TRF-019).
fn vite(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    if let Some(record) = long_running(words) {
        return Ok(record);
    }
    Ok(decide(
        words.get(1).is_some_and(|word| word == "build") && leaf::vite_build(&words[2..]),
        C::Build,
        R::ViteBuild,
    ))
}

const WEBPACK: Grammar = Grammar::new(
    &["--progress", "--bail", "--fail-on-warnings", "--no-stats"],
    &[
        "--mode",
        "--config",
        "-c",
        "--config-name",
        "--env",
        "--entry",
        "--output-path",
        "-o",
        "--devtool",
        "-d",
        "--target",
        "-t",
        "--name",
        "--stats",
    ],
    Operands::Paths,
);
/// `webpack`, `webpack build|bundle|b`: one compilation. `serve`, `watch`,
/// `--watch` and the informational commands are not builds; `webpack serve`,
/// `--watch` and `-w` alone are long-running forms (`long_running`).
fn webpack(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    if let Some(record) = long_running(words) {
        return Ok(record);
    }
    let args = match words.get(1).map(String::as_str) {
        Some("build" | "bundle" | "b") => &words[2..],
        _ => &words[1..],
    };
    Ok(decide(WEBPACK.accepts(args), C::Build, R::WebpackBuild))
}

const ESBUILD: Grammar = Grammar {
    flags: &[
        "--bundle",
        "--minify",
        "--minify-whitespace",
        "--minify-identifiers",
        "--minify-syntax",
        "--sourcemap",
        "--splitting",
        "--keep-names",
        "--allow-overwrite",
        "--analyze",
    ],
    values: &[
        "--outdir",
        "--outfile",
        "--outbase",
        "--platform",
        "--format",
        "--target",
        "--log-level",
        "--tsconfig",
        "--metafile",
        "--sourcemap",
        "--packages",
        "--jsx",
        "--charset",
        "--legal-comments",
        "--main-fields",
        "--conditions",
        "--public-path",
        "--entry-names",
        "--chunk-names",
        "--asset-names",
        "--tree-shaking",
        "--global-name",
    ],
    prefixes: &["--external:", "--loader:", "--define:", "--alias:"],
    operands: Operands::Some,
    // esbuild reads `--outdir dist` as the entry point `dist`.
    assigned_only: true,
    passthrough: false,
};
/// `esbuild <entry...> [options]`: one build of at least one entry point;
/// `--watch` and `--serve` are long-running and stay unresolved.
fn esbuild(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        ESBUILD.accepts(&words[1..]),
        C::Build,
        R::EsbuildBuild,
    ))
}

const TSUP: Grammar = Grammar::new(
    &[
        "--dts",
        "--dts-only",
        "--minify",
        "--sourcemap",
        "--clean",
        "--splitting",
        "--no-splitting",
        "--treeshake",
        "--silent",
        "--shims",
        "--cjsInterop",
        "--no-config",
        "--legacy-output",
    ],
    &[
        "--format",
        "--target",
        "--out-dir",
        "-d",
        "--config",
        "--entry",
        "--platform",
        "--tsconfig",
        "--global-name",
        "--external",
        "--name",
    ],
    Operands::Any,
);
/// `tsup [entry...]`: one build; `--watch` and `--onSuccess` (which runs
/// an arbitrary command) stay unresolved.
fn tsup(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(TSUP.accepts(&words[1..]), C::Build, R::TsupBuild))
}

/// `vitest run` or `vitest --run`: the non-watch run. A bare `vitest` may
/// start watch mode on a terminal, so a direct invocation must name the run.
fn vitest(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    let args = &words[1..];
    let explicit = args.first().is_some_and(|w| w == "run") || args.iter().any(|w| w == "--run");
    Ok(decide(
        explicit && leaf::vitest(args),
        C::Test,
        R::VitestTest,
    ))
}

const JEST: Grammar = Grammar::new(
    &[
        "--ci",
        "--coverage",
        "--runInBand",
        "-i",
        "--passWithNoTests",
        "--silent",
        "--verbose",
        "--bail",
        "-b",
        "--detectOpenHandles",
        "--forceExit",
        "--updateSnapshot",
        "-u",
        "--no-cache",
        "--clearMocks",
        "--json",
    ],
    &[
        "--config",
        "-c",
        "--testNamePattern",
        "-t",
        "--maxWorkers",
        "-w",
        "--shard",
        "--testTimeout",
        "--reporters",
        "--selectProjects",
        "--rootDir",
        "--testPathPattern",
        "--outputFile",
        "--coverageDirectory",
        "--testEnvironment",
        "--seed",
    ],
    Operands::Any,
);
/// `jest [pattern...]`: one run; `--watch` and `--watchAll` stay unresolved.
fn jest(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(JEST.accepts(&words[1..]), C::Test, R::JestTest))
}

const PLAYWRIGHT: Grammar = Grammar::new(
    &[
        "--headed",
        "--forbid-only",
        "--fully-parallel",
        "--pass-with-no-tests",
        "--quiet",
        "-x",
        "--update-snapshots",
        "-u",
        "--last-failed",
        "--fail-on-flaky-tests",
        "--no-deps",
    ],
    &[
        "--project",
        "--config",
        "-c",
        "--workers",
        "-j",
        "--reporter",
        "--grep",
        "-g",
        "--grep-invert",
        "--shard",
        "--timeout",
        "--retries",
        "--max-failures",
        "--output",
        "--repeat-each",
        "--trace",
        "--browser",
    ],
    Operands::Any,
);
/// `playwright test [filter...]`; `--ui`, `--debug` and `--list` stay
/// unresolved.
fn playwright(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        PLAYWRIGHT.accepts(&words[2..]),
        C::Test,
        R::PlaywrightTest,
    ))
}

const CYPRESS: Grammar = Grammar::new(
    &[
        "--headless",
        "--headed",
        "--quiet",
        "-q",
        "--component",
        "--e2e",
    ],
    &[
        "--browser",
        "-b",
        "--spec",
        "-s",
        "--config",
        "-c",
        "--config-file",
        "-C",
        "--env",
        "-e",
        "--project",
        "-P",
        "--reporter",
        "-r",
        "--reporter-options",
        "-o",
        "--port",
        "-p",
    ],
    Operands::None,
);
/// `cypress run`; `--record` (a Cloud upload) and `--no-exit` stay
/// unresolved, as does `cypress open`.
fn cypress(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        CYPRESS.accepts(&words[2..]),
        C::Test,
        R::CypressTest,
    ))
}

fn biome(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        leaf::biome_check(&words[2..]),
        C::Lint,
        R::BiomeLint,
    ))
}

const ESLINT: Grammar = Grammar::new(
    &[
        "--fix",
        "--fix-dry-run",
        "--cache",
        "--quiet",
        "--no-eslintrc",
        "--no-error-on-unmatched-pattern",
        "--report-unused-disable-directives",
        "--no-ignore",
        "--color",
        "--no-color",
        "--no-inline-config",
        "--no-warn-ignored",
    ],
    &[
        "--ext",
        "--config",
        "-c",
        "--format",
        "-f",
        "--max-warnings",
        "--ignore-pattern",
        "--cache-location",
        "--cache-strategy",
        "--output-file",
        "-o",
        "--rule",
        "--ignore-path",
        "--parser",
        "--plugin",
        "--global",
        "--env",
    ],
    Operands::Any,
);
/// `eslint [path...]`; `--init`, `--print-config`, `--stdin` and the other
/// non-lint modes stay unresolved.
fn eslint(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(ESLINT.accepts(&words[1..]), C::Lint, R::EslintLint))
}

/// `tsc --noEmit ...`: TYPECHECK only when nothing is emitted, with the
/// script-leaf grammar (no watch, build mode or response files). `tsc
/// --watch` and `tsc -w` alone are WATCH (`long_running`).
fn tsc(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    if let Some(record) = long_running(words) {
        return Ok(record);
    }
    Ok(decide(
        leaf::typecheck(&words[1..]),
        C::Typecheck,
        R::TscNoemit,
    ))
}

const OXLINT: Grammar = Grammar::new(
    &[
        "--fix",
        "--fix-suggestions",
        "--quiet",
        "--deny-warnings",
        "--silent",
        "--type-aware",
    ],
    &[
        "-c",
        "--config",
        "--max-warnings",
        "-f",
        "--format",
        "--tsconfig",
        "-D",
        "-W",
        "-A",
        "--deny",
        "--warn",
        "--allow",
        "--ignore-path",
        "--ignore-pattern",
    ],
    Operands::Any,
);
/// `oxlint [path...]`; `--lsp`, `--init` and `--rules` stay unresolved.
fn oxlint(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(OXLINT.accepts(&words[1..]), C::Lint, R::OxlintLint))
}

pub(super) const fn entry(
    family: &'static str,
    heads: &'static [&'static str],
    subcommands: &'static [&'static str],
    recognize: crate::registry::Recognize,
    vocabulary: &'static [R],
) -> Entry {
    Entry {
        family,
        heads,
        subcommands,
        recognize,
        vocabulary,
    }
}

/// The JS/TS families, one entry each.
pub(super) const ENTRIES: [Entry; 12] = [
    // Every form: `vite build` here, the dev-server forms via `long_running`.
    entry("vite", &["vite"], &[], vite, &[R::ViteBuild]),
    entry("webpack", &["webpack"], &[], webpack, &[R::WebpackBuild]),
    entry("esbuild", &["esbuild"], &[], esbuild, &[R::EsbuildBuild]),
    entry("tsup", &["tsup"], &[], tsup, &[R::TsupBuild]),
    entry("vitest", &["vitest"], &[], vitest, &[R::VitestTest]),
    entry("jest", &["jest"], &[], jest, &[R::JestTest]),
    entry(
        "playwright",
        &["playwright"],
        &["test"],
        playwright,
        &[R::PlaywrightTest],
    ),
    entry(
        "cypress",
        &["cypress"],
        &["run"],
        cypress,
        &[R::CypressTest],
    ),
    entry("biome", &["biome"], &["check"], biome, &[R::BiomeLint]),
    entry("eslint", &["eslint"], &[], eslint, &[R::EslintLint]),
    entry("tsc", &["tsc"], &[], tsc, &[R::TscNoemit]),
    entry("oxlint", &["oxlint"], &[], oxlint, &[R::OxlintLint]),
];
