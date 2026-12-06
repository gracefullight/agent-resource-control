//! Phase 5 Lane A: the daemon side of `setup.status` (R-019). Frozen
//! mechanism: the reply is
//! `arc_ipc::setup::read_status(arc_core::setup_state_path())`, the same
//! reader `arcctl setup status` uses, so the desktop and the CLI show one
//! state. A missing file is `not_installed`; an unreadable or invalid file
//! is `INTEGRITY_FAILED`, never a guessed mode. The read touches no
//! database, job or permit.
use arc_ipc::{Response, ERROR_INTEGRITY_FAILED};
use std::path::Path;

/// `setup.status`: ARC's own install mode.
pub(crate) fn response(request_id: &str) -> Response {
    match arc_core::setup_state_path() {
        Ok(path) => read(request_id, &path),
        Err(_) => Response::error(request_id, ERROR_INTEGRITY_FAILED),
    }
}

fn read(request_id: &str, path: &Path) -> Response {
    match arc_ipc::setup::read_status(path).map(serde_json::to_value) {
        Ok(Ok(value)) => Response::ok(request_id, value),
        _ => Response::error(request_id, ERROR_INTEGRITY_FAILED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::setup::{SetupMode, RECOVERY_COMMAND, STATE_FILE_NAME};

    #[test]
    fn missing_reduced_and_invalid_state_files() {
        let root = std::env::temp_dir().join(format!("arc-setup-dispatch-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join(STATE_FILE_NAME);
        let missing = read("r1", &path);
        let status = arc_ipc::setup::decode_result(&missing.result.unwrap()).unwrap();
        assert_eq!(status.mode, SetupMode::NotInstalled);
        let reduced = serde_json::json!({"schema_version": 1, "mode": "least_privilege",
            "reduced": ["login_service"], "reason": "flag", "recovery_command": RECOVERY_COMMAND});
        std::fs::write(&path, reduced.to_string()).unwrap();
        assert_eq!(read("r2", &path).result.unwrap(), reduced);
        std::fs::write(&path, b"{\"mode\":\"full\"}").unwrap();
        let invalid = read("r3", &path);
        assert_eq!(invalid.error.unwrap().code, ERROR_INTEGRITY_FAILED);
        assert!(invalid.result.is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
