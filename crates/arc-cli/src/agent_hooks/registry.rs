//! The one vendor-adapter registry (ADR-001, SRS §5.4-§5.6; contract
//! `.arc-verify/phase-2-vendor-adapters/contract.md`).
//!
//! Every vendor fact the shared hook, install, health and launch code needs
//! is a [`VendorAdapter`] method. [`Vendor::adapter`] is the only table of
//! the eleven adapters; shared code never matches on a vendor. Claude Code,
//! Codex and Cursor are thin wrappers over their unchanged modules
//! ([`existing`]); each other vendor is one module under `vendors/`, owned by
//! its lane. A default method is the not-yet-supported answer: install and
//! uninstall refuse with [`InstallError::NotYetSupported`] and write nothing,
//! and `hooks run` passes the event through unchanged (no output, exit 0).
#[path = "registry/existing.rs"]
mod existing;
#[path = "registry/existing_notice.rs"]
mod existing_notice;
#[path = "registry/hook_scan.rs"]
pub(crate) mod hook_scan;
#[cfg(test)]
#[path = "registry/tests.rs"]
mod tests;
#[path = "vendors.rs"]
pub(crate) mod vendors;

#[cfg(test)]
use super::VerifiedSurface;
use super::{HookContext, InstallAction, Scope};
use arc_ipc::{jobs::usage, plugins::VendorId};
use clap::{builder::PossibleValue, ValueEnum};
use hook_scan::HookScan;
use serde_json::Value;
use std::{
    fmt,
    path::{Path, PathBuf},
    process::ExitCode,
};

/// A vendor ARC has an adapter slot for, in `VendorId::ALL` order. The
/// first three variant names are the historical `hooks` spellings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vendor {
    Claude,
    Codex,
    Cursor,
    Antigravity,
    GrokBuild,
    Kiro,
    QwenCode,
    DeepseekHarness,
    Pi,
    CommandCode,
    Opencode,
}

impl Vendor {
    pub(crate) const ALL: [Self; 11] = [
        Self::Claude,
        Self::Codex,
        Self::Cursor,
        Self::Antigravity,
        Self::GrokBuild,
        Self::Kiro,
        Self::QwenCode,
        Self::DeepseekHarness,
        Self::Pi,
        Self::CommandCode,
        Self::Opencode,
    ];

    /// The catalogue vendor.
    pub(crate) fn id(self) -> VendorId {
        self.adapter().id()
    }

    /// The registered adapter: the single vendor table.
    pub(crate) fn adapter(self) -> &'static dyn VendorAdapter {
        match self {
            Self::Claude => &existing::ClaudeCode,
            Self::Codex => &existing::Codex,
            Self::Cursor => &existing::Cursor,
            Self::Antigravity => &vendors::antigravity::Adapter,
            Self::GrokBuild => &vendors::grok_build::Adapter,
            Self::Kiro => &vendors::kiro::Adapter,
            Self::QwenCode => &vendors::qwen_code::Adapter,
            Self::DeepseekHarness => &vendors::deepseek_harness::Adapter,
            Self::Pi => &vendors::pi::Adapter,
            Self::CommandCode => &vendors::command_code::Adapter,
            Self::Opencode => &vendors::opencode::Adapter,
        }
    }

    pub(crate) fn from_id(id: VendorId) -> Self {
        // Every id has exactly one adapter (registry test).
        Self::ALL
            .into_iter()
            .find(|vendor| vendor.id() == id)
            .unwrap_or(Self::Claude)
    }

    /// The vendor a CLI spelling names: its wire id or its one alias.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|vendor| {
            let adapter = vendor.adapter();
            adapter.id().as_str() == name || adapter.alias() == Some(name)
        })
    }
}

