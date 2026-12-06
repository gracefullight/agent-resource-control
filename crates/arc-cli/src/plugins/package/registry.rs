//! The package-generator registry (VND-003; contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`).
//!
//! [`format`] is the only table of native package formats. The seven
//! vendors whose SRS §5.3 row names a package or extension format have one
//! entry each: codex (unchanged, [`super::codex`], installed by Lane C's
//! [`super::codex_install`]), claude-code, qwen-code and antigravity (Lane
//! A) and pi, opencode and deepseek-harness (Lane B). cursor, grok-build,
//! kiro and command-code have no entry; their installable path is
//! `arcctl hooks install <id>`, which `arcctl plugins install <id>` runs
//! for them (`super::hook_route`, Phase 5). A trait default is the not-yet-supported
//! answer: the command prints `PACKAGE_NOT_YET_SUPPORTED`, exits 1 and
//! writes nothing.
use super::{
    antigravity, claude_code, codex, codex_install, deepseek_harness,
    install_core::{PackageNotice, SettingsEdit},
    opencode, pi, qwen_code,
};
use crate::hooks::Scope;
use arc_ipc::plugins::VendorId;
use std::{
    fmt,
    path::{Path, PathBuf},
};

/// One generated file: (path relative to the package root, `/`-separated,
/// and its bytes). Directories are implied by the paths.
pub(crate) type PackageFile = (String, Vec<u8>);

/// Why a package command did not run; nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackageError {
    /// The vendor's package format is registered but not implemented yet.
    NotYetSupported(VendorId),
    /// An actionable refusal.
    Refused(String),
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotYetSupported(id) => write!(
                f,
                "PACKAGE_NOT_YET_SUPPORTED\nARC generates a marketplace package only for: {list}. \
ARC's {name} package is registered but not yet supported; its local hook integration is \
arcctl hooks install {spelling}. Nothing was written.",
                list = supported(),
                name = id.display_name(),
                spelling = id.as_str(),
            ),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

/// One vendor's native package format. Defaults are the not-yet-supported
/// format.
pub(crate) trait PackageFormat: Sync {
    fn vendor(&self) -> VendorId;

    /// Every package file, deterministic: no timestamp, host path, user or
    /// environment value.
    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        Err(PackageError::NotYetSupported(self.vendor()))
    }

    /// Check `files` against the vendor's documented layout and allowed
    /// manifest keys: a generated package, a `--package` directory and an
    /// installed package must all pass before ARC writes or removes them.
    fn validate(&self, _files: &[PackageFile]) -> Result<(), PackageError> {
        Err(PackageError::NotYetSupported(self.vendor()))
    }

    /// The documented directory the package is installed as, in `scope`.
    fn install_root(
        &self,
        _scope: Scope,
        _workspace: Option<&Path>,
    ) -> Result<PathBuf, PackageError> {
        Err(PackageError::NotYetSupported(self.vendor()))
    }

    /// The documented settings registration for a package at `root`; none
    /// by default.
    fn settings(
        &self,
        _scope: Scope,
        _workspace: Option<&Path>,
        _root: &Path,
    ) -> Result<Vec<SettingsEdit>, PackageError> {
        Ok(Vec::new())
    }

    /// The notice facts of an install (VND-008).
    fn notice(&self) -> Result<PackageNotice, PackageError> {
        Err(PackageError::NotYetSupported(self.vendor()))
    }

    /// A refusal before the notice, e.g. the double-install check
    /// (`install_core::hook_conflict`); none by default.
    fn preflight(&self, _scope: Scope, _workspace: Option<&Path>) -> Result<(), PackageError> {
        Ok(())
    }

    /// `--out` already holds an earlier package of this format, which
    /// `plugins package` may overwrite.
    fn is_earlier_package(&self, _out: &Path) -> bool {
        false
    }

    /// The stdout of a successful `plugins package`.
    fn written(&self, out: &Path, files: &[PackageFile]) -> String {
        let mut text = format!(
            "Wrote the {} package to {}:\n",
            self.vendor().display_name(),
            out.display()
        );
        for (path, _) in files {
            text.push_str(&format!("  {path}\n"));
        }
        text.push_str(&format!(
            "Next step: arcctl plugins install {} --scope user --package {}\n",
            self.vendor().as_str(),
            crate::hooks::install_notice::quote(&out.display().to_string())
        ));
        text
    }
}

