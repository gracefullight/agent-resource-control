//! Lane C: npm, pnpm and yarn build and test shorthands through the script
//! resolver, the JS/TS tools and the Python tools (DET-003; SRS §8.3 L685
//! and L686).
//!
//! Each tool family is one [`Entry`] here plus its rule tests; the core
//! classifier, the registry and the vocabulary are not edited. A family is
//! classified by the executed tool and its job kind (DEC-011): an accepted
//! form returns its catalogue reason, every other form of a claimed head
//! UNKNOWN/UNRESOLVED_COMMAND/OBSERVE.
//!
//! npm, pnpm and Yarn scripts need the package manifest, which only the
//! script resolver reads (`scripts::resolver`, through the caller's bounded
//! metadata adapter). Their entries therefore keep the syntax-only UNKNOWN on
//! this route, exactly as the protocol-1 rules answer it. Each claims only
//! the catalogue's build and test shorthands, the forms the resolver's
//! `runner_call` accepts, so `arcctl classify` hands exactly those single
//! invocations to the same resolver `arcctl exec` uses, which classifies the
//! script by its leaves and keeps the existing BUN_SCRIPT_* reasons. Any
//! other script of these runners keeps its previous route on both commands.
use crate::registry::{Context, Entry};
use crate::{Classification, Reason};

mod grammar;
mod js;
mod python_tools;
#[cfg(test)]
mod route_tests;
#[cfg(test)]
mod tests;

/// npm, pnpm and Yarn: the protocol-1 syntax-only answer, unchanged.
fn runners(words: &[String], cx: &mut Context<'_>) -> Result<Classification, Reason> {
    let script = cx.one_of(&words[0], &["npm", "pnpm"])?
        && match words.get(1) {
            Some(word) => cx.eq(word, "run")?,
            None => false,
        };
    Ok(Classification::unresolved(if script {
        Reason::UnresolvedScript
    } else {
        Reason::UnresolvedCommand
    }))
}

/// The claimed shorthand keys of each runner (`scripts::commands::runner_call`).
const NPM_KEYS: &[&str] = &[
    "run build",
    "run test",
    "run-script build",
    "run-script test",
    "test",
    "t",
    "tst",
];
const PNPM_KEYS: &[&str] = &["run build", "run test", "build", "test", "t", "tst"];
const YARN_KEYS: &[&str] = &["run build", "run test", "build", "test"];

const RUNNERS: [Entry; 3] = [
    js::entry("npm-scripts", &["npm"], NPM_KEYS, runners, &[]),
    js::entry("pnpm-scripts", &["pnpm"], PNPM_KEYS, runners, &[]),
    js::entry("yarn-scripts", &["yarn"], YARN_KEYS, runners, &[]),
];

const fn all<const N: usize>() -> [Entry; N] {
    let mut out = [RUNNERS[0]; N];
    let (mut at, mut i) = (0, 0);
    while i < RUNNERS.len() {
        out[at] = RUNNERS[i];
        (at, i) = (at + 1, i + 1);
    }
    i = 0;
    while i < js::ENTRIES.len() {
        out[at] = js::ENTRIES[i];
        (at, i) = (at + 1, i + 1);
    }
    i = 0;
    while i < python_tools::ENTRIES.len() {
        out[at] = python_tools::ENTRIES[i];
        (at, i) = (at + 1, i + 1);
    }
    assert!(at == N, "every lane C family is listed once");
    out
}

const ALL: [Entry; RUNNERS.len() + js::ENTRIES.len() + python_tools::ENTRIES.len()] = all();

/// This lane's registered families.
pub const ENTRIES: &[Entry] = &ALL;
