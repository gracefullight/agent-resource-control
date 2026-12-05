//! Lane A: Gradle and ./gradlew, Maven, dotnet, msbuild, xcodebuild, swiftlint, SwiftFormat lint, detekt, ktlint, the remaining cargo forms (check, doc, package, nextest) and the remaining go forms (go install, gotestsum, golangci-lint, staticcheck).
//!
//! Recognition is pure and bounded (SRS §8.3 L683-699, DET-003, DEC-011):
//! the class follows the executed tool and the task or subcommand it runs,
//! read from argv alone. No path, environment, installed tool, Gradle or
//! Maven project is evaluated. Every word is charged before it is read. A
//! form outside the grammar below is UNKNOWN/UNRESOLVED_COMMAND/OBSERVE, and
//! several recognized tasks of different classes in one invocation are
//! UNKNOWN/UNRESOLVED_COMPOUND/OBSERVE. Watch, help, version and dry-run
//! modes never run the job kind they name, so they stay UNKNOWN.
use crate::{
    registry::{Context, Entry},
    Classification, JobClass, Reason,
};

mod apple;
mod jvm;
mod platform;
mod toolchains;

#[cfg(test)]
mod tests;

/// This lane's registered families.
pub const ENTRIES: &[Entry] = &[
    jvm::GRADLE,
    jvm::MAVEN,
    jvm::DETEKT,
    jvm::KTLINT,
    platform::DOTNET,
    platform::MSBUILD,
    apple::XCODEBUILD,
    apple::SWIFTLINT,
    apple::SWIFTFORMAT,
    toolchains::CARGO,
    toolchains::GO_INSTALL,
    toolchains::GOTESTSUM,
    toolchains::GOLANGCI_LINT,
    toolchains::STATICCHECK,
];

/// The arguments after the program, each charged before it is inspected.
fn arguments<'a>(words: &'a [String], cx: &mut Context<'_>) -> Result<&'a [String], Reason> {
    let rest = words.get(1..).unwrap_or_default();
    for word in rest {
        cx.charge(
            word.len()
                .checked_mul(2)
                .and_then(|n| n.checked_add(1))
                .ok_or(Reason::WorkLimit)?,
        )?;
    }
    Ok(rest)
}

fn recognized(class: JobClass, reason: Reason) -> Classification {
    Classification::recognized(class, reason)
}

fn unresolved() -> Classification {
    Classification::unresolved(Reason::UnresolvedCommand)
}

/// `name` is `prefix` or `prefix` followed by an upper-case word
/// (`assemble`, `assembleDebug`; never `assembler`).
fn prefixed(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// The class of a run of recognized tasks or goals: every classed one must
/// agree; neutral ones (`clean`) do not change it; none at all is UNKNOWN.
#[derive(Default)]
struct Tasks {
    class: Option<(JobClass, Reason)>,
    mixed: bool,
    unknown: bool,
}

impl Tasks {
    /// `Some(pair)` is a classed task, `None` a neutral one.
    fn add(&mut self, task: Option<(JobClass, Reason)>) {
        if let Some(pair) = task {
            match self.class {
                Some(existing) if existing != pair => self.mixed = true,
                _ => self.class = Some(pair),
            }
        }
    }
    fn reject(&mut self) {
        self.unknown = true;
    }
    fn result(self) -> Classification {
        match self.class {
            _ if self.unknown => unresolved(),
            Some(_) if self.mixed => Classification::unresolved(Reason::UnresolvedCompound),
            Some((class, reason)) => recognized(class, reason),
            None => unresolved(),
        }
    }
}
