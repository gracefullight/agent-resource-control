//! Lane C: long-running dev-server and watch forms (TRF-019; SRS §8.1
//! L649-650, §9.11 L991). Each recognized form reports one reason declared
//! in [`crate::long_lease::VOCABULARY`] with its DEV_SERVER or WATCH class.
//!
//! The forms are the finite list of `closing.md` TRF-019 items 1-9, read
//! from official tool documentation (retrieved 2026-11-26):
//! - Vite CLI <https://vite.dev/guide/cli>: "Start Vite dev server in the
//!   current directory. `vite dev` and `vite serve` are aliases for `vite`."
//!   → `vite`, `vite dev`, `vite serve` are DEV_SERVER VITE_DEV.
//! - Next.js CLI <https://nextjs.org/docs/app/api-reference/cli/next>:
//!   "`dev` Starts Next.js in development mode with Hot Module Reloading"
//!   → `next dev` is DEV_SERVER NEXT_DEV.
//! - webpack CLI <https://webpack.js.org/api/cli/>: "`serve|server|s` Run the
//!   `webpack-dev-server`" and "`--watch, -w` Watch for file changes"
//!   → `webpack serve` is DEV_SERVER WEBPACK_SERVE; `webpack --watch` and
//!   `webpack -w` are WATCH WEBPACK_WATCH.
//! - TypeScript compiler options
//!   <https://www.typescriptlang.org/docs/handbook/compiler-options.html>:
//!   "`--watch` Watch input files" (`-w` in `tsc --help`) → `tsc --watch` and
//!   `tsc -w` are WATCH TSC_WATCH.
//! - cargo-watch <https://github.com/watchexec/cargo-watch>: `cargo watch
//!   [-x command]...` runs a Cargo command on changes (default `check`), with
//!   `-c` (clear), `-q` (quiet), `-w <path>` and `-s <cmd>` → `cargo watch`
//!   with only those options is WATCH CARGO_WATCH.
//!
//! Recognition is exact: any other word (an unlisted option, `vite build
//! --watch`, `tsc -w --noEmit`) leaves the form to its previous route. The
//! heads `vite`, `webpack` and `tsc` belong to the JS/TS entries of
//! `catalogue::scripts_python`, which ask [`form`] first, so the registry
//! keeps one entry per (head, key); this slice registers only `next dev`
//! and `cargo watch`. A Bun or package script whose one leaf is a form
//! reports the leaf's own record (`scripts::resolver`).
use crate::{
    registry::{Context, Entry},
    Classification, JobClass as C, Reason as R,
};
use std::path::Path;

/// The long-running record of `words` (program first), or `None`. Pure
/// syntax: no lookup, environment or I/O; callers charge the words.
pub(crate) fn form(words: &[String]) -> Option<Classification> {
    let (program, rest) = words.split_first()?;
    let name = Path::new(program).file_name()?.to_str()?;
    let args: Vec<&str> = rest.iter().map(String::as_str).collect();
    let (class, reason) = match (name, args.as_slice()) {
        ("vite", [] | ["dev"] | ["serve"]) => (C::DevServer, R::ViteDev),
        ("next", ["dev"]) => (C::DevServer, R::NextDev),
        ("webpack", ["serve"]) => (C::DevServer, R::WebpackServe),
        ("webpack", ["--watch"] | ["-w"]) => (C::Watch, R::WebpackWatch),
        ("tsc", ["--watch"] | ["-w"]) => (C::Watch, R::TscWatch),
        ("cargo", ["watch", options @ ..]) if cargo_watch(options) => (C::Watch, R::CargoWatch),
        _ => return None,
    };
    Some(Classification::recognized(class, reason))
}

/// Only the documented cargo-watch options; each value is one plain word.
fn cargo_watch(mut options: &[&str]) -> bool {
    while let Some((option, rest)) = options.split_first() {
        options = match *option {
            "-c" | "--clear" | "-q" | "--quiet" => rest,
            "-x" | "--exec" | "-s" | "--shell" | "-w" | "--watch" => match rest.split_first() {
                Some((value, rest)) if !value.is_empty() && !value.starts_with('-') => rest,
                _ => return false,
            },
            _ => return false,
        };
    }
    true
}

fn recognize(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    cx.charge(words.iter().map(|word| 20 + 4 * word.len()).sum())?;
    Ok(form(words).unwrap_or_else(|| Classification::unresolved(R::UnresolvedCommand)))
}

/// The heads no other entry claims: `next dev` and the `cargo watch` key
/// (the core Cargo family and `cargo-catalogue` claim other subcommands).
/// Entry vocabularies name catalogue reasons only (`registry_contract`);
/// the long-lease reasons are declared once, in `long_lease::VOCABULARY`,
/// so these vocabularies are empty, as for the graph families.
pub const ENTRIES: &[Entry] = &[
    Entry {
        family: "next-dev",
        heads: &["next"],
        subcommands: &["dev"],
        recognize,
        vocabulary: &[],
    },
    Entry {
        family: "cargo-watch",
        heads: &["cargo"],
        subcommands: &["watch"],
        recognize,
        vocabulary: &[],
    },
];

#[cfg(test)]
mod tests;
