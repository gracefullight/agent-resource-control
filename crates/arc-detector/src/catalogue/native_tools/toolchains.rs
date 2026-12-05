//! The remaining Rust and Go forms (SRS L687-L688): `cargo check`, `cargo
//! doc`, `cargo package`, `cargo nextest run`, `go install`, `gotestsum`,
//! `golangci-lint run` and `staticcheck`. `cargo` and `go` are core heads:
//! these entries claim only subcommands the core families do not, and the
//! registry lets them replace only a core UNKNOWN.
use super::{arguments, recognized, unresolved};
use crate::{
    registry::{Context, Entry},
    Classification, JobClass as C, Reason as R,
};

pub(super) const CARGO: Entry = Entry {
    family: "cargo-catalogue",
    heads: &["cargo"],
    subcommands: &["check", "doc", "package", "nextest"],
    recognize: cargo,
    vocabulary: &[R::CargoCheck, R::CargoDoc, R::CargoPackage, R::CargoNextest],
};
pub(super) const GO_INSTALL: Entry = Entry {
    family: "go-install",
    heads: &["go"],
    subcommands: &["install"],
    recognize: go_install,
    vocabulary: &[R::GoInstall],
};
pub(super) const GOTESTSUM: Entry = Entry {
    family: "gotestsum",
    heads: &["gotestsum"],
    subcommands: &[],
    recognize: gotestsum,
    vocabulary: &[R::GotestsumTest],
};
pub(super) const GOLANGCI_LINT: Entry = Entry {
    family: "golangci-lint",
    heads: &["golangci-lint"],
    subcommands: &["run"],
    recognize: golangci_lint,
    vocabulary: &[R::GolangciLint],
};
pub(super) const STATICCHECK: Entry = Entry {
    family: "staticcheck",
    heads: &["staticcheck"],
    subcommands: &[],
    recognize: staticcheck,
    vocabulary: &[R::StaticcheckLint],
};

const HELP: &[&str] = &["-h", "-help", "--help", "-V", "--version", "-version"];

fn helps(args: &[String]) -> bool {
    args.iter().any(|word| HELP.contains(&word.as_str()))
}

fn cargo(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let Some((verb, rest)) = args.split_first() else {
        return Ok(unresolved());
    };
    if helps(rest) {
        return Ok(unresolved());
    }
    Ok(match verb.as_str() {
        "check" => recognized(C::Build, R::CargoCheck),
        // `--open` also launches a browser on the result.
        "doc" if !rest.iter().any(|word| word == "--open") => recognized(C::Build, R::CargoDoc),
        // `--list` only prints the file list.
        "package" if !rest.iter().any(|word| word == "--list" || word == "-l") => {
            recognized(C::Build, R::CargoPackage)
        }
        "nextest"
            if rest
                .first()
                .is_some_and(|word| word == "run" || word == "r") =>
        {
            recognized(C::Test, R::CargoNextest)
        }
        _ => unresolved(),
    })
}

fn go_install(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    Ok(match args.split_first() {
        Some((verb, rest)) if verb == "install" && !helps(rest) => {
            recognized(C::Build, R::GoInstall)
        }
        _ => unresolved(),
    })
}

/// gotestsum modes that do not run one bounded test pass: watch mode, an
/// arbitrary replacement or post-run command, and the `tool` subcommand.
const GOTESTSUM_REFUSED: &[&str] = &[
    "--watch",
    "--raw-command",
    "--post-run-command",
    "tool",
    "help",
];

fn gotestsum(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    // Words after `--` are `go test` arguments, not gotestsum options.
    let own = args
        .iter()
        .position(|word| word == "--")
        .map_or(args, |at| &args[..at]);
    let refused = |word: &String| {
        let name = word.split_once('=').map_or(word.as_str(), |(key, _)| key);
        GOTESTSUM_REFUSED.contains(&name)
    };
    Ok(if helps(own) || own.iter().any(refused) {
        unresolved()
    } else {
        recognized(C::Test, R::GotestsumTest)
    })
}

fn golangci_lint(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    Ok(match args.split_first() {
        Some((verb, rest)) if verb == "run" && !helps(rest) => recognized(C::Lint, R::GolangciLint),
        _ => unresolved(),
    })
}

/// staticcheck modes that report on the tool instead of checking code.
const STATICCHECK_REFUSED: &[&str] = &["-explain", "-list-checks", "-merge", "-debug.version"];

fn staticcheck(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let refused = |word: &String| {
        let name = word.split_once('=').map_or(word.as_str(), |(key, _)| key);
        STATICCHECK_REFUSED.contains(&name)
    };
    Ok(if helps(args) || args.iter().any(refused) {
        unresolved()
    } else {
        recognized(C::Lint, R::StaticcheckLint)
    })
}
