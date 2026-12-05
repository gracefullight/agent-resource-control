//! The frozen Phase 4 learning key (SRS 11.3): job class, build-tool family,
//! the client's opaque project key digest and the host OS/architecture.
//!
//! A signature is derived only from the detector's classification and the
//! 64-hex project digest. It never contains a vendor name, a raw path, a
//! command line or an argument, so Claude Code and Codex running the same
//! Cargo build in the same repository share one learned cost (SRS 11.3).
use arc_detector::{Classification, Reason as R};
use arc_traffic::{decide, Active, Decision, Policy, TrafficClass};
use serde::{Deserialize, Serialize};

/// The build-tool family of a matched detector reason; closed, with
/// `Unknown` for every reason that names no tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ToolFamily {
    Cargo,
    Go,
    Swift,
    Cmake,
    Bun,
    Python,
    Docker,
    Gradle,
    Maven,
    Dotnet,
    Xcode,
    Kotlin,
    Bazel,
    Buck2,
    Ninja,
    Meson,
    Cc,
    Javascript,
    Unknown,
}

impl ToolFamily {
    pub fn of(reason: R) -> Self {
        match reason {
            R::CargoBuild
            | R::CargoTest
            | R::CargoClippy
            | R::CargoFmt
            | R::CargoCheck
            | R::CargoDoc
            | R::CargoPackage
            | R::CargoNextest
            | R::CargoWatch => Self::Cargo,
            R::GoBuild
            | R::GoTest
            | R::GoVet
            | R::GoInstall
            | R::GotestsumTest
            | R::GolangciLint
            | R::StaticcheckLint => Self::Go,
            R::SwiftBuild | R::SwiftTest | R::SwiftlintLint | R::SwiftformatLint => Self::Swift,
            R::CmakeBuild | R::Ctest => Self::Cmake,
            R::BunTest
            | R::BunScriptBuild
            | R::BunScriptTest
            | R::BunScriptLint
            | R::BunScriptTypecheck => Self::Bun,
            R::PythonPytest
            | R::PythonUnittest
            | R::PythonBuild
            | R::UvBuild
            | R::PoetryBuild
            | R::HatchBuild
            | R::ToxTest
            | R::NoxTest
            | R::RuffLint
            | R::Mypy
            | R::Pyright
            | R::PylintLint => Self::Python,
            R::LocalEndpointBuild => Self::Docker,
            R::GradleBuild | R::GradleTest | R::GradleLint => Self::Gradle,
            R::MavenBuild | R::MavenTest | R::MavenLint => Self::Maven,
            R::DotnetBuild | R::DotnetTest | R::DotnetLint | R::MsbuildBuild => Self::Dotnet,
            R::XcodebuildBuild | R::XcodebuildTest => Self::Xcode,
            R::DetektLint | R::KtlintLint => Self::Kotlin,
            R::BazelBuild | R::BazelTest => Self::Bazel,
            R::Buck2Build | R::Buck2Test => Self::Buck2,
            R::NinjaBuild => Self::Ninja,
            R::MesonBuild => Self::Meson,
            R::ClangBuild | R::GccBuild | R::ClangTidyLint | R::CppcheckLint => Self::Cc,
            R::ViteBuild
            | R::WebpackBuild
            | R::EsbuildBuild
            | R::TsupBuild
            | R::VitestTest
            | R::JestTest
            | R::PlaywrightTest
            | R::CypressTest
            | R::BiomeLint
            | R::EslintLint
            | R::TscNoemit
            | R::OxlintLint
            | R::ViteDev
            | R::NextDev
            | R::WebpackServe
            | R::WebpackWatch
            | R::TscWatch => Self::Javascript,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cargo => "CARGO",
            Self::Go => "GO",
            Self::Swift => "SWIFT",
            Self::Cmake => "CMAKE",
            Self::Bun => "BUN",
            Self::Python => "PYTHON",
            Self::Docker => "DOCKER",
            Self::Gradle => "GRADLE",
            Self::Maven => "MAVEN",
            Self::Dotnet => "DOTNET",
            Self::Xcode => "XCODE",
            Self::Kotlin => "KOTLIN",
            Self::Bazel => "BAZEL",
            Self::Buck2 => "BUCK2",
            Self::Ninja => "NINJA",
            Self::Meson => "MESON",
            Self::Cc => "CC",
            Self::Javascript => "JAVASCRIPT",
            Self::Unknown => "UNKNOWN",
        }
    }
}

