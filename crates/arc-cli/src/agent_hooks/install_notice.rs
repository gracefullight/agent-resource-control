//! Lane B: installer consent and transactional safety (VND-008, VND-010,
//! AT-PLG-03), shared by the Claude Code, Codex and Cursor installers.
//!
//! `arcctl hooks install` calls [`before_install`] before any write and
//! before the installer takes its lock. It prints the permission and risk
//! notice to stderr: every file the install writes, the hook command run on
//! each tool call, what that hook can see and change, and the pause and undo
//! commands. Running the explicit install command after the notice is the
//! consent; there is no prompt. `--dry-run` prints the notice and writes
//! nothing. ARC offers no system-level (global or managed) install scope:
//! the only scopes are the user's HOME and an explicit workspace. The
//! masked write-and-verify window with its rollback is [`transaction`], so
//! each installer calls one implementation. The install trust review
//! ([`trust_review`], R-016 item 2) runs after the notice and before any
//! write, prints the canonical arcctl path and its SHA-256, refuses a
//! failed check as `UNTRUSTED_ADAPTER`, and its result is recorded through
//! the daemon ([`record`]); the Cursor Guard grade's notice facts come from
//! [`cursor_guard`].
#[path = "install_notice/cursor_guard.rs"]
pub(super) mod cursor_guard;
#[path = "install_notice/record.rs"]
pub(crate) mod record;
#[path = "install_notice/transaction.rs"]
pub(crate) mod transaction;
#[path = "trust_review.rs"]
pub(crate) mod trust_review;

use super::{
    cursor,
    registry::{InstallError, NoticeRequest},
    HookContext, Scope, Vendor,
};
use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(super) enum Next {
    /// Run the installer.
    Install,
    /// Stop with this exit status; nothing was written.
    Exit(ExitCode),
}

pub(super) fn before_install(
    vendor: Vendor,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
    dry_run: bool,
    grade: cursor::GradeArg,
) -> Next {
    if let Some(message) = grade.refusal(vendor) {
        eprintln!("{message}");
        return Next::Exit(ExitCode::FAILURE);
    }
    match notice(vendor, scope, workspace, context, grade.is_guard()) {
        Ok(text) => eprint!("{text}"),
        // An adapter without an install path refuses before any output.
        Err(error @ InstallError::NotYetSupported(_)) => {
            eprintln!("{error}");
            return Next::Exit(ExitCode::FAILURE);
        }
        // The installer reports the same invalid scope without writing.
        Err(_) if !dry_run => return Next::Install,
        Err(message) => {
            eprintln!("{message}");
            return Next::Exit(ExitCode::FAILURE);
        }
    }
    // R-016 item 2: the trust review precedes every write. A dry run
    // prints it and records nothing; a refusal writes no settings or
    // backup byte and is recorded best-effort.
    let review = trust_review::review(vendor, scope, workspace, context);
    let row = |review| trust_review::install_record(vendor, scope, workspace, context, review);
    let review = match review {
        Ok(review) => review,
        Err(refusal) => {
            eprintln!("{}", trust_review::render_refusal(&refusal));
            if !dry_run {
                record::record(&row(Err(&refusal)));
            }
            return Next::Exit(ExitCode::FAILURE);
        }
    };
    eprint!("{}", trust_review::render(&review));
    if dry_run {
        eprintln!("Dry run: nothing was written.");
        return Next::Exit(ExitCode::SUCCESS);
    }
    record::record(&row(Ok(&review)));
    Next::Install
}

/// The one result line of a successful install.
pub(super) fn installed(vendor: Vendor, scope: Scope, workspace: Option<&Path>) {
    let place = match workspace {
        Some(workspace) if matches!(scope, Scope::Workspace) => format!(
            "workspace scope; add --project {}",
            quote(&workspace.display().to_string())
        ),
        _ => "user scope".to_owned(),
    };
    eprintln!(
        "Installed the ARC hook for {} ({place}). Check: arcctl plugins health",
        name(vendor)
    );
}

fn name(vendor: Vendor) -> &'static str {
    vendor.id().display_name()
}

pub(crate) fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub(super) fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// The settings file the installer will write, following a settings symlink
/// as the installer does.
pub(super) fn resolved(path: PathBuf) -> PathBuf {
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(&path).unwrap_or(path)
        }
        _ => path,
    }
}

/// The existing identity's id, read without the lock; a fresh install
/// allocates a new one.
pub(super) fn recorded_id(identity: &Path, read: impl FnOnce(&[u8]) -> Option<String>) -> String {
    fs::read(identity)
        .ok()
        .and_then(|bytes| read(&bytes))
        .unwrap_or_else(|| "<new 32-hex id>".to_owned())
}

fn notice(
    vendor: Vendor,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
    guard: bool,
) -> Result<String, InstallError> {
    let executable = context
        .executable
        .as_deref()
        .filter(|path| path.is_absolute())
        .and_then(Path::to_str)
        .map(quote);
    let executable = executable.as_deref().unwrap_or("<arcctl path unavailable>");
    let facts = vendor.adapter().notice(&NoticeRequest {
        scope,
        workspace,
        executable,
        guard,
    })?;
    let spelling = vendor.adapter().spelling();
    let undo_scope = match (scope, workspace) {
        (Scope::Workspace, Some(workspace)) => format!(
            "workspace --workspace {}",
            quote(&workspace.display().to_string())
        ),
        _ => "user".to_owned(),
    };
    let scope_name = match scope {
        Scope::User => "user",
        Scope::Workspace => "workspace",
    };
    let mut text = format!(
        "ARC hook install notice for {} ({scope_name} scope). Nothing has been written yet.\nFiles:\n",
        name(vendor)
    );
    for (path, role) in &facts.files {
        let _ = writeln!(text, "  {} ({role})", path.display());
    }
    let _ = writeln!(text, "Runs on each tool call: {}", facts.command);
    if let Some(also) = &facts.also {
        let _ = writeln!(text, "Also runs at session start and end: {also}");
    }
    let _ = writeln!(text, "Can see: {}", facts.see);
    let _ = writeln!(text, "Can change: {}", facts.change);
    if let Some(block) = facts.block {
        let _ = writeln!(text, "Can block: {block}");
    }
    let _ = writeln!(text, "Pause: arcctl plugins disable {spelling}");
    let _ = writeln!(
        text,
        "Undo: arcctl hooks uninstall {spelling} --scope {undo_scope}"
    );
    Ok(text)
}
