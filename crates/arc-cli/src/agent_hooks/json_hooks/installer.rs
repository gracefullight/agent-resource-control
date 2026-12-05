//! The generalised settings update: one scoped, journaled change of ARC's own
//! entry with a per-settings installation identity.
use super::super::{install_notice::transaction::Journal, HookContext, InstallAction};
use super::{
    candidates::{entries, entries_mut, missing, prune, reject_unknown_candidates, update_entries},
    identity::{
        create_identity, encode_identity, hook_command, identity_path, quoted_executable,
        read_identity, remove_identity, Identity,
    },
    lossless_json::Settings,
    path_guard, transaction, JsonHookSpec,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// Follow an existing settings symlink instead of replacing it when the
/// temporary file is renamed over the settings target.
pub(super) fn follow_symlink(requested: &Path) -> Result<PathBuf, &'static str> {
    match fs::symlink_metadata(requested) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::canonicalize(requested)
            .map_err(|_| "Cannot resolve the vendor hook settings symlink."),
        Ok(_) => Ok(requested.to_path_buf()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(requested.to_path_buf()),
        Err(_) => Err("Cannot inspect the vendor hook settings."),
    }
}

/// `.arc-<id>-`, the restore-temporary prefix the journal requires as a
/// `'static` string; one small allocation per distinct vendor id.
fn temp_prefix(id: &'static str) -> &'static str {
    static PREFIXES: Mutex<Vec<(&'static str, &'static str)>> = Mutex::new(Vec::new());
    let mut prefixes = PREFIXES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, prefix)) = prefixes.iter().find(|(key, _)| *key == id) {
        return prefix;
    }
    let prefix: &'static str = Box::leak(format!(".arc-{id}-").into_boxed_str());
    prefixes.push((id, prefix));
    prefix
}

