//! Persistence and validation of the Claude hook installation identity.
use super::COMMAND_SUFFIX;
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::{fs::OpenOptionsExt, io::AsRawFd},
    path::{Path, PathBuf},
};

const INVALID_IDENTITY: &str = "Invalid Claude hook identity; restore settings.json.arc-claude-id, or review and manually remove the identity and marked hook before retrying.";

pub(crate) struct Identity {
    pub(crate) id: String,
    pub(crate) commands: Vec<String>,
    pub(crate) created_events: Vec<String>,
}

fn managed_command(command: &str, id: &str) -> bool {
    let command = command
        .strip_suffix(" event=SessionStart")
        .or_else(|| command.strip_suffix(" event=SessionEnd"))
        .unwrap_or(command);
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
    name.push(".arc-claude-id");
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
    Ok(Some(Identity {
        id: id.to_owned(),
        commands: commands
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect(),
        created_events: match record.get("created_events") {
            None => Vec::new(),
            Some(Value::Array(values)) => {
                let mut events = Vec::new();
                for value in values {
                    let name = value
                        .as_str()
                        .filter(|name| matches!(*name, "SessionStart" | "SessionEnd"))
                        .ok_or(INVALID_IDENTITY)?;
                    if events.iter().any(|existing| existing == name) {
                        return Err(INVALID_IDENTITY);
                    }
                    events.push(name.to_owned());
                }
                events
            }
            Some(_) => return Err(INVALID_IDENTITY),
        },
    }))
}

pub(super) fn encode_identity(identity: &Identity) -> Result<Vec<u8>, &'static str> {
    serde_json::to_vec(&json!({"id": identity.id, "commands": identity.commands, "created_events": identity.created_events}))
        .map_err(|_| "Cannot encode Claude hook identity.")
}

pub(super) fn create_identity(path: &Path, identity: &Identity) -> Result<(), &'static str> {
    let parent = path.parent().ok_or("Invalid Claude hook identity path.")?;
    fs::create_dir_all(parent).map_err(|_| "Cannot create Claude settings directory.")?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "Cannot create Claude hook identity.")?;
    if unsafe { libc::fchmod(file.as_raw_fd(), 0o600) } != 0 {
        let _ = fs::remove_file(path);
        return Err("Cannot set Claude hook identity permissions.");
    }
    if file
        .write_all(&encode_identity(identity)?)
        .and_then(|()| file.flush())
        .is_err()
    {
        let _ = fs::remove_file(path);
        return Err("Cannot write Claude hook identity.");
    }
    Ok(())
}

pub(super) fn remove_identity(path: &Path) -> Result<(), &'static str> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Cannot remove Claude hook identity."),
    }
}
