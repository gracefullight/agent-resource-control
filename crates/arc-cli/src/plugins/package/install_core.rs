//! The shared package install core (VND-003 item 2; contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`). Contract owned and
//! frozen in wave 2: lanes request changes through the Chief.
//!
//! `arcctl plugins install|uninstall <vendor>` install a package file tree
//! and optional settings edits into the vendor's documented location,
//! reusing the hook installers' safety pieces:
//!
//! - the install notice layout of `agent_hooks/install_notice.rs`
//!   ("Nothing has been written yet.", Files, Can see, Can change, Pause,
//!   Undo), printed before any write; `--dry-run` prints it and writes
//!   nothing;
//! - the trust review `agent_hooks/trust_review.rs` of the registered
//!   arcctl and every target path, refused as `UNTRUSTED_ADAPTER`, and its
//!   `plugins.install.v1` record;
//! - the masked write-and-verify journal of
//!   `agent_hooks/install_notice/transaction.rs`, which restores every
//!   previous byte on a failure or SIGINT/SIGTERM inside the window.
//!
//! A successful install prints the verbatim Undo and the next step
//! `arcctl plugins health`. Uninstall removes only a package that passes the
//! format's validation and reverts only ARC's settings edits; directories
//! are pruned only after the journal commits: the package root, then every
//! now-empty ancestor of it and of a removed settings file, up to but never
//! including the scope base (the workspace, or HOME). A directory that
//! still holds any entry is kept. [`hook_conflict`] lets a lane
//! refuse a package alongside an installed `arcctl hooks install` entry.
use super::registry::{PackageError, PackageFile, PackageFormat};
use crate::hooks::{
    install_notice::{quote, record, transaction::Journal, trust_review},
    HookContext, Scope, Vendor,
};
use arc_ipc::plugins::{install_record::InstallRecord, VendorId};
use std::{
    fmt::Write as _,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Temporary files of a package write; the notice lists their directory.
const TEMP_PREFIX: &str = ".arc-package-";

/// The install edit: current bytes (None: absent) to the new bytes.
pub(crate) type InstallEdit = Box<dyn Fn(Option<&[u8]>) -> Result<Vec<u8>, String>>;
/// The uninstall edit: installed bytes to the restored ones (None: remove).
pub(crate) type UninstallEdit = Box<dyn Fn(&[u8]) -> Result<Option<Vec<u8>>, String>>;

/// A settings file the install registers the package in, as a pure edit of
/// its bytes. `install` maps the current bytes (None: absent) to the new
/// bytes; `uninstall` maps the installed bytes to the restored ones, or
/// `None` to remove a file ARC created.
pub(crate) struct SettingsEdit {
    pub(crate) path: PathBuf,
    pub(crate) role: &'static str,
    pub(crate) install: InstallEdit,
    pub(crate) uninstall: UninstallEdit,
}

/// The notice facts of a package install (VND-008).
pub(crate) struct PackageNotice {
    /// The hook command the vendor runs on each tool call, when any.
    pub(crate) command: Option<String>,
    pub(crate) see: &'static str,
    pub(crate) change: &'static str,
}

/// One install or uninstall, fully resolved before anything is printed.
pub(crate) struct Plan<'a> {
    pub(crate) vendor: VendorId,
    pub(crate) scope: Scope,
    pub(crate) workspace: Option<&'a Path>,
    pub(crate) root: PathBuf,
    pub(crate) files: Vec<PackageFile>,
    pub(crate) settings: Vec<SettingsEdit>,
    pub(crate) notice: PackageNotice,
}

/// Where the core prints and records; production uses stderr and the
/// daemon record, tests capture both.
pub(crate) struct Effects<'a> {
    pub(crate) out: &'a mut dyn Write,
    pub(crate) record: &'a mut dyn FnMut(&InstallRecord),
    pub(crate) context: &'a HookContext,
}

/// `arcctl plugins install` for a registered format.
pub(crate) fn install_format(
    format: &dyn PackageFormat,
    scope: Scope,
    workspace: Option<&Path>,
    package: Option<&Path>,
    dry_run: bool,
) -> Result<(), String> {
    let plan = (|| {
        check_scope(scope, workspace)?;
        let notice = format.notice()?;
        let root = format.install_root(scope, workspace)?;
        let files = match package {
            Some(dir) => read_package_dir(dir).map_err(PackageError::Refused)?,
            None => format.files()?,
        };
        format.validate(&files)?;
        let settings = format.settings(scope, workspace, &root)?;
        format.preflight(scope, workspace)?;
        Ok::<_, PackageError>(Plan {
            vendor: format.vendor(),
            scope,
            workspace,
            root,
            files,
            settings,
            notice,
        })
    })()
    .map_err(|error| error.to_string())?;
    with_production_effects(|effects| install(&plan, effects, dry_run))
}

