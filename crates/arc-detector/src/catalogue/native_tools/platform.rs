//! .NET (SRS L693): `dotnet build`, `dotnet publish`, `dotnet test`,
//! `dotnet format` (with or without `--verify-no-changes`) and `msbuild`.
//! The .NET analyzers run inside the compiler during `dotnet build`; they
//! have no separate invocation and add no form here.
use super::{arguments, recognized, unresolved};
use crate::{
    registry::{Context, Entry},
    Classification, JobClass as C, Reason as R,
};

pub(super) const DOTNET: Entry = Entry {
    family: "dotnet",
    heads: &["dotnet"],
    subcommands: &["build", "publish", "test", "format"],
    recognize: dotnet,
    vocabulary: &[R::DotnetBuild, R::DotnetTest, R::DotnetLint],
};
pub(super) const MSBUILD: Entry = Entry {
    family: "msbuild",
    heads: &["msbuild"],
    subcommands: &[],
    recognize: msbuild,
    vocabulary: &[R::MsbuildBuild],
};

const DOTNET_HELP: &[&str] = &["-h", "-?", "--help", "--version", "--info"];

fn dotnet(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    let Some((verb, options)) = args.split_first() else {
        return Ok(unresolved());
    };
    if options
        .iter()
        .any(|word| DOTNET_HELP.contains(&word.as_str()))
    {
        return Ok(unresolved());
    }
    Ok(match verb.as_str() {
        "build" | "publish" => recognized(C::Build, R::DotnetBuild),
        "test" => recognized(C::Test, R::DotnetTest),
        "format" => recognized(C::Lint, R::DotnetLint),
        _ => unresolved(),
    })
}

/// Targets an MSBuild build may name; anything else (custom targets,
/// `Restore`, `Test`) is not provably a build.
const MSBUILD_TARGETS: &[&str] = &["build", "rebuild", "publish", "pack", "clean"];

fn msbuild(words: &[String], cx: &mut Context<'_>) -> Result<Classification, R> {
    let args = arguments(words, cx)?;
    for word in args {
        let lower = word.to_ascii_lowercase();
        let option = lower.strip_prefix('-').or_else(|| lower.strip_prefix('/'));
        let Some(option) = option else {
            continue;
        };
        if matches!(
            option,
            "h" | "help" | "?" | "version" | "ver" | "pp" | "preprocess"
        ) || option.starts_with("pp:")
            || option.starts_with("preprocess:")
        {
            return Ok(unresolved());
        }
        let targets = option
            .strip_prefix("t:")
            .or_else(|| option.strip_prefix("target:"));
        if let Some(targets) = targets {
            let names: Vec<&str> = targets.split([';', ',']).collect();
            if names.iter().any(|name| !MSBUILD_TARGETS.contains(name))
                || names.iter().all(|name| *name == "clean")
            {
                return Ok(unresolved());
            }
        }
    }
    Ok(recognized(C::Build, R::MsbuildBuild))
}
