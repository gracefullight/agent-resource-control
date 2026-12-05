//! Python tool families (SRS §8.3 L686): build front ends, test runners,
//! linters and type checkers, one registry entry per tool. `pytest` and
//! `python -m pytest|unittest` stay with the core Python grammar; this lane
//! claims only `python -m build` on those heads, so a core result is never
//! replaced.
use super::grammar::{charge, decide, Grammar, Operands};
use super::js::entry;
use crate::{
    registry::{Context, Entry, PYTHON_HEADS},
    Classification, JobClass as C, Reason as R,
};

type Outcome = Result<Classification, R>;

const PYPA_BUILD: Grammar = Grammar::new(
    &[
        "--sdist",
        "-s",
        "--wheel",
        "-w",
        "--no-isolation",
        "-n",
        "--skip-dependency-check",
        "-x",
        "--verbose",
        "-v",
    ],
    &["--outdir", "-o", "--config-setting", "-C", "--installer"],
    Operands::Any,
);
/// `python -m build [srcdir] [options]` (PyPA build).
fn python_build(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        PYPA_BUILD.accepts(&words[3..]),
        C::Build,
        R::PythonBuild,
    ))
}

const UV_BUILD: Grammar = Grammar::new(
    &[
        "--sdist",
        "--wheel",
        "--no-build-isolation",
        "--all-packages",
        "--no-sources",
        "--quiet",
        "-q",
        "--verbose",
        "-v",
    ],
    &[
        "--out-dir",
        "-o",
        "--package",
        "--python",
        "-p",
        "--directory",
        "--project",
    ],
    Operands::Any,
);
fn uv(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(UV_BUILD.accepts(&words[2..]), C::Build, R::UvBuild))
}

const POETRY_BUILD: Grammar = Grammar::new(
    &[
        "--no-interaction",
        "-n",
        "--quiet",
        "-q",
        "--clean",
        "--no-ansi",
        "--verbose",
        "-v",
    ],
    &[
        "--format",
        "-f",
        "--output",
        "-o",
        "--directory",
        "-C",
        "--project",
        "-P",
        "--config-settings",
        "-c",
    ],
    Operands::None,
);
fn poetry(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        POETRY_BUILD.accepts(&words[2..]),
        C::Build,
        R::PoetryBuild,
    ))
}

const HATCH_BUILD: Grammar = Grammar::new(
    &[
        "--clean",
        "-c",
        "--hooks-only",
        "--no-hooks",
        "--clean-hooks-after",
        "--ext",
    ],
    &["--target", "-t"],
    Operands::Any,
);
fn hatch(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        HATCH_BUILD.accepts(&words[2..]),
        C::Build,
        R::HatchBuild,
    ))
}

const TOX: Grammar = Grammar {
    flags: &[
        "-r",
        "--recreate",
        "-q",
        "-qq",
        "-v",
        "-vv",
        "--no-recreate-pkg",
        "--skip-pkg-install",
        "--parallel-live",
    ],
    values: &[
        "-e",
        "--env",
        "-c",
        "--conf",
        "--root",
        "--workdir",
        "-x",
        "--override",
        "-m",
        "--labels",
        "-f",
        "--factors",
        "--result-json",
        "--installpkg",
    ],
    prefixes: &[],
    operands: Operands::None,
    assigned_only: false,
    // `tox -- <posargs>` forwards test arguments to the env commands.
    passthrough: true,
};
/// `tox` or `tox run|r`: run the test environments. `--notest`, `devenv`,
/// `exec`, `list` and the other commands are not test runs.
fn tox(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    let args = match words.get(1).map(String::as_str) {
        Some("run" | "r") => &words[2..],
        _ => &words[1..],
    };
    Ok(decide(TOX.accepts(args), C::Test, R::ToxTest))
}

const NOX: Grammar = Grammar {
    flags: &[
        "-r",
        "--reuse-existing-virtualenvs",
        "-R",
        "--no-error-on-missing-interpreters",
        "--error-on-missing-interpreters",
        "-x",
        "--stop-on-first-error",
        "--no-venv",
        "--non-interactive",
        "--no-color",
        "--forcecolor",
    ],
    values: &[
        "-s",
        "--session",
        "--sessions",
        "-e",
        "-k",
        "-t",
        "--tags",
        "-f",
        "--noxfile",
        "-p",
        "--python",
        "--envdir",
        "--force-python",
        "-P",
    ],
    prefixes: &[],
    operands: Operands::None,
    assigned_only: false,
    passthrough: true,
};
/// `nox [options] [-- posargs]`; `--list` and `--install-only` stay
/// unresolved.
fn nox(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(NOX.accepts(&words[1..]), C::Test, R::NoxTest))
}

