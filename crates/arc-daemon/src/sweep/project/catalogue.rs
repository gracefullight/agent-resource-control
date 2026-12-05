//! The versioned catalogue of known generated paths (SRS 12.14, DEC-020):
//! internal data the user does not edit. A directory is a candidate only
//! when its name is listed here *and* Git reports it ignored; everything
//! else, including `.env` and other ignored files, is never a candidate.
use arc_ipc::sweep::project::{BUILD_OUTPUT_DAYS, DEPENDENCY_DAYS};

/// Recorded with every candidate's evidence so a later catalogue change is
/// visible in the ledger.
pub(crate) const VERSION: &str = "project-catalogue.v1";

/// Build outputs swept after [`BUILD_OUTPUT_DAYS`] (`sweeper.build_artifacts`).
pub(crate) const BUILD_OUTPUTS: [&str; 17] = [
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".cache",
    ".parcel-cache",
    "coverage",
    ".pytest_cache",
    "__pycache__",
    ".mypy_cache",
    ".gradle",
    "DerivedData",
    ".build",
];
/// `cmake-build-*/`.
pub(crate) const BUILD_OUTPUT_PREFIX: &str = "cmake-build-";
/// `bin/` and `obj/`, only beside a .NET project or solution file.
pub(crate) const DOTNET_OUTPUTS: [&str; 2] = ["bin", "obj"];
const DOTNET_PROJECTS: [&str; 4] = [".csproj", ".fsproj", ".vbproj", ".sln"];
/// Dependency directories swept after [`DEPENDENCY_DAYS`], only while
/// `sweeper.dependency_dirs` is ON.
pub(crate) const DEPENDENCIES: [&str; 6] = [
    "node_modules",
    ".venv",
    "venv",
    ".tox",
    "Pods",
    ".dart_tool",
];
/// `vendor/` (Go, PHP), only beside its lockfile.
pub(crate) const VENDOR: &str = "vendor";
const VENDOR_LOCKFILES: [&str; 2] = ["go.sum", "composer.lock"];
/// Root lockfiles that make every `node_modules/` of a repository one
/// candidate (hoisted monorepo installs, SWP-031).
pub(crate) const NODE_LOCKFILES: [&str; 5] = [
    "pnpm-lock.yaml",
    "package-lock.json",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];

/// Local database files (SWP-031), matched by name only (contents are never
/// read): SQLite and DuckDB files, with their journals.
const LOCAL_DATABASES: [&[u8]; 5] = [b".db", b".sqlite", b".sqlite3", b".db3", b".duckdb"];
const DATABASE_JOURNALS: [&[u8]; 3] = [b"-wal", b"-shm", b"-journal"];

pub(crate) fn staging_name(name: &[u8]) -> bool {
    name.starts_with(b".arc-sweep-removal-")
}

/// Project data that is never deleted wherever it appears (SWP-031): Git
/// metadata, `.env` files and local databases. A candidate tree that holds
/// one is protected, and removal stops before unlinking one.
pub(crate) fn protected_name(name: &[u8]) -> bool {
    if name == b".git" || name == b".env" || name.starts_with(b".env.") || staging_name(name) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    let base = DATABASE_JOURNALS
        .iter()
        .find_map(|journal| lower.strip_suffix(*journal))
        .unwrap_or(&lower);
    LOCAL_DATABASES
        .iter()
        .any(|suffix| base.len() > suffix.len() && base.ends_with(suffix))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Class {
    BuildOutput,
    Dependency,
}
impl Class {
    pub(crate) fn from_wire(value: &str) -> Option<Self> {
        match value {
            "build_output" => Some(Self::BuildOutput),
            "dependency_dir" => Some(Self::Dependency),
            _ => None,
        }
    }
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::BuildOutput => "build_output",
            Self::Dependency => "dependency_dir",
        }
    }
    pub(crate) const fn resource_type(self) -> &'static str {
        match self {
            Self::BuildOutput => "project_build_output",
            Self::Dependency => "project_dependency_dir",
        }
    }
    pub(crate) const fn gc_reason(self) -> &'static str {
        match self {
            Self::BuildOutput => "stale build output",
            Self::Dependency => "unused dependency directory",
        }
    }
    pub(crate) const fn days(self) -> u64 {
        match self {
            Self::BuildOutput => BUILD_OUTPUT_DAYS,
            Self::Dependency => DEPENDENCY_DAYS,
        }
    }
}

/// The class of a directory named `name` whose parent directory holds the
/// entries `siblings`, or `None` when it is not catalogued.
pub(crate) fn classify(name: &str, siblings: &[String]) -> Option<Class> {
    let beside = |suffixes: &[&str]| {
        siblings
            .iter()
            .any(|entry| suffixes.iter().any(|suffix| entry.ends_with(suffix)))
    };
    if BUILD_OUTPUTS.contains(&name)
        || (name.starts_with(BUILD_OUTPUT_PREFIX) && name.len() > BUILD_OUTPUT_PREFIX.len())
        || (DOTNET_OUTPUTS.contains(&name) && beside(&DOTNET_PROJECTS))
    {
        return Some(Class::BuildOutput);
    }
    if DEPENDENCIES.contains(&name)
        || (name == VENDOR
            && siblings
                .iter()
                .any(|entry| VENDOR_LOCKFILES.contains(&entry.as_str())))
    {
        return Some(Class::Dependency);
    }
    None
}