/// The Codex public package: generation unchanged; install, validation and
/// update are Lane C's [`codex_install`].
struct Codex;

impl PackageFormat for Codex {
    fn vendor(&self) -> VendorId {
        VendorId::Codex
    }

    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        Ok(codex::files())
    }

    fn validate(&self, files: &[PackageFile]) -> Result<(), PackageError> {
        codex_install::validate(files)
    }

    fn install_root(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, PackageError> {
        codex_install::install_root(scope, workspace)
    }

    fn settings(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
        root: &Path,
    ) -> Result<Vec<SettingsEdit>, PackageError> {
        codex_install::settings(scope, workspace, root)
    }

    fn notice(&self) -> Result<PackageNotice, PackageError> {
        codex_install::notice()
    }

    fn preflight(&self, scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
        codex_install::preflight(scope, workspace)
    }

    fn is_earlier_package(&self, out: &Path) -> bool {
        codex::is_earlier_package(out)
    }

    fn written(&self, out: &Path, files: &[PackageFile]) -> String {
        codex::written(out, files)
    }
}

/// The registered format of `vendor`, or `None` for the four hook-only
/// vendors.
pub(crate) fn format(vendor: VendorId) -> Option<&'static dyn PackageFormat> {
    Some(match vendor {
        VendorId::Codex => &Codex,
        VendorId::ClaudeCode => &claude_code::Format,
        VendorId::QwenCode => &qwen_code::Format,
        VendorId::Antigravity => &antigravity::Format,
        VendorId::Pi => &pi::Format,
        VendorId::Opencode => &opencode::Format,
        VendorId::DeepseekHarness => &deepseek_harness::Format,
        VendorId::Cursor | VendorId::GrokBuild | VendorId::Kiro | VendorId::CommandCode => {
            return None
        }
    })
}

/// The vendors whose format generates files, in catalogue order.
pub(crate) fn supported() -> String {
    VendorId::ALL
        .into_iter()
        .filter(|vendor| format(*vendor).is_some_and(|format| format.files().is_ok()))
        .map(VendorId::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The refusal for a vendor with no registered format.
pub(crate) fn unregistered(vendor: VendorId) -> String {
    format!(
        "PLUGINS_PACKAGE_UNSUPPORTED_VENDOR\nARC generates a marketplace package only for: {}. \
'{id}' has none; its local hook integration is arcctl hooks install {id}. Nothing was written.",
        supported(),
        id = vendor.as_str()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The codex entry returns `codex::files()` unchanged, byte for byte;
    /// every registered entry names its own vendor; exactly the four
    /// hook-only vendors are unregistered.
    #[test]
    fn codex_is_registered_unchanged_and_hook_only_vendors_are_not() {
        assert_eq!(
            format(VendorId::Codex).unwrap().files().unwrap(),
            codex::files()
        );
        let unregistered: Vec<_> = VendorId::ALL
            .into_iter()
            .filter(|vendor| format(*vendor).is_none())
            .collect();
        assert_eq!(
            unregistered,
            [
                VendorId::Cursor,
                VendorId::GrokBuild,
                VendorId::Kiro,
                VendorId::CommandCode
            ]
        );
        for vendor in VendorId::ALL {
            if let Some(format) = format(vendor) {
                assert_eq!(format.vendor(), vendor);
            }
        }
        let message = super::unregistered(VendorId::Kiro);
        assert!(message.contains("arcctl hooks install kiro"), "{message}");
    }
}
