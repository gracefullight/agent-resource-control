//! Locate ARC's entries in the settings document: ownership, ambiguity and
//! the read-only recogniser used by health and override scans.
use super::{
    identity::{identity_path, read_identity, valid_id},
    installer::follow_symlink,
    lossless_json::Settings,
    JsonHookSpec,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

const ROOT_TYPE: &str = "The vendor hook settings must be a JSON object.";
const SECTION_TYPE: &str = "A vendor hook settings section must be a JSON object.";
const ARRAY_TYPE: &str = "The vendor hook entries must be a JSON array.";
const AMBIGUOUS: &str = "Ambiguous ARC hook: restore its matching .arc-<id>-id sidecar next to the hook settings, or review and manually remove the candidate before retrying.";

/// The entry array at `spec.entries_path`. A missing section is created when
/// `create` is set and otherwise reported as `None`; a section of the wrong
/// type is an error either way.
pub(super) fn entries_mut<'a>(
    spec: &JsonHookSpec,
    root: &'a mut Value,
    create: bool,
) -> Result<Option<&'a mut Vec<Value>>, &'static str> {
    let mut node = root;
    for (index, key) in spec.entries_path.iter().enumerate() {
        let last = index + 1 == spec.entries_path.len();
        let object =
            node.as_object_mut()
                .ok_or(if index == 0 { ROOT_TYPE } else { SECTION_TYPE })?;
        if !object.contains_key(*key) {
            if !create {
                return Ok(None);
            }
            object.insert((*key).to_owned(), if last { json!([]) } else { json!({}) });
        }
        node = object.get_mut(*key).ok_or(SECTION_TYPE)?;
    }
    node.as_array_mut().map(Some).ok_or(ARRAY_TYPE)
}

pub(super) fn entries<'a>(spec: &JsonHookSpec, root: &'a Value) -> Option<&'a Vec<Value>> {
    spec.entries_path
        .iter()
        .try_fold(root, |node, key| node.get(*key))?
        .as_array()
}

/// ARC-entry recogniser: the entry ARC would write for one of its recorded
/// commands.
pub(crate) fn owned_entry(spec: &JsonHookSpec, entry: &Value, known_commands: &[String]) -> bool {
    known_commands
        .iter()
        .any(|command| *entry == (spec.entry)(command))
}

pub(super) fn reject_unknown_candidates(
    spec: &JsonHookSpec,
    settings: &Value,
    known_commands: &[String],
) -> Result<(), &'static str> {
    // Inspect every value, not just the entry shape ARC writes. A marked
    // entry elsewhere may be a moved hook or a user-authored copy; neither is
    // ours to delete or update by command text alone.
    let markers = marker_count(spec, settings);
    let owned = entries(spec, settings).map_or(0, |entries| {
        entries
            .iter()
            .filter(|entry| owned_entry(spec, entry, known_commands))
            .count()
    });
    if markers == 0 || (markers == 1 && owned == 1) {
        Ok(())
    } else {
        Err(AMBIGUOUS)
    }
}

fn marker_count(spec: &JsonHookSpec, value: &Value) -> usize {
    match value {
        Value::Array(values) => values.iter().map(|value| marker_count(spec, value)).sum(),
        Value::Object(values) => values
            .iter()
            .map(|(key, value)| markers_in_text(spec, key) + marker_count(spec, value))
            .sum(),
        Value::String(text) => markers_in_text(spec, text),
        _ => 0,
    }
}

fn markers_in_text(spec: &JsonHookSpec, text: &str) -> usize {
    // A string is one candidate even if its executable path also contains
    // marker-like text. Inspect every occurrence within the string. Text
    // appended to the identity is still part of the shell comment: it must
    // not hide an otherwise active hook, even without a sidecar or when its
    // executable moved.
    usize::from(text.match_indices(spec.marker).any(|(index, _)| {
        let tail = &text[index + spec.marker.len()..];
        tail.get(..32).is_some_and(valid_id)
    }))
}

