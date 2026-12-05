//! Uninstall in the package install core: remove a validated package and
//! revert ARC's settings edits in one journaled window, then prune.
use super::super::registry::PackageFile;
use super::{
    emit,
    files::{prune, prune_ancestors, publish, read_package_dir, read_state, scope_base},
    scope_name, Effects, Plan, TEMP_PREFIX,
};
use crate::hooks::install_notice::transaction::Journal;
use std::{fmt::Write as _, fs};

/// Uninstall `plan`: remove the validated package and revert ARC's
/// settings edits in one journaled window, then prune its directories.
pub(crate) fn uninstall(
    plan: &Plan<'_>,
    validate: &dyn Fn(&[PackageFile]) -> Result<(), String>,
    effects: &mut Effects<'_>,
    dry_run: bool,
) -> Result<(), String> {
    let name = plan.vendor.display_name();
    if fs::symlink_metadata(&plan.root).is_err() {
        emit(
            effects.out,
            &format!(
                "No ARC package for {name} is installed at {}; nothing was changed.\n",
                plan.root.display()
            ),
        );
        return Ok(());
    }
    let files = read_package_dir(&plan.root)?;
    validate(&files).map_err(|error| {
        format!(
            "{} is not an ARC package ARC can remove ({error}); nothing was changed.",
            plan.root.display()
        )
    })?;
    let mut edits = Vec::new();
    for edit in &plan.settings {
        let Some(current) = read_state(&edit.path).map_err(|e| {
            format!(
                "Cannot read {}: {e}. Nothing was changed.",
                edit.path.display()
            )
        })?
        else {
            continue;
        };
        let next = (edit.uninstall)(&current)?;
        edits.push((edit.path.clone(), current, next));
    }
    if dry_run {
        let mut text = format!(
            "ARC package uninstall for {name} ({} scope) would remove:\n",
            scope_name(plan.scope)
        );
        for (path, _) in &files {
            let _ = writeln!(text, "  {}", plan.root.join(path).display());
        }
        for (path, _, _) in &edits {
            let _ = writeln!(text, "  ARC's registration in {}", path.display());
        }
        text.push_str("Dry run: nothing was written.\n");
        emit(effects.out, &text);
        return Ok(());
    }
    let mut journal = Journal::begin(TEMP_PREFIX);
    let result = (|| {
        for (path, current, next) in &edits {
            match next {
                Some(next) => {
                    journal.publish(path, Some(current.clone()), next, || publish(path, next))?
                }
                None => {
                    fs::remove_file(path).map_err(|_| "Cannot remove ARC's settings file.")?;
                    journal.record(path, Some(current.clone()), None)?;
                }
            }
        }
        for (path, bytes) in &files {
            let target = plan.root.join(path);
            fs::remove_file(&target).map_err(|_| "Cannot remove an ARC package file.")?;
            journal.record(&target, Some(bytes.clone()), None)?;
        }
        Ok(())
    })();
    journal.finish(result).map_err(str::to_owned)?;
    prune(&plan.root);
    let base = scope_base(plan.scope, plan.workspace);
    let removed = edits.iter().filter(|(_, _, next)| next.is_none());
    for path in std::iter::once(&plan.root).chain(removed.map(|(path, _, _)| path)) {
        if let Some(base) = &base {
            prune_ancestors(path, base);
        }
    }
    emit(
        effects.out,
        &format!(
            "Removed the ARC package for {name} ({} scope).\n",
            scope_name(plan.scope)
        ),
    );
    Ok(())
}