pub(super) fn configure_inner(
    spec: &JsonHookSpec,
    action: InstallAction,
    settings_path: &Path,
    context: &HookContext,
    on_contention: impl FnOnce(),
    checkpoint: impl FnOnce(),
    before_replace: impl FnOnce(),
) -> Result<(), &'static str> {
    if !settings_path.is_absolute() {
        return Err("The vendor hook settings path must be absolute.");
    }
    let guard = path_guard::Guard::capture(settings_path)?;
    let path = follow_symlink(settings_path)?;
    let _lock = transaction::Lock::acquire(&path, spec.id, on_contention)?;
    let identity_path = identity_path(spec, &path);
    let identity_snapshot = transaction::Snapshot::read(&identity_path)?;
    let existing_identity = read_identity(spec, identity_snapshot.bytes.as_deref())?;
    let settings_snapshot = transaction::Snapshot::read(&path)?;
    let mut settings = Settings::parse(settings_snapshot.bytes.as_deref().unwrap_or(b"{}"))?;
    checkpoint();
    let known_commands = existing_identity
        .as_ref()
        .map_or(&[][..], |identity| identity.commands.as_slice());
    // Number lexemes are masked in `settings.value`; ARC's entry is matched
    // in the unmasked view, so an entry shape with a number still matches.
    let view = settings.unmasked(&settings.value);
    reject_unknown_candidates(spec, &view, known_commands)?;
    settings_snapshot.ensure_current(&path)?;
    identity_snapshot.ensure_current(&identity_path)?;
    guard.check()?;
    if existing_identity.is_none() && matches!(action, InstallAction::Uninstall) {
        return Ok(());
    }
    let id = match existing_identity.as_ref() {
        Some(identity) => identity.id.clone(),
        None => arc_core::process_identity::random_job_id()
            .map_err(|_| "Cannot allocate a vendor hook identity.")?,
    };
    let new_command = match action {
        InstallAction::Install => Some(hook_command(spec, &quoted_executable(context)?, &id)),
        InstallAction::Uninstall => None,
    };
    let entry = new_command.as_deref().map(|command| (spec.entry)(command));
    let install = matches!(action, InstallAction::Install);
    // What this install creates, added to what earlier installs recorded
    // (both are suffixes of the entry path; the longer one wins).
    let mut created = existing_identity
        .as_ref()
        .map_or_else(Vec::new, |identity| identity.created.clone());
    if install {
        let now = missing(spec, &settings.value);
        if now.len() > created.len() {
            created = now;
        }
    }
    let created_file = existing_identity
        .as_ref()
        .is_some_and(|identity| identity.created_file)
        || (install
            && settings_snapshot.bytes.is_none()
            && created.len() == spec.entries_path.len());
    let view_entries = entries(spec, &view).cloned().unwrap_or_default();
    let Some(entries) = entries_mut(spec, &mut settings.value, install)? else {
        remove_identity(&identity_path)?;
        return Ok(());
    };
    let mut changed = update_entries(spec, entries, &view_entries, entry, known_commands);
    // Uninstall removes the containers ARC's install created once they are
    // empty, and the file it created once nothing is left in it.
    if !install {
        changed |= prune(spec, &mut settings.value, &created);
    }
    let remove_file = !install
        && created_file
        && settings
            .value
            .as_object()
            .is_some_and(|root| root.is_empty());
    let created_identity = existing_identity.is_none() && install;
    let encoded_settings = if changed && !remove_file {
        Some(settings.encode()?)
    } else {
        None
    };
    // One masked window; see the shared journal.
    let mut journal = Journal::begin(temp_prefix(spec.id));
    let result = (|| -> Result<(), &'static str> {
        let mut expected_identity = identity_snapshot.bytes.clone();
        if created_identity {
            let identity = Identity {
                id,
                commands: new_command.iter().cloned().collect(),
                created,
                created_file,
            };
            let encoded = encode_identity(&identity)?;
            create_identity(&identity_path, &identity)?;
            journal.record(&identity_path, None, Some(&encoded))?;
            expected_identity = Some(encoded);
        } else if let (true, true, Some(mut identity), Some(command)) =
            (changed, install, existing_identity, new_command)
        {
            let grew = identity.created != created || identity.created_file != created_file;
            if grew || !identity.commands.contains(&command) {
                if !identity.commands.contains(&command) {
                    identity.commands.push(command);
                }
                identity.created = created;
                identity.created_file = created_file;
                let encoded = encode_identity(&identity)?;
                journal.publish(
                    &identity_path,
                    identity_snapshot.bytes.clone(),
                    &encoded,
                    || identity_snapshot.write(&identity_path, spec.id, &encoded),
                )?;
                expected_identity = Some(encoded);
            }
        }
        if let Some(encoded_settings) = &encoded_settings {
            let committed_identity = transaction::Snapshot::read(&identity_path)?;
            if committed_identity.bytes != expected_identity {
                return Err("The vendor hook identity changed during the update; review the current settings and retry.");
            }
            // Journaled before publication: an error after the new bytes
            // are in place (a failed cleanup) still restores the previous
            // settings.
            journal.publish(
                &path,
                settings_snapshot.bytes.clone(),
                encoded_settings,
                || {
                    settings_snapshot.write_with(&path, spec.id, encoded_settings, || {
                        before_replace();
                        guard.check()?;
                        committed_identity.ensure_current(&identity_path)
                    })
                },
            )?;
        }
        if remove_file {
            // The file ARC created holds nothing else: remove it, journaled
            // so a later failure restores it.
            identity_snapshot.ensure_current(&identity_path)?;
            settings_snapshot.ensure_current(&path)?;
            guard.check()?;
            fs::remove_file(&path).map_err(|_| "Cannot remove the vendor hook settings.")?;
            journal.record(&path, settings_snapshot.bytes.clone(), None)?;
        }
        if !install {
            identity_snapshot.ensure_current(&identity_path)?;
            remove_identity(&identity_path)?;
            journal.record(&identity_path, identity_snapshot.bytes.clone(), None)?;
        }
        Ok(())
    })();
    journal.finish(result)
}