/// `arcctl plugins uninstall` for a registered format.
pub(crate) fn uninstall_format(
    format: &dyn PackageFormat,
    scope: Scope,
    workspace: Option<&Path>,
    dry_run: bool,
) -> Result<(), String> {
    let plan = (|| {
        check_scope(scope, workspace)?;
        let notice = format.notice()?;
        let root = format.install_root(scope, workspace)?;
        let settings = format.settings(scope, workspace, &root)?;
        Ok::<_, PackageError>(Plan {
            vendor: format.vendor(),
            scope,
            workspace,
            root,
            files: Vec::new(),
            settings,
            notice,
        })
    })()
    .map_err(|error| error.to_string())?;
    let validate = |files: &[PackageFile]| format.validate(files).map_err(|e| e.to_string());
    with_production_effects(|effects| uninstall(&plan, &validate, effects, dry_run))
}

fn with_production_effects(
    run: impl FnOnce(&mut Effects<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let context = HookContext {
        executable: std::env::current_exe().ok(),
    };
    let mut stderr = io::stderr().lock();
    let mut send = |row: &InstallRecord| record::record(row);
    run(&mut Effects {
        out: &mut stderr,
        record: &mut send,
        context: &context,
    })
}

/// The scope rules of `arcctl hooks install`.
fn check_scope(scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
    match (scope, workspace) {
        (Scope::Workspace, Some(dir)) if dir.is_absolute() && dir.is_dir() => Ok(()),
        (Scope::Workspace, _) => Err(PackageError::Refused(
            "A workspace scope requires an existing absolute --workspace directory.".into(),
        )),
        (Scope::User, Some(_)) => Err(PackageError::Refused(
            "--workspace is only valid for workspace scope.".into(),
        )),
        (Scope::User, None) => Ok(()),
    }
}

/// ARC's hook entry for `vendor` in `scope`, when `arcctl hooks install`
/// installed one: its settings path.
#[allow(dead_code)] // Seam: lanes call it through `hook_conflict`.
pub(crate) fn hook_entry_present(
    vendor: VendorId,
    scope: Scope,
    workspace: Option<&Path>,
) -> Option<PathBuf> {
    let adapter = Vendor::from_id(vendor).adapter();
    let settings = adapter.hook_settings(scope, workspace)?;
    matches!(
        adapter.scan_hook(&settings),
        crate::hooks::registry::hook_scan::HookScan::Installed { .. }
    )
    .then_some(settings)
}

/// Refuse a package install while the vendor's ARC hook entry is
/// installed in the same scope, so one tool call is not enforced twice.
#[allow(dead_code)] // Seam: a lane's `PackageFormat::preflight` calls it.
pub(crate) fn hook_conflict(
    vendor: VendorId,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<(), PackageError> {
    let Some(settings) = hook_entry_present(vendor, scope, workspace) else {
        return Ok(());
    };
    Err(PackageError::Refused(format!(
        "PLUGINS_INSTALL_HOOK_PRESENT\nThe ARC hook for {name} is already installed in {path}; the package would \
handle each tool call a second time. Run arcctl hooks uninstall {id} --scope {scope} first. Nothing was written.",
        name = vendor.display_name(),
        path = settings.display(),
        id = vendor.as_str(),
        scope = undo_scope(scope, workspace),
    )))
}

fn undo_scope(scope: Scope, workspace: Option<&Path>) -> String {
    match (scope, workspace) {
        (Scope::Workspace, Some(dir)) => {
            format!(
                "workspace --workspace {}",
                quote(&dir.display().to_string())
            )
        }
        _ => "user".to_owned(),
    }
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "user",
        Scope::Workspace => "workspace",
    }
}

/// The notice, in the hook installers' layout.
fn notice(plan: &Plan<'_>) -> String {
    let name = plan.vendor.display_name();
    let id = plan.vendor.as_str();
    let mut text = format!(
        "ARC package install notice for {name} ({} scope). Nothing has been written yet.\nFiles:\n",
        scope_name(plan.scope)
    );
    for (path, _) in &plan.files {
        let _ = writeln!(text, "  {} (package file)", plan.root.join(path).display());
    }
    for edit in &plan.settings {
        let _ = writeln!(text, "  {} ({})", edit.path.display(), edit.role);
    }
    if let Some(command) = &plan.notice.command {
        let _ = writeln!(text, "Runs on each tool call: {command}");
    }
    let _ = writeln!(text, "Can see: {}", plan.notice.see);
    let _ = writeln!(text, "Can change: {}", plan.notice.change);
    let _ = writeln!(text, "Pause: arcctl plugins disable {id}");
    let _ = writeln!(text, "{}", undo_line(plan));
    text
}

fn undo_line(plan: &Plan<'_>) -> String {
    format!(
        "Undo: arcctl plugins uninstall {} --scope {}",
        plan.vendor.as_str(),
        undo_scope(plan.scope, plan.workspace)
    )
}

/// Every target path the install writes, the package root first.
fn targets(plan: &Plan<'_>) -> Vec<PathBuf> {
    std::iter::once(plan.root.clone())
        .chain(plan.settings.iter().map(|edit| edit.path.clone()))
        .collect()
}

fn emit(out: &mut dyn Write, text: &str) {
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

/// Install `plan`: notice, trust review, then one journaled write window.
pub(crate) fn install(
    plan: &Plan<'_>,
    effects: &mut Effects<'_>,
    dry_run: bool,
) -> Result<(), String> {
    if let Some(path) = plan
        .files
        .iter()
        .map(|(p, _)| p)
        .find(|p| !safe_relative(p))
    {
        return Err(format!(
            "The package path {path} leaves the package root. Nothing was written."
        ));
    }
    if fs::symlink_metadata(&plan.root).is_ok() {
        return Err(format!(
            "PLUGINS_INSTALL_PRESENT\n{} already exists. Run arcctl plugins uninstall {} --scope {} first, \
or replace it with arcctl plugins update. Nothing was written.",
            plan.root.display(),
            plan.vendor.as_str(),
            undo_scope(plan.scope, plan.workspace)
        ));
    }
    // Every new settings byte is computed before the notice; a refusal
    // writes nothing.
    let mut edits = Vec::new();
    for edit in &plan.settings {
        let previous = read_state(&edit.path).map_err(|e| {
            format!(
                "Cannot read {}: {e}. Nothing was written.",
                edit.path.display()
            )
        })?;
        let next = (edit.install)(previous.as_deref())?;
        edits.push((edit.path.clone(), previous, next));
    }
    emit(effects.out, &notice(plan));
    let mut first = None;
    for target in targets(plan) {
        let review =
            trust_review::review_target(plan.scope, plan.workspace, &target, effects.context);
        let row = |review| {
            trust_review::target_record(
                plan.vendor,
                plan.scope,
                plan.root.display().to_string(),
                effects.context,
                review,
            )
        };
        match review {
            Ok(review) => {
                first.get_or_insert_with(|| (row(Ok(&review)), trust_review::render(&review)));
            }
            Err(refusal) => {
                emit(
                    effects.out,
                    &format!("{}\n", trust_review::render_refusal(&refusal)),
                );
                if !dry_run {
                    (effects.record)(&row(Err(&refusal)));
                }
                return Err("Nothing was written.".into());
            }
        }
    }
    let (passed, rendered) = first.expect("the root is always reviewed");
    emit(effects.out, &rendered);
    if dry_run {
        emit(effects.out, "Dry run: nothing was written.\n");
        return Ok(());
    }
    (effects.record)(&passed);
    let mut created = Vec::new();
    let mut journal = Journal::begin(TEMP_PREFIX);
    let result = (|| {
        for (path, bytes) in &plan.files {
            let target = plan.root.join(path);
            make_parents(&target, &mut created)?;
            journal.publish(&target, None, bytes, || publish(&target, bytes))?;
        }
        for (path, previous, next) in &edits {
            make_parents(path, &mut created)?;
            journal.publish(path, previous.clone(), next, || publish(path, next))?;
        }
        Ok(())
    })();
    if let Err(message) = journal.finish(result) {
        for dir in created.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
        return Err(message.to_owned());
    }
    let place = match plan.scope {
        Scope::User => "user scope".to_owned(),
        Scope::Workspace => format!("workspace scope, {}", plan.root.display()),
    };
    emit(
        effects.out,
        &format!(
            "Installed the ARC package for {} ({place}).\n{}\nNext step: arcctl plugins health\n",
            plan.vendor.display_name(),
            undo_line(plan)
        ),
    );
    Ok(())
}

#[path = "install_core/files.rs"]
mod files;
#[path = "install_core/remove.rs"]
mod remove;
pub(crate) use files::read_package_dir;
use files::{make_parents, publish, read_state, safe_relative};
pub(crate) use remove::uninstall;

#[cfg(test)]
#[path = "install_core_tests.rs"]
mod tests;
