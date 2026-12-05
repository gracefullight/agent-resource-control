//! The per-settings identity sidecar `<settings>.arc-<id>-id` and the command
//! text ARC installs.
use super::{super::HookContext, JsonHookSpec};
use serde_json::{json, Value};
use std::{
    ffi::{CString, OsStr},
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawFd},
    path::{Path, PathBuf},
};

const INVALID_IDENTITY: &str = "Invalid vendor hook identity; restore the .arc-<id>-id sidecar next to the hook settings, or review and manually remove the identity and marked hook before retrying.";

pub(crate) struct Identity {
    pub(crate) id: String,
    pub(crate) commands: Vec<String>,
    /// The suffix of `spec.entries_path` ARC's install created; uninstall
    /// removes those containers once they are empty.
    pub(crate) created: Vec<String>,
    /// Whether ARC's install created the settings file; uninstall removes it
    /// once nothing is left in it.
    pub(crate) created_file: bool,
}

/// The hook command for a shell-quoted executable; the install notice prints
/// it before any write.
pub(crate) fn hook_command(spec: &JsonHookSpec, quoted_executable: &str, id: &str) -> String {
    format!("{quoted_executable}{} id={id}", spec.command_suffix)
}

/// The sidecar beside `settings`.
pub(crate) fn identity_path(spec: &JsonHookSpec, settings: &Path) -> PathBuf {
    let mut name = settings.as_os_str().to_os_string();
    name.push(format!(".arc-{}-id", spec.id));
    PathBuf::from(name)
}

pub(crate) fn read_identity(
    spec: &JsonHookSpec,
    bytes: Option<&[u8]>,
) -> Result<Option<Identity>, &'static str> {
    let Some(bytes) = bytes else { return Ok(None) };
    let record: Value = serde_json::from_slice(bytes).map_err(|_| INVALID_IDENTITY)?;
    let id = record
        .get("id")
        .and_then(Value::as_str)
        .ok_or(INVALID_IDENTITY)?;
    if !valid_id(id) {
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
                .is_some_and(|command| managed_command(spec, command, id))
        })
    {
        return Err(INVALID_IDENTITY);
    }
    let path = spec.entries_path;
    // Both fields are omitted when empty, so an identity written before they
    // existed reads as "created nothing". Only a non-empty suffix of the
    // spec's path, and the file only with the whole path, are ARC's.
    let created = match record.get("created") {
        None => Vec::new(),
        Some(value) => {
            let keys: Vec<String> = value
                .as_array()
                .ok_or(INVALID_IDENTITY)?
                .iter()
                .map(|key| key.as_str().map(str::to_owned).ok_or(INVALID_IDENTITY))
                .collect::<Result<_, _>>()?;
            if keys.is_empty()
                || keys.len() > path.len()
                || path[path.len() - keys.len()..] != keys[..]
            {
                return Err(INVALID_IDENTITY);
            }
            keys
        }
    };
    let created_file = match record.get("created_file") {
        None => false,
        Some(Value::Bool(true)) if created.len() == path.len() => true,
        Some(_) => return Err(INVALID_IDENTITY),
    };
    Ok(Some(Identity {
        id: id.to_owned(),
        commands: commands
            .iter()
            .filter_map(|value| value.as_str().map(str::to_owned))
            .collect(),
        created,
        created_file,
    }))
}

/// Thirty-two lowercase hexadecimal digits.
pub(super) fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn managed_command(spec: &JsonHookSpec, command: &str, id: &str) -> bool {
    let suffix = format!("{} id={id}", spec.command_suffix);
    let Some(quoted_path) = command.strip_suffix(&suffix) else {
        return false;
    };
    let Some(encoded_path) = quoted_path
        .strip_prefix('\'')
        .and_then(|path| path.strip_suffix('\''))
    else {
        return false;
    };
    // Match exactly the quoting emitted by `quoted_executable`, including
    // embedded apostrophes. A suffix alone must not claim a user's compound
    // command.
    let path = encoded_path.replace("'\\''", "'");
    Path::new(&path).is_absolute()
        && !path.contains('\0')
        && path.replace('\'', "'\\''") == encoded_path
}

/// The shell-quoted absolute path of an available arcctl executable.
pub(super) fn quoted_executable(context: &HookContext) -> Result<String, &'static str> {
    let executable = context
        .executable
        .as_deref()
        .filter(|path| path.is_absolute() && executable_file(path))
        .and_then(Path::to_str)
        .ok_or("An available absolute arcctl executable is required.")?;
    Ok(format!("'{}'", executable.replace('\'', "'\\''")))
}

fn executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(path) = CString::new(OsStr::new(path).as_bytes()) else {
        return false;
    };
    // SAFETY: path is a live, NUL-terminated C string.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

pub(super) fn encode_identity(identity: &Identity) -> Result<Vec<u8>, &'static str> {
    let mut record = serde_json::Map::new();
    record.insert("id".into(), json!(identity.id));
    record.insert("commands".into(), json!(identity.commands));
    if !identity.created.is_empty() {
        record.insert("created".into(), json!(identity.created));
    }
    if identity.created_file {
        record.insert("created_file".into(), json!(true));
    }
    serde_json::to_vec(&Value::Object(record))
        .map_err(|_| "Cannot encode the vendor hook identity.")
}

pub(super) fn create_identity(path: &Path, identity: &Identity) -> Result<(), &'static str> {
    let parent = path.parent().ok_or("Invalid vendor hook identity path.")?;
    fs::create_dir_all(parent).map_err(|_| "Cannot create the vendor hook settings directory.")?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "Cannot create the vendor hook identity.")?;
    // SAFETY: the descriptor is open and owned by `file`.
    if unsafe { libc::fchmod(file.as_raw_fd(), 0o600) } != 0 {
        let _ = fs::remove_file(path);
        return Err("Cannot set vendor hook identity permissions.");
    }
    if file
        .write_all(&encode_identity(identity)?)
        .and_then(|()| file.flush())
        .is_err()
    {
        let _ = fs::remove_file(path);
        return Err("Cannot write the vendor hook identity.");
    }
    Ok(())
}

pub(super) fn remove_identity(path: &Path) -> Result<(), &'static str> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Cannot remove the vendor hook identity."),
    }
}
