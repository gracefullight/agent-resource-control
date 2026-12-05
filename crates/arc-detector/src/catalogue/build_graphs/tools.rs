//! Bazel, Buck2, Ninja, Meson and the C/C++ compilers and analyzers
//! (DET-003 C/C++ row, DET-010 Bazel row; SRS L694 and L698).
//!
//! Each recognizer reads only its argv. A form that only reports
//! (`--version`, `--help`, listing and tool modes) or names no input is
//! UNRESOLVED_COMMAND, because it is not the build, test or lint work its
//! family's reason names.
use crate::{registry::Context, Classification, JobClass, Reason};

/// Arguments that make any of these programs print and exit.
const REPORTING: &[&str] = &["--version", "-version", "--help", "-help", "-h"];

fn reporting(args: &[String], cx: &mut Context<'_>) -> Result<bool, Reason> {
    for arg in args {
        if cx.one_of(arg, REPORTING)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn recognized(class: JobClass, reason: Reason) -> Result<Classification, Reason> {
    Ok(Classification::recognized(class, reason))
}

/// `bazel build|test …` and `buck2 build|test …`: the subcommand decides.
fn graph_tool(
    words: &[String],
    cx: &mut Context<'_>,
    build: Reason,
    test: Reason,
) -> Result<Classification, Reason> {
    let args = words.get(2..).unwrap_or_default();
    if reporting(args, cx)? {
        return Err(Reason::UnresolvedCommand);
    }
    match words.get(1) {
        Some(sub) if cx.eq(sub, "build")? => recognized(JobClass::Build, build),
        Some(sub) if cx.eq(sub, "test")? => recognized(JobClass::Test, test),
        _ => Err(Reason::UnresolvedCommand),
    }
}

pub(super) fn bazel(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    graph_tool(words, cx, Reason::BazelBuild, Reason::BazelTest)
}

pub(super) fn buck2(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    graph_tool(words, cx, Reason::Buck2Build, Reason::Buck2Test)
}

/// `ninja [-C dir] [-f file] [-j N] [-k N] [-l N] [-v] [targets]`. Tool
/// (`-t`), dry-run, debug and warning modes are not a build.
pub(super) fn ninja(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    let mut args = words.get(1..).unwrap_or_default().iter();
    while let Some(arg) = args.next() {
        cx.charge(1 + arg.len())?;
        if cx.one_of(arg, &["-C", "-f", "-j", "-k", "-l"])? {
            args.next().ok_or(Reason::UnresolvedCommand)?;
            continue;
        }
        if !arg.starts_with('-') || cx.one_of(arg, &["-v", "--verbose", "--quiet"])? {
            continue;
        }
        let value = ["-j", "-k", "-l"]
            .iter()
            .find_map(|option| arg.strip_prefix(option))
            .ok_or(Reason::UnresolvedCommand)?;
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Reason::UnresolvedCommand);
        }
    }
    recognized(JobClass::Build, Reason::NinjaBuild)
}

/// `meson compile …`; `--clean` removes outputs instead of building.
pub(super) fn meson(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    let args = words.get(2..).unwrap_or_default();
    if reporting(args, cx)? || args_contain(args, "--clean", cx)? {
        return Err(Reason::UnresolvedCommand);
    }
    recognized(JobClass::Build, Reason::MesonBuild)
}

fn args_contain(args: &[String], option: &str, cx: &mut Context<'_>) -> Result<bool, Reason> {
    for arg in args {
        if cx.eq(arg, option)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// At least one input operand and no reporting option. Options that take a
/// separate value are skipped with it, so the value is not an input.
fn has_input(
    args: &[String],
    valued: &[&str],
    reports: &[&str],
    cx: &mut Context<'_>,
) -> Result<bool, Reason> {
    let mut input = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        cx.charge(1 + arg.len())?;
        if cx.one_of(arg, REPORTING)?
            || cx.one_of(arg, reports)?
            || arg.starts_with("-print-")
            || arg.starts_with("-dump")
        {
            return Ok(false);
        }
        if cx.one_of(arg, valued)? {
            args.next();
        } else if !arg.starts_with('-') {
            input = true;
        }
    }
    Ok(input)
}

/// Compiler options whose value is a separate argument.
const COMPILER_VALUED: &[&str] = &[
    "-o",
    "-I",
    "-D",
    "-U",
    "-include",
    "-isystem",
    "-x",
    "-MF",
    "-MT",
    "-MQ",
    "-L",
    "-l",
    "-arch",
    "-target",
    "-Xclang",
    "-Xlinker",
    "-isysroot",
];

fn compiler(
    words: &[String],
    cx: &mut Context<'_>,
    reason: Reason,
) -> Result<Classification, Reason> {
    let args = words.get(1..).unwrap_or_default();
    if has_input(args, COMPILER_VALUED, &["-###"], cx)? {
        recognized(JobClass::Build, reason)
    } else {
        Err(Reason::UnresolvedCommand)
    }
}

pub(super) fn clang(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    compiler(words, cx, Reason::ClangBuild)
}

pub(super) fn gcc(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    compiler(words, cx, Reason::GccBuild)
}

/// `clang-tidy files… [-- compiler options]`.
pub(super) fn clang_tidy(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    let args = words.get(1..).unwrap_or_default();
    let own = args.split(|arg| arg == "--").next().unwrap_or_default();
    let reports = &[
        "-list-checks",
        "--list-checks",
        "-dump-config",
        "--dump-config",
        "-explain-config",
        "--explain-config",
    ];
    if has_input(own, &["-p", "-checks", "-config"], reports, cx)? {
        recognized(JobClass::Lint, Reason::ClangTidyLint)
    } else {
        Err(Reason::UnresolvedCommand)
    }
}

/// `cppcheck [options] paths…`.
pub(super) fn cppcheck(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    let args = words.get(1..).unwrap_or_default();
    if has_input(
        args,
        &["-I", "-D", "-U", "-i", "-j"],
        &["--doc", "--errorlist"],
        cx,
    )? {
        recognized(JobClass::Lint, Reason::CppcheckLint)
    } else {
        Err(Reason::UnresolvedCommand)
    }
}
