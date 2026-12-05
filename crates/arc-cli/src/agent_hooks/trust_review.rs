//! Lane C: the install trust review (R-016 item 2; SRS §13.4 L1752 Path
//! Validation; contract D7). Before any write, `arcctl hooks install`
//! verifies the canonical target of the arcctl binary it will register
//! (an absolute path, a regular file, owned by the current user or root,
//! not group- or world-writable) and the target settings path (it and each
//! existing directory between it and its base are owned by the current
//! user, and it does not leave its base through a symlink; base and target
//! are both canonicalized, so macOS `/var` is `/private/var`). The base is
//! the workspace for workspace scope, and HOME for user scope unless the
//! vendor's settings directory is configured outside HOME, in which case it
//! is that directory. It registers the same path as today. A failure is
//! refused as `UNTRUSTED_ADAPTER` with zero bytes written.
use super::{HookContext, InstallError, Scope, Vendor};
use arc_ipc::plugins::{
    install_record::{
        InstallOutcome, InstallRecord, InstallScope, TrustCheck, TrustRefusal, TrustReview,
    },
    VendorId,
};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

pub(super) fn review(
    vendor: Vendor,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
) -> Result<TrustReview, TrustRefusal> {
    let (binary_path, binary_canonical_path, binary_sha256) = binary(context)?;
    let settings_path = settings(vendor, scope, workspace)?;
    Ok(TrustReview {
        binary_path,
        binary_canonical_path,
        binary_sha256,
        settings_path,
    })
}

/// The same review for any documented target path an install writes (the
/// package install core, `plugins/package/install_core.rs`): the binary it
/// registers, then `requested` inside its base.
pub(crate) fn review_target(
    scope: Scope,
    workspace: Option<&Path>,
    requested: &Path,
    context: &HookContext,
) -> Result<TrustReview, TrustRefusal> {
    let (binary_path, binary_canonical_path, binary_sha256) = binary(context)?;
    let settings_path = target(scope, workspace, requested)?;
    Ok(TrustReview {
        binary_path,
        binary_canonical_path,
        binary_sha256,
        settings_path,
    })
}

fn refusal(check: TrustCheck, path: &Path, observed: String, fix: String) -> TrustRefusal {
    TrustRefusal {
        check,
        path: path.display().to_string(),
        observed,
        fix,
    }
}

fn quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

// SAFETY: geteuid has no preconditions.
fn euid() -> u32 {
    unsafe { libc::geteuid() }
}

/// The registered binary may belong to the current user or to root.
fn owner_allowed(owner: u32, euid: u32) -> bool {
    owner == euid || owner == 0
}

/// The registered path, its canonical target and that target's SHA-256.
fn binary(context: &HookContext) -> Result<(String, String, String), TrustRefusal> {
    let Some(path) = context.executable.as_deref().filter(|p| p.is_absolute()) else {
        return Err(refusal(
            TrustCheck::BinaryCanonicalPath,
            Path::new("arcctl"),
            "no absolute executable path".into(),
            "run arcctl by its absolute path".into(),
        ));
    };
    let canonical = fs::canonicalize(path).map_err(|error| {
        refusal(
            TrustCheck::BinaryCanonicalPath,
            path,
            format!("cannot be resolved ({error})"),
            "reinstall arcctl, or run it from an existing absolute path".into(),
        )
    })?;
    let metadata = fs::metadata(&canonical).map_err(|error| {
        refusal(
            TrustCheck::BinaryRegularFile,
            &canonical,
            format!("cannot be inspected ({error})"),
            "reinstall arcctl".into(),
        )
    })?;
    if !metadata.is_file() {
        return Err(refusal(
            TrustCheck::BinaryRegularFile,
            &canonical,
            "not a regular file".into(),
            "reinstall arcctl as a regular file".into(),
        ));
    }
    if !owner_allowed(metadata.uid(), euid()) {
        return Err(refusal(
            TrustCheck::BinaryOwner,
            &canonical,
            format!("owner uid {}, expected {} or root", metadata.uid(), euid()),
            format!("run chown \"$(id -u)\" {}", quote(&canonical)),
        ));
    }
    let mode = metadata.mode() & 0o7777;
    if mode & 0o022 != 0 {
        let who = match (mode & 0o020 != 0, mode & 0o002 != 0) {
            (true, true) => "go-w",
            (true, false) => "g-w",
            _ => "o-w",
        };
        return Err(refusal(
            TrustCheck::BinaryWritable,
            &canonical,
            format!("mode {mode:04o}, writable by other users"),
            format!("run chmod {who} {}", quote(&canonical)),
        ));
    }
    let digest = sha256(&canonical).map_err(|error| {
        refusal(
            TrustCheck::BinaryRegularFile,
            &canonical,
            format!("cannot be read ({error})"),
            "reinstall arcctl".into(),
        )
    })?;
    Ok((
        path.display().to_string(),
        canonical.display().to_string(),
        digest,
    ))
}