/// The learning key of one short local job (Build, Test, Lint or
/// Typecheck). Long leases, remote and unknown work are never learned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkloadSignature {
    pub class: TrafficClass,
    pub tool_family: ToolFamily,
    /// The existing 64 lowercase hex project digest, or `None` without one.
    pub project_key: Option<String>,
    /// `std::env::consts::OS` and `ARCH`, for example `macos-aarch64`.
    pub os_arch: String,
}

impl WorkloadSignature {
    /// The signature of a classified job on this host, or `None` when the job
    /// takes no short-job window or the project key is not a 64-hex digest.
    pub fn derive(classification: &Classification, project_key: Option<&str>) -> Option<Self> {
        Self::derive_on(classification, project_key, &host_os_arch())
    }

    /// As [`Self::derive`], for an explicit `os_arch` (tests and reads).
    pub fn derive_on(
        classification: &Classification,
        project_key: Option<&str>,
        os_arch: &str,
    ) -> Option<Self> {
        let class = match decide(*classification, Active::default(), &Policy::default(), true) {
            Ok(Decision::Admit { class, .. }) => class,
            _ => return None,
        };
        if project_key.is_some_and(|key| !valid_project_key(key)) {
            return None;
        }
        Some(Self {
            class,
            tool_family: ToolFamily::of(classification.reason),
            project_key: project_key.map(str::to_owned),
            os_arch: os_arch.to_owned(),
        })
    }

    /// The stored key: `CLASS|FAMILY|<project digest or ->|os-arch`. Holds no
    /// path, name or vendor; at most 128 bytes.
    pub fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            class_tag(self.class),
            self.tool_family.as_str(),
            self.project_key.as_deref().unwrap_or("-"),
            self.os_arch
        )
    }
}

/// The stored tag of a short-job class (`BUILD`, `TEST`, `LINT`, `TYPECHECK`).
pub fn class_tag(class: TrafficClass) -> &'static str {
    match class {
        TrafficClass::Build => "BUILD",
        TrafficClass::Test => "TEST",
        TrafficClass::Lint => "LINT",
        TrafficClass::Typecheck => "TYPECHECK",
    }
}

/// This host's `os-arch`.
pub fn host_os_arch() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn valid_project_key(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn classify(argv: &[&str]) -> Classification {
        let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
        arc_detector::classify_argv(&argv)
    }

    /// SRS 11.3: learning keys on the workload, never on the vendor or a
    /// raw path. The vendor is not an input at all, and two raw program
    /// paths of the same tool in the same project give one signature.
    #[test]
    fn commands_that_differ_only_in_vendor_or_raw_path_share_one_signature() {
        let project = "ab".repeat(32);
        // Claude Code and Codex in two worktrees of one project: the raw
        // manifest path differs, the project digest is the same.
        let claude = classify(&[
            "cargo",
            "build",
            "--release",
            "--manifest-path",
            "/Users/alex/work/claude-tree/Cargo.toml",
        ]);
        let codex = classify(&[
            "cargo",
            "build",
            "--release",
            "--manifest-path",
            "/private/tmp/codex-tree/Cargo.toml",
        ]);
        let a = WorkloadSignature::derive(&claude, Some(&project)).unwrap();
        let b = WorkloadSignature::derive(&codex, Some(&project)).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.key(), b.key());
        assert_eq!(a.class, TrafficClass::Build);
        assert_eq!(a.tool_family, ToolFamily::Cargo);
        assert_eq!(a.os_arch, host_os_arch());
        let key = a.key();
        for forbidden in [
            "claude",
            "codex",
            "/",
            "alex",
            "tree",
            "Cargo.toml",
            "release",
        ] {
            assert!(!key.contains(forbidden), "{key}");
        }
        assert!(key.len() <= 128, "{key}");
        // A different project or class is a different signature.
        let other = WorkloadSignature::derive(&claude, Some(&"cd".repeat(32))).unwrap();
        assert_ne!(other.key(), key);
        let test = WorkloadSignature::derive(&classify(&["cargo", "test"]), Some(&project));
        assert_ne!(test.unwrap().key(), key);
    }

    #[test]
    fn only_short_local_jobs_with_a_digest_project_key_have_a_signature() {
        assert!(WorkloadSignature::derive(&classify(&["ls"]), None).is_none());
        let build = classify(&["cargo", "build"]);
        assert!(WorkloadSignature::derive(&build, Some("/Users/alex/project")).is_none());
        let none = WorkloadSignature::derive(&build, None).unwrap();
        assert_eq!(none.key(), format!("BUILD|CARGO|-|{}", host_os_arch()));
    }
}
