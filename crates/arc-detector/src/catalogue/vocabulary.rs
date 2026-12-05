//! The catalogue vocabulary (DET-003, DET-010; SRS §8.3 L683-699).
//!
//! Every catalogue reason is declared here once, with the one class it may
//! carry: one reason per (tool family, class). The expected class is the SRS
//! §8.3 column; in the Lint/Typecheck column only `tsc --noEmit`, `mypy` and
//! `pyright` are TYPECHECK. A traced Make/Just/Task recipe reports its leaf's
//! own reason or the existing compound reasons, so graph families add none,
//! and their refusals reuse UNRESOLVED_EXPANSION, UNRESOLVED_SCRIPT and the
//! *_LIMIT codes. `Classification::is_consistent`, `legacy`,
//! `is_catalogue_tool` and the negotiated route read this table only.
//! Catalogue pairs are never added to `native::CLASSIFICATIONS`.
use crate::{JobClass as C, Reason as R};

/// Every catalogue reason and its class, in lane order.
pub const VOCABULARY: [(R, C); 56] = [
    // Lane A: JVM, Kotlin/Android, .NET, Apple, remaining Cargo and Go.
    (R::GradleBuild, C::Build),
    (R::GradleTest, C::Test),
    (R::GradleLint, C::Lint),
    (R::MavenBuild, C::Build),
    (R::MavenTest, C::Test),
    (R::MavenLint, C::Lint),
    (R::DotnetBuild, C::Build),
    (R::DotnetTest, C::Test),
    (R::DotnetLint, C::Lint),
    (R::MsbuildBuild, C::Build),
    (R::XcodebuildBuild, C::Build),
    (R::XcodebuildTest, C::Test),
    (R::SwiftlintLint, C::Lint),
    (R::SwiftformatLint, C::Lint),
    (R::DetektLint, C::Lint),
    (R::KtlintLint, C::Lint),
    (R::CargoCheck, C::Build),
    (R::CargoDoc, C::Build),
    (R::CargoPackage, C::Build),
    (R::CargoNextest, C::Test),
    (R::GoInstall, C::Build),
    (R::GotestsumTest, C::Test),
    (R::GolangciLint, C::Lint),
    (R::StaticcheckLint, C::Lint),
    // Lane B: build graphs and C/C++.
    (R::BazelBuild, C::Build),
    (R::BazelTest, C::Test),
    (R::Buck2Build, C::Build),
    (R::Buck2Test, C::Test),
    (R::NinjaBuild, C::Build),
    (R::MesonBuild, C::Build),
    (R::ClangBuild, C::Build),
    (R::GccBuild, C::Build),
    (R::ClangTidyLint, C::Lint),
    (R::CppcheckLint, C::Lint),
    // Lane C: JS/TS and Python tools.
    (R::ViteBuild, C::Build),
    (R::WebpackBuild, C::Build),
    (R::EsbuildBuild, C::Build),
    (R::TsupBuild, C::Build),
    (R::VitestTest, C::Test),
    (R::JestTest, C::Test),
    (R::PlaywrightTest, C::Test),
    (R::CypressTest, C::Test),
    (R::BiomeLint, C::Lint),
    (R::EslintLint, C::Lint),
    (R::TscNoemit, C::Typecheck),
    (R::OxlintLint, C::Lint),
    (R::PythonBuild, C::Build),
    (R::UvBuild, C::Build),
    (R::PoetryBuild, C::Build),
    (R::HatchBuild, C::Build),
    (R::ToxTest, C::Test),
    (R::NoxTest, C::Test),
    (R::RuffLint, C::Lint),
    (R::Mypy, C::Typecheck),
    (R::Pyright, C::Typecheck),
    (R::PylintLint, C::Lint),
];

/// The class a catalogue reason carries; `None` for every other reason.
pub fn class_of(reason: R) -> Option<C> {
    VOCABULARY
        .iter()
        .find(|(candidate, _)| *candidate == reason)
        .map(|(_, class)| *class)
}

/// Every catalogue record in the form a recognizer produces it.
pub fn classifications() -> impl Iterator<Item = crate::Classification> {
    VOCABULARY
        .iter()
        .map(|(reason, class)| crate::Classification::new(*class, *reason))
}