/// The lower-case hex SHA-256 of the file's bytes, through the one digest
/// implementation beside `hooks` (`arc-cli/src/event_digest.rs` in
/// `arcctl`; a copy compiled without a digest crate returns none).
fn sha256(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    let digest =
        super::super::super::event_digest::sha256(&[&bytes]).ok_or(io::ErrorKind::Unsupported)?;
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The settings file the installer will write, before symlink resolution.
fn requested(
    vendor: Vendor,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<PathBuf, &'static str> {
    // The adapter's settings path; a not-yet-supported adapter never
    // reaches the review (its notice refuses first).
    vendor
        .adapter()
        .settings_path(scope, workspace)
        .map_err(|error| match error {
            InstallError::Refused(message) => message,
            InstallError::NotYetSupported(_) => "This vendor's adapter does not install hooks yet.",
        })
}

/// The directory the settings path must stay within.
fn base(scope: Scope, workspace: Option<&Path>, settings: &Path) -> PathBuf {
    match (scope, workspace) {
        (Scope::Workspace, Some(workspace)) => workspace.to_path_buf(),
        _ => std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| !home.as_os_str().is_empty() && settings.starts_with(home))
            .or_else(|| settings.parent().map(Path::to_path_buf))
            .unwrap_or_default(),
    }
}

/// `path` with every existing prefix canonicalized; the missing tail is
/// appended unchanged. A dangling symlink cannot be resolved.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut existing = path.to_path_buf();
    let mut tail = Vec::new();
    while fs::symlink_metadata(&existing).is_err() {
        let name = existing
            .file_name()
            .ok_or(io::ErrorKind::NotFound)?
            .to_owned();
        tail.push(name);
        if !existing.pop() {
            return Err(io::ErrorKind::NotFound.into());
        }
    }
    let mut resolved = fs::canonicalize(&existing)?;
    resolved.extend(tail.iter().rev());
    Ok(resolved)
}

fn settings(
    vendor: Vendor,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<String, TrustRefusal> {
    let requested = requested(vendor, scope, workspace).map_err(|message| {
        refusal(
            TrustCheck::SettingsOwner,
            Path::new("settings"),
            message.into(),
            "choose a valid scope".into(),
        )
    })?;
    target(scope, workspace, &requested)
}

/// `requested`, resolved, owned by the user and inside its base.
fn target(
    scope: Scope,
    workspace: Option<&Path>,
    requested: &Path,
) -> Result<String, TrustRefusal> {
    let requested = requested.to_path_buf();
    let base = base(scope, workspace, &requested);
    let canonical_base = resolve(&base).map_err(|error| {
        refusal(
            TrustCheck::SettingsSymlinkEscape,
            &base,
            format!("cannot be resolved ({error})"),
            "create the directory or choose another scope".into(),
        )
    })?;
    let resolved = resolve(&requested).map_err(|error| {
        refusal(
            TrustCheck::SettingsSymlinkEscape,
            &requested,
            format!("cannot be resolved ({error}), possibly a dangling symlink"),
            "remove the dangling symlink or point it at a file inside the settings directory"
                .into(),
        )
    })?;
    let Ok(inside) = resolved.strip_prefix(&canonical_base) else {
        return Err(refusal(
            TrustCheck::SettingsSymlinkEscape,
            &requested,
            format!(
                "resolves to {}, outside {}",
                resolved.display(),
                canonical_base.display()
            ),
            format!(
                "replace the symlink with a regular file inside {}, then retry",
                canonical_base.display()
            ),
        ));
    };
    let mut current = canonical_base.clone();
    let mut owned = vec![current.clone()];
    for component in inside.components() {
        if let Component::Normal(name) = component {
            current.push(name);
            owned.push(current.clone());
        }
    }
    for path in owned {
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            break;
        };
        if metadata.uid() != euid() {
            return Err(refusal(
                TrustCheck::SettingsOwner,
                &path,
                format!("owner uid {}, expected {}", metadata.uid(), euid()),
                format!("run chown \"$(id -u)\" {}", quote(&path)),
            ));
        }
    }
    Ok(resolved.display().to_string())
}