const RUFF_CHECK: Grammar = Grammar::new(
    &[
        "--fix",
        "--no-fix",
        "--quiet",
        "-q",
        "--silent",
        "-s",
        "--exit-zero",
        "--exit-non-zero-on-fix",
        "--no-cache",
        "--statistics",
        "--show-fixes",
        "--no-show-fixes",
        "--unsafe-fixes",
        "--no-unsafe-fixes",
        "--preview",
        "--no-preview",
        "--diff",
        "--isolated",
        "--force-exclude",
    ],
    &[
        "--config",
        "--select",
        "--ignore",
        "--extend-select",
        "--extend-ignore",
        "--output-format",
        "--target-version",
        "--line-length",
        "--cache-dir",
        "--exclude",
        "--extend-exclude",
        "--fixable",
        "--unfixable",
    ],
    Operands::Any,
);
/// `ruff check [path...]`; `--watch` and `--add-noqa` stay unresolved.
fn ruff(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        RUFF_CHECK.accepts(&words[2..]),
        C::Lint,
        R::RuffLint,
    ))
}

const MYPY: Grammar = Grammar::new(
    &[
        "--strict",
        "--ignore-missing-imports",
        "--no-incremental",
        "--show-error-codes",
        "--hide-error-codes",
        "--pretty",
        "--warn-unused-ignores",
        "--warn-redundant-casts",
        "--warn-return-any",
        "--check-untyped-defs",
        "--disallow-untyped-defs",
        "--disallow-incomplete-defs",
        "--no-error-summary",
        "--namespace-packages",
        "--explicit-package-bases",
        "--no-implicit-optional",
        "--show-column-numbers",
        "--no-color-output",
    ],
    &[
        "--config-file",
        "--python-version",
        "-p",
        "--package",
        "-m",
        "--module",
        "--exclude",
        "--cache-dir",
        "--follow-imports",
        "--python-executable",
        "--junit-xml",
    ],
    Operands::Any,
);
/// `mypy [target...]`: TYPECHECK. `--install-types` (a package install)
/// and `-c <program>` stay unresolved.
fn mypy(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(MYPY.accepts(&words[1..]), C::Typecheck, R::Mypy))
}

const PYRIGHT: Grammar = Grammar::new(
    &[
        "--outputjson",
        "--warnings",
        "--skipunannotated",
        "--stats",
        "--verbose",
        "--dependencies",
    ],
    &[
        "-p",
        "--project",
        "--pythonpath",
        "--pythonversion",
        "--pythonplatform",
        "--level",
        "--venvpath",
        "-v",
        "--typeshedpath",
        "-t",
    ],
    Operands::Any,
);
/// `pyright [file...]`: TYPECHECK. `--watch`, `--createstub` and
/// `--verifytypes` stay unresolved.
fn pyright(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(
        PYRIGHT.accepts(&words[1..]),
        C::Typecheck,
        R::Pyright,
    ))
}

const PYLINT: Grammar = Grammar::new(
    &["--errors-only", "-E", "--exit-zero", "--verbose", "-v"],
    &[
        "--rcfile",
        "--disable",
        "-d",
        "--enable",
        "-e",
        "--output-format",
        "-f",
        "--jobs",
        "-j",
        "--fail-under",
        "--recursive",
        "--ignore",
        "--ignore-patterns",
        "--max-line-length",
        "--load-plugins",
        "--output",
    ],
    Operands::Some,
);
/// `pylint <module-or-path...>`: at least one target.
fn pylint(words: &[String], cx: &mut Context<'_>) -> Outcome {
    charge(words, cx)?;
    Ok(decide(PYLINT.accepts(&words[1..]), C::Lint, R::PylintLint))
}

/// The Python families, one entry each.
pub(super) const ENTRIES: [Entry; 10] = [
    entry(
        "python-build",
        PYTHON_HEADS,
        &["-m build"],
        python_build,
        &[R::PythonBuild],
    ),
    entry("uv", &["uv"], &["build"], uv, &[R::UvBuild]),
    entry("poetry", &["poetry"], &["build"], poetry, &[R::PoetryBuild]),
    entry("hatch", &["hatch"], &["build"], hatch, &[R::HatchBuild]),
    entry("tox", &["tox"], &[], tox, &[R::ToxTest]),
    entry("nox", &["nox"], &[], nox, &[R::NoxTest]),
    entry("ruff", &["ruff"], &["check"], ruff, &[R::RuffLint]),
    entry("mypy", &["mypy"], &[], mypy, &[R::Mypy]),
    entry("pyright", &["pyright"], &[], pyright, &[R::Pyright]),
    entry("pylint", &["pylint"], &[], pylint, &[R::PylintLint]),
];