/// Replace, remove or append ARC's entry; whether the array changed. `view`
/// is the same array with its number lexemes unmasked (empty when the array
/// was just created), so ARC's entry is found whatever numbers its shape has.
pub(super) fn update_entries(
    spec: &JsonHookSpec,
    entries: &mut Vec<Value>,
    view: &[Value],
    entry: Option<Value>,
    known_commands: &[String],
) -> bool {
    match (
        view.iter()
            .position(|current| owned_entry(spec, current, known_commands)),
        entry,
    ) {
        (Some(index), Some(entry)) if view[index] != entry => {
            entries[index] = entry;
            true
        }
        (Some(_), Some(_)) | (None, None) => false,
        (Some(index), None) => {
            entries.remove(index);
            true
        }
        (None, Some(entry)) => {
            entries.push(entry);
            true
        }
    }
}

/// The keys of `spec.entries_path` missing from `root`, the suffix ARC's
/// install creates; empty when every container exists.
pub(super) fn missing(spec: &JsonHookSpec, root: &Value) -> Vec<String> {
    let mut node = root;
    for (index, key) in spec.entries_path.iter().enumerate() {
        match node.get(*key) {
            Some(next) => node = next,
            None => {
                return spec.entries_path[index..]
                    .iter()
                    .map(|key| (*key).to_owned())
                    .collect()
            }
        }
    }
    Vec::new()
}

/// Remove each container of `created` (a suffix of `spec.entries_path`)
/// that is empty, deepest first, stopping at the first that still holds
/// anything; whether `root` changed.
pub(super) fn prune(spec: &JsonHookSpec, root: &mut Value, created: &[String]) -> bool {
    let path = spec.entries_path;
    let start = path.len().saturating_sub(created.len());
    let mut changed = false;
    for depth in (start..path.len()).rev() {
        let mut parent = &mut *root;
        for key in &path[..depth] {
            match parent.get_mut(*key) {
                Some(next) => parent = next,
                None => return changed,
            }
        }
        let Some(object) = parent.as_object_mut() else {
            return changed;
        };
        let empty = match object.get(path[depth]) {
            Some(Value::Array(values)) => values.is_empty(),
            Some(Value::Object(values)) => values.is_empty(),
            _ => false,
        };
        if !empty {
            return changed;
        }
        object.remove(path[depth]);
        changed = true;
    }
    changed
}

fn marked_strings(spec: &JsonHookSpec, value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Array(values) => values
            .iter()
            .for_each(|value| marked_strings(spec, value, found)),
        Value::Object(values) => values
            .values()
            .for_each(|value| marked_strings(spec, value, found)),
        Value::String(text) if markers_in_text(spec, text) > 0 => found.push(text.clone()),
        _ => {}
    }
}

/// Read-only recogniser for health and override scans: the 1-based position
/// and command of ARC's entry in `settings`. The identity sidecar decides when
/// it is valid; without one, an entry carrying the marker in exactly one
/// string is taken to be ARC's. Never writes.
pub(crate) fn installed_command(spec: &JsonHookSpec, settings: &Path) -> Option<(u32, String)> {
    let path = follow_symlink(settings).ok()?;
    let parsed = Settings::parse(&fs::read(&path).ok()?).ok()?;
    let document = parsed.unmasked(&parsed.value);
    let known = match fs::read(identity_path(spec, &path)) {
        Ok(bytes) => read_identity(spec, Some(&bytes)).ok().flatten(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    }
    .map(|identity| identity.commands)
    .unwrap_or_default();
    for (index, entry) in entries(spec, &document)?.iter().enumerate() {
        let command = if known.is_empty() {
            let mut found = Vec::new();
            marked_strings(spec, entry, &mut found);
            found.sort();
            found.dedup();
            match found.as_slice() {
                [only] => Some(only.clone()),
                _ => None,
            }
        } else {
            known
                .iter()
                .find(|command| *entry == (spec.entry)(command))
                .cloned()
        };
        if let Some(command) = command {
            return Some((u32::try_from(index + 1).ok()?, command));
        }
    }
    None
}
