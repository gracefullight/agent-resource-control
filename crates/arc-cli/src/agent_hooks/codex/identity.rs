//! The Codex identity sidecar `hooks.json.arc-codex-id`: ARC's installation
//! id, the commands it installed, and what its install created.
//!
//! `created` lists the keys of the `hooks` → `PreToolUse` path that did not
//! exist before ARC's install (always a suffix of that path), and
//! `created_file` records that the settings file itself did not exist.
//! Uninstall removes exactly those containers once they are empty, and the
//! file once nothing is left in it, so a round trip restores the original
//! bytes (VND-005 item 2). Both fields are omitted when empty, so an identity
//! written before they existed still reads, and reads as "created nothing".
use super::COMMAND_SUFFIX;
use serde_json::{json, Map, Value};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::{fs::OpenOptionsExt, io::AsRawFd},
    path::{Path, PathBuf},
};

const INVALID_IDENTITY: &str = "Invalid Codex hook identity; restore hooks.json.arc-codex-id, or review and manually remove the identity and marked hook before retrying.";

/// The container path ARC's entry lives in.
pub(super) const PATH: [&str; 2] = ["hooks", "PreToolUse"];

pub(crate) struct Identity {
    pub(crate) id: String,
    pub(crate) commands: Vec<String>,
    /// The suffix of [`PATH`] ARC's install created.
    pub(crate) created: Vec<String>,
    /// Whether ARC's install created the settings file.
    pub(crate) created_file: bool,
}

/// The suffix of [`PATH`] missing from `root`; empty when all exist.
pub(super) fn missing(root: &Value) -> Vec<String> {
    let mut node = Some(root);
    for (index, key) in PATH.iter().enumerate() {
        match node.and_then(|value| value.get(*key)) {
            Some(next) => node = Some(next),
            None => return PATH[index..].iter().map(|key| (*key).to_owned()).collect(),
        }
    }
    Vec::new()
}

/// The longer of two suffixes of [`PATH`].
pub(super) fn wider(left: Vec<String>, right: Vec<String>) -> Vec<String> {
    if right.len() > left.len() {
        right
    } else {
        left
    }
}

/// Remove each container of `created` that is empty, deepest first, and stop
/// at the first one that still holds anything; whether `root` changed.
pub(super) fn prune(root: &mut Value, created: &[String]) -> bool {
    let start = PATH.len() - created.len();
    let mut changed = false;
    for depth in (start..PATH.len()).rev() {
        let mut parent = &mut *root;
        for key in &PATH[..depth] {
            match parent.get_mut(*key) {
                Some(next) => parent = next,
                None => return changed,
            }
        }
        let Some(object) = parent.as_object_mut() else {
            return changed;
        };
        let empty = match object.get(PATH[depth]) {
            Some(Value::Array(values)) => values.is_empty(),
            Some(Value::Object(values)) => values.is_empty(),
            _ => false,
        };
        if !empty {
            return changed;
        }
        object.remove(PATH[depth]);
        changed = true;
    }
    changed
}

fn managed_command(command: &str, id: &str) -> bool {
    let suffix = format!("{COMMAND_SUFFIX} id={id}");
    let Some(quoted_path) = command.strip_suffix(&suffix) else {
        return false;
    };
    let Some(encoded_path) = quoted_path
        .strip_prefix('\'')
        .and_then(|path| path.strip_suffix('\''))
    else {
        return false;
    };
    // Match exactly the quoting emitted by hook_entry, including embedded
    // apostrophes. A suffix alone must not claim a user's compound command.
    let path = encoded_path.replace("'\\''", "'");
    Path::new(&path).is_absolute()
        && !path.contains('\0')
        && path.replace('\'', "'\\''") == encoded_path
}

pub(crate) fn identity_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".arc-codex-id");
    PathBuf::from(name)
}

pub(crate) fn read_identity(bytes: Option<&[u8]>) -> Result<Option<Identity>, &'static str> {
    let Some(bytes) = bytes else { return Ok(None) };
    let record: Value = serde_json::from_slice(bytes).map_err(|_| INVALID_IDENTITY)?;
    let id = record
        .get("id")
        .and_then(Value::as_str)
        .ok_or(INVALID_IDENTITY)?;
    if id.len() != 32
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(INVALID_IDENTITY);
    }
    let commands = record
        .get("commands")
        .and_then(Value::as_array)
        .ok_or(INVALID_IDENTITY)?;
    if commands.is_empty()
        || commands.iter().any(|value| {
            !value
                .as_str()
                .is_some_and(|command| managed_command(command, id))
        })
    {
        return Err(INVALID_IDENTITY);
    }
    let created = match record.get("created") {
        None => Vec::new(),
        Some(value) => {
            let keys: Vec<String> = value
                .as_array()
                .ok_or(INVALID_IDENTITY)?
                .iter()
                .map(|key| key.as_str().map(str::to_owned).ok_or(INVALID_IDENTITY))
                .collect::<Result<_, _>>()?;
            // Only a non-empty suffix of the documented path is ARC's.
            if keys.is_empty()
                || keys.len() > PATH.len()
                || PATH[PATH.len() - keys.len()..] != keys[..]
            {
                return Err(INVALID_IDENTITY);
            }
            keys
        }
    };
    let created_file = match record.get("created_file") {
        None => false,
        Some(Value::Bool(true)) if created.len() == PATH.len() => true,
        Some(_) => return Err(INVALID_IDENTITY),
    };
    Ok(Some(Identity {
        id: id.to_owned(),
        commands: commands
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect(),
        created,
        created_file,
    }))
}

pub(super) fn encode_identity(identity: &Identity) -> Result<Vec<u8>, &'static str> {
    let mut record = Map::new();
    record.insert("id".into(), json!(identity.id));
    record.insert("commands".into(), json!(identity.commands));
    if !identity.created.is_empty() {
        record.insert("created".into(), json!(identity.created));
    }
    if identity.created_file {
        record.insert("created_file".into(), json!(true));
    }
    serde_json::to_vec(&Value::Object(record)).map_err(|_| "Cannot encode Codex hook identity.")
}

pub(super) fn create_identity(path: &Path, identity: &Identity) -> Result<(), &'static str> {
    let parent = path.parent().ok_or("Invalid Codex hook identity path.")?;
    fs::create_dir_all(parent).map_err(|_| "Cannot create Codex settings directory.")?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "Cannot create Codex hook identity.")?;
    // SAFETY: the descriptor is open and owned by `file`.
    if unsafe { libc::fchmod(file.as_raw_fd(), 0o600) } != 0 {
        let _ = fs::remove_file(path);
        return Err("Cannot set Codex hook identity permissions.");
    }
    if file
        .write_all(&encode_identity(identity)?)
        .and_then(|()| file.flush())
        .is_err()
    {
        let _ = fs::remove_file(path);
        return Err("Cannot write Codex hook identity.");
    }
    Ok(())
}

pub(super) fn remove_identity(path: &Path) -> Result<(), &'static str> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Cannot remove Codex hook identity."),
    }
}

#[cfg(test)]
#[path = "identity_tests.rs"]
mod tests;