/// Every accepted spelling, in catalogue order (an alias before its wire
/// id), as the unknown-vendor refusals list them.
pub(crate) fn spellings() -> String {
    Vendor::ALL
        .iter()
        .flat_map(|vendor| {
            let adapter = vendor.adapter();
            adapter.alias().into_iter().chain([adapter.id().as_str()])
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl ValueEnum for Vendor {
    fn value_variants<'a>() -> &'a [Self] {
        &Self::ALL
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        let adapter = self.adapter();
        let value = PossibleValue::new(adapter.id().as_str());
        Some(match adapter.alias() {
            Some(alias) => value.alias(alias),
            None => value,
        })
    }
}

/// A scope the vendor documents for its hook or extension files (the
/// closing.md vendor fact table); `paths` are display text only.
pub(crate) struct DocumentedScope {
    pub(crate) workspace: bool,
    pub(crate) paths: &'static [&'static str],
}

impl DocumentedScope {
    pub(crate) fn matches(&self, scope: Scope) -> bool {
        self.workspace == matches!(scope, Scope::Workspace)
    }
}

/// Why an install, uninstall or dry run did not happen; nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstallError {
    /// The vendor's adapter does not implement this path yet.
    NotYetSupported(VendorId),
    /// The installer's own actionable refusal.
    Refused(&'static str),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotYetSupported(id) => write!(
                f,
                "ADAPTER_NOT_YET_SUPPORTED\nARC's {name} adapter does not install hooks yet; nothing was written. \
                 Track it with arcctl plugins list, or run the agent under arcctl launch {spelling} -- <program>.",
                name = id.display_name(),
                spelling = id.as_str(),
            ),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

impl From<&'static str> for InstallError {
    fn from(message: &'static str) -> Self {
        Self::Refused(message)
    }
}

/// The permission and risk notice facts of one install (VND-008).
pub(crate) struct NoticeFacts {
    /// Every file the install writes, with its role.
    pub(crate) files: Vec<(PathBuf, &'static str)>,
    /// The hook command run on each tool call.
    pub(crate) command: String,
    /// Commands run at session start and end, when any.
    pub(crate) also: Option<String>,
    pub(crate) see: &'static str,
    pub(crate) change: &'static str,
    /// What the hook can refuse, when it can.
    pub(crate) block: Option<&'static str>,
}

/// What a notice is for.
pub(crate) struct NoticeRequest<'a> {
    pub(crate) scope: Scope,
    pub(crate) workspace: Option<&'a Path>,
    /// The shell-quoted arcctl path, or a placeholder.
    pub(crate) executable: &'a str,
    /// `--grade guard` was requested.
    pub(crate) guard: bool,
}

/// The Managed Launcher fallback (`arcctl launch <vendor>`, SRS §5.3).
pub(crate) struct LauncherSpec {
    /// The vendor the launched tree is recorded under.
    pub(crate) vendor: usage::Vendor,
}

/// One vendor's adapter. Defaults are the not-yet-supported adapter.
pub(crate) trait VendorAdapter: Sync {
    /// Wire id and display name (`VendorId::as_str`, `display_name`).
    fn id(&self) -> VendorId;

    /// At most one extra CLI spelling besides the wire id.
    fn alias(&self) -> Option<&'static str> {
        None
    }

    /// The spelling ARC prints in Pause, Undo and next-step lines.
    fn spelling(&self) -> &'static str {
        self.id().as_str()
    }

    /// The scopes and paths the vendor documents.
    fn documented_scopes(&self) -> &'static [DocumentedScope];

    /// The settings or extension file an install in `scope` writes; the
    /// trust review checks it before any write.
    fn settings_path(
        &self,
        _scope: Scope,
        _workspace: Option<&Path>,
    ) -> Result<PathBuf, InstallError> {
        Err(InstallError::NotYetSupported(self.id()))
    }

    /// The install notice facts; an error refuses before anything is printed.
    fn notice(&self, _request: &NoticeRequest<'_>) -> Result<NoticeFacts, InstallError> {
        Err(InstallError::NotYetSupported(self.id()))
    }

    /// The install and uninstall plans, through the vendor's official path.
    fn configure(
        &self,
        _action: InstallAction,
        _scope: Scope,
        _workspace: Option<&Path>,
        _context: &HookContext,
    ) -> Result<(), InstallError> {
        Err(InstallError::NotYetSupported(self.id()))
    }

    /// Session observation of a non-tool event; nothing by default.
    fn observe(&self, _event: &Value) {}

    /// The vendor response to one event, or `None` to pass it through.
    fn handle(&self, _event: &Value, _context: &HookContext) -> Option<Value> {
        None
    }

    /// The same transformation with a fixture-controlled surface proof.
    #[cfg(test)]
    fn handle_verified(
        &self,
        _event: &Value,
        _context: &HookContext,
        _surface: Option<&VerifiedSurface>,
    ) -> Option<Value> {
        None
    }

    /// The bytes written for `response`, preserving the raw tool input.
    fn wire_response(&self, _raw: &[u8], _response: &Value) -> Option<Vec<u8>> {
        None
    }

    /// The exit status when the hook writes no answer (fail-open).
    fn no_answer_exit(&self) -> ExitCode {
        ExitCode::SUCCESS
    }

    /// The documented pass-through status while the vendor's switch is OFF.
    fn switch_off_exit(&self) -> ExitCode {
        self.no_answer_exit()
    }

    /// The pass-through status while the global Governor switch is committed
    /// OFF (SRS 7.3 L625: no admission request is forwarded), or `None` when
    /// the adapter answers that state itself.
    fn governor_off_exit(&self) -> Option<ExitCode> {
        Some(self.switch_off_exit())
    }

    /// The adapter id framed into event keys and session digests; a domain
    /// separator, so two vendors never share an identity.
    fn identity_tag(&self) -> &'static str {
        self.id().as_str()
    }

    /// The raw vendor session id of `event`; read only to digest it.
    fn session_id<'a>(&self, event: &'a Value) -> Option<&'a str> {
        event
            .get("session_id")?
            .as_str()
            .filter(|value| !value.is_empty())
    }

    /// An advertisement the daemon must also hold before usage fields are
    /// added to this vendor's rewrite.
    fn usage_capability(&self) -> Option<&'static str> {
        None
    }

    /// JSON pointer of the rewritten command in this vendor's response.
    fn rewritten_command_pointer(&self) -> Option<&'static str> {
        None
    }

    /// The hook settings file `plugins health` and the override scan read.
    fn hook_settings(&self, _scope: Scope, _workspace: Option<&Path>) -> Option<PathBuf> {
        None
    }

    /// The pre-execution event key and shell tool name of the override scan.
    fn hook_vocabulary(&self) -> (&'static str, &'static str) {
        ("PreToolUse", "Bash")
    }

    /// ARC's entry in `settings`; read only.
    fn scan_hook(&self, _settings: &Path) -> HookScan {
        HookScan::NotInstalled
    }

    /// The contract-derived pre-execution event `plugins health` probes with.
    fn probe_event(&self, _cwd: &Path, _session: &str, _tool: &str) -> Option<Value> {
        None
    }

    /// The Managed Launcher fallback; every vendor may be launched.
    fn launcher(&self) -> Option<LauncherSpec> {
        Some(LauncherSpec {
            vendor: usage::Vendor::from_vendor_id(self.id()),
        })
    }
}
