//! Lane B: static make, just and task target tracing over the captured
//! project files, bazel, buck2, ninja, meson compile, clang, gcc,
//! clang-tidy and cppcheck (DET-003 C/C++ row, DET-010; SRS L694, L698,
//! L707-L711, L771).
//!
//! `make`, `just` and `task` read only the project file the CLI captured
//! through the bounded metadata reader and the project analysis cache
//! ([`crate::registry::Context`] files); they never execute the tool or
//! scan sources. The requested goals are traced statically ([`graph`]) and
//! every recipe leaf is classified through the core classifier, so the
//! result is the leaf's own single-class record, COMPOUND_LOCAL,
//! COMPOUND_MIXED or UNRESOLVED_COMPOUND (DEC-011: the executed tool, not
//! the target name, decides). Dynamic expansion, variables, includes,
//! cycles and over-limit graphs are UNKNOWN/OBSERVE with the existing
//! UNRESOLVED_EXPANSION, UNRESOLVED_SCRIPT and INVOCATION_LIMIT reasons.
//! The other families recognize their argv only. A binary no entry claims
//! (an arbitrary GoogleTest executable) stays UNRESOLVED_COMMAND.
mod graph;
mod just;
mod make;
mod taskfile;
mod tools;

pub use graph::MAX_GRAPH_EDGES;

use crate::{
    registry::{Context, Entry},
    scripts::cache::ProjectFileKind,
    Classification, Reason,
};
use graph::DefaultGoal;

fn make(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    graph::run(
        words,
        cx,
        ProjectFileKind::Makefile,
        make::parse,
        DefaultGoal::First,
    )
}

fn just(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    graph::run(
        words,
        cx,
        ProjectFileKind::Justfile,
        just::parse,
        DefaultGoal::First,
    )
}

fn task(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    graph::run(
        words,
        cx,
        ProjectFileKind::Taskfile,
        taskfile::parse,
        DefaultGoal::Named("default"),
    )
}

const fn entry(
    family: &'static str,
    heads: &'static [&'static str],
    subcommands: &'static [&'static str],
    recognize: crate::registry::Recognize,
    vocabulary: &'static [Reason],
) -> Entry {
    Entry {
        family,
        heads,
        subcommands,
        recognize,
        vocabulary,
    }
}

/// This lane's registered families. Graph families report their leaves'
/// reasons, so their own vocabulary is empty.
pub const ENTRIES: &[Entry] = &[
    entry("make", &["make", "gmake"], &[], make, &[]),
    entry("just", &["just"], &[], just, &[]),
    entry("task", &["task"], &[], task, &[]),
    entry(
        "bazel",
        &["bazel"],
        &["build", "test"],
        tools::bazel,
        &[Reason::BazelBuild, Reason::BazelTest],
    ),
    entry(
        "buck2",
        &["buck2"],
        &["build", "test"],
        tools::buck2,
        &[Reason::Buck2Build, Reason::Buck2Test],
    ),
    entry(
        "ninja",
        &["ninja"],
        &[],
        tools::ninja,
        &[Reason::NinjaBuild],
    ),
    entry(
        "meson",
        &["meson"],
        &["compile"],
        tools::meson,
        &[Reason::MesonBuild],
    ),
    entry(
        "clang",
        &["clang", "clang++"],
        &[],
        tools::clang,
        &[Reason::ClangBuild],
    ),
    entry("gcc", &["gcc", "g++"], &[], tools::gcc, &[Reason::GccBuild]),
    entry(
        "clang-tidy",
        &["clang-tidy"],
        &[],
        tools::clang_tidy,
        &[Reason::ClangTidyLint],
    ),
    entry(
        "cppcheck",
        &["cppcheck"],
        &[],
        tools::cppcheck,
        &[Reason::CppcheckLint],
    ),
];

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tools_tests;
