use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobClass {
    #[serde(rename = "BUILD")]
    Build,
    #[serde(rename = "TEST")]
    Test,
    #[serde(rename = "LINT")]
    Lint,
    #[serde(rename = "TYPECHECK")]
    Typecheck,
    #[serde(rename = "REMOTE_CI")]
    RemoteCi,
    #[serde(rename = "REMOTE_EXEC")]
    RemoteExec,
    #[serde(rename = "MIXED")]
    Mixed,
    #[serde(rename = "UNKNOWN")]
    Unknown,
    #[serde(rename = "DEV_SERVER")]
    DevServer,
    #[serde(rename = "WATCH")]
    Watch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Locality {
    #[serde(rename = "HOST_LOCAL")]
    HostLocal,
    /// Additive negotiated vocabulary: compute in a container on this machine.
    /// Peers that did not negotiate it receive `host_local_projection`.
    #[serde(rename = "LOCAL_CONTAINER")]
    LocalContainer,
    #[serde(rename = "REMOTE")]
    Remote,
    #[serde(rename = "MIXED")]
    Mixed,
    #[serde(rename = "UNKNOWN")]
    Unknown,
}

impl Locality {
    /// Compute on this machine: local admission and reservations apply.
    pub fn is_local_compute(self) -> bool {
        matches!(self, Self::HostLocal | Self::LocalContainer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    #[serde(rename = "GO_BUILD")]
    GoBuild,
    #[serde(rename = "GO_TEST")]
    GoTest,
    #[serde(rename = "GO_VET")]
    GoVet,
    #[serde(rename = "SWIFT_BUILD")]
    SwiftBuild,
    #[serde(rename = "SWIFT_TEST")]
    SwiftTest,
    #[serde(rename = "CMAKE_BUILD")]
    CmakeBuild,
    #[serde(rename = "CTEST")]
    Ctest,
    #[serde(rename = "CARGO_BUILD")]
    CargoBuild,
    #[serde(rename = "CARGO_TEST")]
    CargoTest,
    #[serde(rename = "BUN_TEST")]
    BunTest,
    #[serde(rename = "PYTHON_PYTEST")]
    PythonPytest,
    #[serde(rename = "PYTHON_UNITTEST")]
    PythonUnittest,
    #[serde(rename = "BUN_SCRIPT_BUILD")]
    BunScriptBuild,
    #[serde(rename = "BUN_SCRIPT_TEST")]
    BunScriptTest,
    #[serde(rename = "BUN_SCRIPT_LINT")]
    BunScriptLint,
    #[serde(rename = "BUN_SCRIPT_TYPECHECK")]
    BunScriptTypecheck,
    #[serde(rename = "CARGO_CLIPPY")]
    CargoClippy,
    #[serde(rename = "CARGO_FMT")]
    CargoFmt,
    #[serde(rename = "GH_WORKFLOW_RUN")]
    GhWorkflowRun,
    #[serde(rename = "GH_RUN_WATCH")]
    GhRunWatch,
    #[serde(rename = "GH_RUN_VIEW")]
    GhRunView,
    #[serde(rename = "SSH_REMOTE_COMMAND")]
    SshRemoteCommand,
    #[serde(rename = "COMPOUND_LOCAL")]
    CompoundLocal,
    #[serde(rename = "COMPOUND_REMOTE")]
    CompoundRemote,
    #[serde(rename = "COMPOUND_MIXED")]
    CompoundMixed,
    #[serde(rename = "EMPTY_COMMAND")]
    EmptyCommand,
    #[serde(rename = "UNSUPPORTED_SHELL")]
    UnsupportedShell,
    #[serde(rename = "UNSUPPORTED_SYNTAX")]
    UnsupportedSyntax,
    #[serde(rename = "UNRESOLVED_COMMAND")]
    UnresolvedCommand,
    #[serde(rename = "UNRESOLVED_SCRIPT")]
    UnresolvedScript,
    #[serde(rename = "UNRESOLVED_EXPANSION")]
    UnresolvedExpansion,
    #[serde(rename = "UNRESOLVED_COMPOUND")]
    UnresolvedCompound,
    #[serde(rename = "SSH_FORWARDING")]
    SshForwarding,
    #[serde(rename = "SSH_AMBIGUOUS")]
    SshAmbiguous,
    #[serde(rename = "DOCKER_ENDPOINT_UNKNOWN")]
    DockerEndpointUnknown,
    /// Additive locality vocabulary, available only on the contextual route.
    #[serde(rename = "REMOTE_CI_DISPATCH")]
    RemoteCiDispatch,
    #[serde(rename = "REMOTE_ENDPOINT_EXEC")]
    RemoteEndpointExec,
    #[serde(rename = "LOCAL_ENDPOINT_BUILD")]
    LocalEndpointBuild,
    #[serde(rename = "ENDPOINT_AMBIGUOUS")]
    EndpointAmbiguous,
    #[serde(rename = "INPUT_LIMIT")]
    InputLimit,
    #[serde(rename = "TOKEN_LIMIT")]
    TokenLimit,
    #[serde(rename = "INVOCATION_LIMIT")]
    InvocationLimit,
    #[serde(rename = "NESTING_LIMIT")]
    NestingLimit,
    #[serde(rename = "WORK_LIMIT")]
    WorkLimit,
    // Detector catalogue (DET-003, DET-010): one reason per (tool family,
    // class), declared once with its class in `catalogue::vocabulary`.
    #[serde(rename = "GRADLE_BUILD")]
    GradleBuild,
    #[serde(rename = "GRADLE_TEST")]
    GradleTest,
    #[serde(rename = "GRADLE_LINT")]
    GradleLint,
    #[serde(rename = "MAVEN_BUILD")]
    MavenBuild,
    #[serde(rename = "MAVEN_TEST")]
    MavenTest,
    #[serde(rename = "MAVEN_LINT")]
    MavenLint,
    #[serde(rename = "DOTNET_BUILD")]
    DotnetBuild,
    #[serde(rename = "DOTNET_TEST")]
    DotnetTest,
    #[serde(rename = "DOTNET_LINT")]
    DotnetLint,
    #[serde(rename = "MSBUILD_BUILD")]
    MsbuildBuild,
    #[serde(rename = "XCODEBUILD_BUILD")]
    XcodebuildBuild,
    #[serde(rename = "XCODEBUILD_TEST")]
    XcodebuildTest,
    #[serde(rename = "SWIFTLINT_LINT")]
    SwiftlintLint,
    #[serde(rename = "SWIFTFORMAT_LINT")]
    SwiftformatLint,
    #[serde(rename = "DETEKT_LINT")]
    DetektLint,
    #[serde(rename = "KTLINT_LINT")]
    KtlintLint,
    #[serde(rename = "CARGO_CHECK")]
    CargoCheck,
    #[serde(rename = "CARGO_DOC")]
    CargoDoc,
    #[serde(rename = "CARGO_PACKAGE")]
    CargoPackage,
    #[serde(rename = "CARGO_NEXTEST")]
    CargoNextest,
    #[serde(rename = "GO_INSTALL")]
    GoInstall,
    #[serde(rename = "GOTESTSUM_TEST")]
    GotestsumTest,
    #[serde(rename = "GOLANGCI_LINT")]
    GolangciLint,
    #[serde(rename = "STATICCHECK_LINT")]
    StaticcheckLint,
    #[serde(rename = "BAZEL_BUILD")]
    BazelBuild,
    #[serde(rename = "BAZEL_TEST")]
    BazelTest,
    #[serde(rename = "BUCK2_BUILD")]
    Buck2Build,
    #[serde(rename = "BUCK2_TEST")]
    Buck2Test,
    #[serde(rename = "NINJA_BUILD")]
    NinjaBuild,
    #[serde(rename = "MESON_BUILD")]
    MesonBuild,
    #[serde(rename = "CLANG_BUILD")]
    ClangBuild,
    #[serde(rename = "GCC_BUILD")]
    GccBuild,
    #[serde(rename = "CLANG_TIDY_LINT")]
    ClangTidyLint,
    #[serde(rename = "CPPCHECK_LINT")]
    CppcheckLint,
    #[serde(rename = "VITE_BUILD")]
    ViteBuild,
    #[serde(rename = "WEBPACK_BUILD")]
    WebpackBuild,
    #[serde(rename = "ESBUILD_BUILD")]
    EsbuildBuild,
    #[serde(rename = "TSUP_BUILD")]
    TsupBuild,
    #[serde(rename = "VITEST_TEST")]
    VitestTest,
    #[serde(rename = "JEST_TEST")]
    JestTest,
    #[serde(rename = "PLAYWRIGHT_TEST")]
    PlaywrightTest,
    #[serde(rename = "CYPRESS_TEST")]
    CypressTest,
    #[serde(rename = "BIOME_LINT")]
    BiomeLint,
    #[serde(rename = "ESLINT_LINT")]
    EslintLint,
    #[serde(rename = "TSC_NOEMIT")]
    TscNoemit,
    #[serde(rename = "OXLINT_LINT")]
    OxlintLint,
    #[serde(rename = "PYTHON_BUILD")]
    PythonBuild,
    #[serde(rename = "UV_BUILD")]
    UvBuild,
    #[serde(rename = "POETRY_BUILD")]
    PoetryBuild,
    #[serde(rename = "HATCH_BUILD")]
    HatchBuild,
    #[serde(rename = "TOX_TEST")]
    ToxTest,
    #[serde(rename = "NOX_TEST")]
    NoxTest,
    #[serde(rename = "RUFF_LINT")]
    RuffLint,
    #[serde(rename = "MYPY")]
    Mypy,
    #[serde(rename = "PYRIGHT")]
    Pyright,
    #[serde(rename = "PYLINT_LINT")]
    PylintLint,
    #[serde(rename = "VITE_DEV")]
    ViteDev,
    #[serde(rename = "NEXT_DEV")]
    NextDev,
    #[serde(rename = "WEBPACK_SERVE")]
    WebpackServe,
    #[serde(rename = "WEBPACK_WATCH")]
    WebpackWatch,
    #[serde(rename = "TSC_WATCH")]
    TscWatch,
    #[serde(rename = "CARGO_WATCH")]
    CargoWatch,
    /// Switch-catalogue contract (SRS 15.5 L2129-L2131): the command's
    /// class detection is turned OFF by `traffic.detect_build`,
    /// `traffic.detect_test` or `traffic.detect_lint`; UNKNOWN/OBSERVE.
    #[serde(rename = "DETECTION_DISABLED_BY_SWITCH")]
    DetectionDisabledBySwitch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Uncertainty {
    #[serde(rename = "NONE")]
    None,
    #[serde(rename = "OBSERVE")]
    Observe,
}

/// Input is data only. Unknown fields and explicit null shell kinds are invalid.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ClassifyRequest {
    pub command: String,
    #[serde(default = "default_shell")]
    pub shell_kind: String,
}
fn default_shell() -> String {
    "sh".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Classification {
    pub classification: JobClass,
    pub locality: Locality,
    pub reason: Reason,
    pub uncertainty: Uncertainty,
}
impl Classification {
    pub(crate) fn new(classification: JobClass, reason: Reason) -> Self {
        Self {
            classification,
            locality: crate::compute_location::of(classification, reason),
            reason,
            uncertainty: if classification == JobClass::Unknown {
                Uncertainty::Observe
            } else {
                Uncertainty::None
            },
        }
    }
    /// The stored form of a consistent record, whichever wire form arrived.
    pub fn canonical(self) -> Self {
        Self::new(self.classification, self.reason)
    }
    /// The record for every operation or peer that did not negotiate
    /// `LOCAL_CONTAINER`. Protocol-1 replies use `legacy` instead.
    pub fn host_local_projection(mut self) -> Self {
        if self.locality == Locality::LocalContainer {
            self.locality = Locality::HostLocal;
        }
        self
    }
    pub(crate) fn unknown(reason: Reason) -> Self {
        Self::new(JobClass::Unknown, reason)
    }
    /// The UNKNOWN/OBSERVE record of a command whose class detection a
    /// `traffic.detect_*` switch turned OFF (switch-catalogue contract).
    pub fn detection_disabled() -> Self {
        Self::unknown(Reason::DetectionDisabledBySwitch)
    }
    /// Validate the complete wire combination before displaying untrusted IPC data.
    pub fn is_consistent(&self) -> bool {
        use {JobClass as C, Reason as R};
        let reason_valid = match self.reason {
            R::CargoBuild | R::BunScriptBuild | R::GoBuild | R::SwiftBuild | R::CmakeBuild => {
                self.classification == C::Build
            }
            R::CargoTest
            | R::BunTest
            | R::BunScriptTest
            | R::PythonPytest
            | R::PythonUnittest
            | R::GoTest
            | R::SwiftTest
            | R::Ctest => self.classification == C::Test,
            R::CargoClippy | R::CargoFmt | R::BunScriptLint | R::GoVet => {
                self.classification == C::Lint
            }
            R::BunScriptTypecheck => self.classification == C::Typecheck,
            R::GhWorkflowRun | R::GhRunWatch | R::GhRunView => self.classification == C::RemoteCi,
            R::SshRemoteCommand => self.classification == C::RemoteExec,
            R::RemoteCiDispatch => self.classification == C::RemoteCi,
            R::RemoteEndpointExec => self.classification == C::RemoteExec,
            R::LocalEndpointBuild => self.classification == C::Build,
            R::CompoundLocal => matches!(
                self.classification,
                C::Build | C::Test | C::Lint | C::Typecheck
            ),
            R::CompoundRemote => matches!(self.classification, C::RemoteCi | C::RemoteExec),
            R::CompoundMixed => self.classification == C::Mixed,
            reason => crate::catalogue::vocabulary::class_of(reason)
                .or(crate::long_lease::class_of(reason))
                .map_or(self.classification == C::Unknown, |class| {
                    self.classification == class
                }),
        };
        // Earlier peers send and store the HOST_LOCAL projection of a
        // LOCAL_CONTAINER record; both wire forms name the same record.
        let canonical = self.canonical();
        reason_valid && (*self == canonical || *self == canonical.host_local_projection())
    }

    /// Vocabulary introduced only on the negotiated package-script operation.
    pub fn is_bun_script(&self) -> bool {
        matches!(
            self.reason,
            Reason::BunScriptBuild
                | Reason::BunScriptTest
                | Reason::BunScriptLint
                | Reason::BunScriptTypecheck
        )
    }

    /// Vocabulary carried only by negotiated Python TEST operations.
    pub fn is_python_test(&self) -> bool {
        matches!(self.reason, Reason::PythonPytest | Reason::PythonUnittest)
    }

    /// Vocabulary carried only by the negotiated native-tools operations.
    pub fn is_native_tool(&self) -> bool {
        matches!(
            self.reason,
            Reason::GoBuild
                | Reason::GoTest
                | Reason::GoVet
                | Reason::SwiftBuild
                | Reason::SwiftTest
                | Reason::CmakeBuild
                | Reason::Ctest
        )
    }

    /// Vocabulary carried only by `traffic.native-tools.v2` (DET-003, DET-010).
    pub fn is_catalogue_tool(&self) -> bool {
        crate::catalogue::vocabulary::class_of(self.reason).is_some()
    }

    /// The record a reader that predates `traffic.native-tools.v2` displays:
    /// the same class and HOST_LOCAL locality under the existing
    /// COMPOUND_LOCAL reason, so an admitted job is not shown as unresolved.
    /// Never stored, and never sent to a protocol-1 peer (see `legacy`).
    pub fn catalogue_projection(self) -> Self {
        if self.is_catalogue_tool() {
            Self::new(self.classification, Reason::CompoundLocal)
        } else {
            self
        }
    }

    /// Exact protocol-1 vocabulary predating negotiated additions. Never project storage.
    pub fn legacy(self) -> Self {
        if self.reason == Reason::BunTest
            || self.is_endpoint_locality()
            || self.is_bun_script()
            || self.is_python_test()
            || self.is_native_tool()
            || self.is_catalogue_tool()
            || crate::long_lease::is_long_lease(&self)
            || self.classification == JobClass::Typecheck
            || self.reason == Reason::DetectionDisabledBySwitch
        {
            Self::unknown(Reason::UnresolvedCommand)
        } else {
            self
        }
    }

    /// Reasons introduced by the endpoint-aware classification operation.
    pub fn is_endpoint_locality(&self) -> bool {
        matches!(
            self.reason,
            Reason::RemoteCiDispatch
                | Reason::RemoteEndpointExec
                | Reason::LocalEndpointBuild
                | Reason::EndpointAmbiguous
        )
    }
}