/// The `adapter_installations` row of one review; a refusal names the
/// paths it knows, never a guessed digest.
pub(super) fn install_record(
    vendor: Vendor,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
    result: Result<&TrustReview, &TrustRefusal>,
) -> InstallRecord {
    let requested = requested(vendor, scope, workspace)
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "<invalid settings path>".into());
    target_record(vendor.id(), scope, requested, context, result)
}

/// The `adapter_installations` row of a [`review_target`] review.
pub(crate) fn target_record(
    vendor_id: VendorId,
    scope: Scope,
    requested: String,
    context: &HookContext,
    result: Result<&TrustReview, &TrustRefusal>,
) -> InstallRecord {
    let scope_id = match scope {
        Scope::User => InstallScope::User,
        Scope::Workspace => InstallScope::Workspace,
    };
    match result {
        Ok(review) => InstallRecord {
            vendor: vendor_id,
            scope: scope_id,
            settings_path: review.settings_path.clone(),
            binary_path: review.binary_path.clone(),
            binary_canonical_path: Some(review.binary_canonical_path.clone()),
            binary_sha256: Some(review.binary_sha256.clone()),
            outcome: InstallOutcome::Passed,
            failed_check: None,
        },
        Err(refusal) => InstallRecord {
            vendor: vendor_id,
            scope: scope_id,
            settings_path: requested,
            binary_path: context
                .executable
                .as_deref()
                .map(|path| path.display().to_string())
                .filter(|path| !path.is_empty())
                .unwrap_or_else(|| "<unavailable>".into()),
            binary_canonical_path: None,
            binary_sha256: None,
            outcome: InstallOutcome::Refused,
            failed_check: Some(refusal.check),
        },
    }
}

/// The notice lines of a passed review.
pub(crate) fn render(review: &TrustReview) -> String {
    format!(
        "Trust review: passed.\n  arcctl: {} (canonical {}, owned by you or root, not writable by others)\n  SHA-256: {}\n  Settings: {} (owned by you, no symlink escape)\n",
        review.binary_path, review.binary_canonical_path, review.binary_sha256, review.settings_path
    )
}

/// The actionable refusal message.
pub(crate) fn render_refusal(refusal: &TrustRefusal) -> String {
    format!(
        "{}: the install trust review failed ({}).\n{}: {}.\nFix: {}. Nothing was written.",
        arc_ipc::client::identity::ERROR_UNTRUSTED_ADAPTER,
        refusal.check.as_str(),
        refusal.path,
        refusal.observed,
        refusal.fix
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner check that an unprivileged test cannot reach through a
    /// real file: another non-root user's binary is refused, the current
    /// user's and root's are allowed.
    #[test]
    fn binary_owner_must_be_the_current_user_or_root() {
        assert!(owner_allowed(501, 501));
        assert!(owner_allowed(0, 501));
        assert!(!owner_allowed(502, 501));
        assert!(owner_allowed(0, 0));
    }

    /// Existing prefixes are canonicalized and a missing tail is kept, so a
    /// fresh install's settings path resolves inside its base.
    #[test]
    fn resolve_canonicalizes_the_existing_prefix_only() {
        let root = std::env::temp_dir().join(format!(
            "arc-trust-resolve-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::create_dir_all(&root).unwrap();
        let canonical = fs::canonicalize(&root).unwrap();
        assert_eq!(
            resolve(&root.join(".claude/settings.json")).unwrap(),
            canonical.join(".claude/settings.json")
        );
        std::os::unix::fs::symlink(root.join("missing"), root.join("dangling")).unwrap();
        assert!(resolve(&root.join("dangling")).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
