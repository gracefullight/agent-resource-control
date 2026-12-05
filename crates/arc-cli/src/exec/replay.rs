//! TRF-020 joiner and TRF-021 superseded caller (docs/managed-exec.md).
//!
//! A joiner holds no permit and starts no process. It waits for its twin
//! (`traffic.coalesce` `twin`), then re-reads its own source tree through the
//! configured git executable. Only with the tree unchanged, the twin exited
//! and its closed spool complete does it write `JOINED`, replay the twin
//! child's stdout and stderr bytes exactly and exit with the twin's status.
//! A changed tree, an overflowed spool, a crashed twin or a daemon restart
//! writes one `JOIN_FALLBACK` notice instead and the caller runs its own
//! command once under a new job. An interrupted joiner runs nothing and
//! reports `cancelled`. Every way the joiner reports the outcome
//! (`resolve`); the last reader of a spool removes its files.
use super::{
    coalesce::call,
    tee::{directory, write_fd},
};
use crate::exec::{fingerprint, preparation, transport::Failure};
use arc_ipc::{
    client::Continuity,
    jobs::{JobId, ProcessIdentity},
    traffic::scheduling::SourceTreeIdentity,
};
use serde_json::{json, Value};
use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt, path::Path, process::ExitCode};

/// The reserved ARC exit code of a superseded caller (`EX_TEMPFAIL`).
pub(super) const SUPERSEDED_EXIT: u8 = 75;

pub(super) fn superseded(old: &JobId, newer: &JobId) -> ExitCode {
    let _ = preparation::write_notice(&format!(
        "SUPERSEDED\nNot started; a newer command replaces this check. No test result.\nReference: {}\nNewer: {}\n",
        old.as_str(),
        newer.as_str()
    ));
    ExitCode::from(SUPERSEDED_EXIT)
}

/// A join-eligible caller interrupted before it read its admission reply
/// may already be linked to a twin: release that link (`cancelled`), and
/// remove the twin's spool if this was its last reader. No link: no effect.
pub(super) fn release(socket: &Path, job: &JobId, observer: &ProcessIdentity) {
    let payload = json!({"op": "resolve", "job_id": job, "observer": observer,
        "resolution": "cancelled"});
    let Some(reply) = call(socket, payload, None).filter(|reply| reply["last"] == true) else {
        return;
    };
    let twin = reply["twin_job_id"].as_str().map(str::to_owned);
    if let Some(dir) = twin
        .and_then(|t| JobId::try_from(t).ok())
        .and_then(|t| directory(&t))
    {
        let _ = std::fs::remove_dir_all(dir);
    }
}

pub(super) struct Joiner<'a> {
    pub socket: &'a Path,
    pub job: &'a JobId,
    pub observer: &'a ProcessIdentity,
    pub twin: &'a JobId,
    pub continuity: &'a Continuity,
    /// The source tree this job was fingerprinted with.
    pub tree: Option<SourceTreeIdentity>,
}

/// `Ok` ends the caller with that code; `Err` means fall back: the notice
/// was written and the caller must run its own command once.
pub(super) fn join(joiner: &Joiner<'_>, interrupted: &dyn Fn() -> bool) -> Result<ExitCode, ()> {
    let mut pause = std::time::Duration::from_millis(10);
    loop {
        if interrupted() {
            // Release the link first, so the twin's spool is not kept for
            // a joiner that will never read it.
            joiner.resolve("cancelled");
            return Ok(preparation::stopped(Failure::Cancelled));
        }
        let state = joiner
            .request("twin", None)
            .filter(|_| joiner.continuity.confirmed());
        let Some(state) = state else {
            return joiner.fall_back("restart", "restart");
        };
        match state["state"].as_str() {
            Some("running") => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(std::time::Duration::from_millis(200));
            }
            Some("ready") => return joiner.replay(&state),
            Some("fallback") if state["cause"] == "spool_full" => {
                return joiner.fall_back("spool_full", "spool full")
            }
            _ => return joiner.fall_back("twin_crashed", "twin crashed"),
        }
    }
}

impl Joiner<'_> {
    fn request(&self, op: &str, resolution: Option<&str>) -> Option<Value> {
        let mut payload = json!({"op": op, "job_id": self.job, "observer": self.observer});
        if let Some(resolution) = resolution {
            payload["resolution"] = json!(resolution);
        }
        call(self.socket, payload, Some(self.continuity))
    }

    /// Report the outcome; the last joiner of a closed spool removes it.
    fn resolve(&self, resolution: &str) {
        let last = self
            .request("resolve", Some(resolution))
            .is_some_and(|reply| reply["last"] == true);
        if let Some(dir) = directory(self.twin).filter(|_| last) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn fall_back(&self, resolution: &str, cause: &str) -> Result<ExitCode, ()> {
        self.resolve(resolution);
        let _ = preparation::write_notice(&format!(
            "JOIN_FALLBACK\nRunning this command itself: {cause}.\nReference: {}\n",
            self.twin.as_str()
        ));
        Err(())
    }

    fn replay(&self, state: &Value) -> Result<ExitCode, ()> {
        let dir = directory(self.twin);
        let (Some(code), Some(bytes), Some(dir)) = (
            state["exit_code"]
                .as_u64()
                .and_then(|c| u8::try_from(c).ok()),
            state["byte_count"].as_u64(),
            dir.filter(|dir| state["spool_path"].as_str().map(Path::new) == Some(dir.as_path())),
        ) else {
            return self.fall_back("twin_crashed", "twin crashed");
        };
        let env: Vec<_> = std::env::vars_os().collect();
        if self.tree.is_none() || fingerprint::source_tree(&env) != self.tree {
            return self.fall_back("tree_changed", "tree changed");
        }
        let read = |name: &str| {
            let mut bytes = Vec::new();
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(dir.join(name))
                .and_then(|mut file| file.read_to_end(&mut bytes))
                .ok()
                .map(|_| bytes)
        };
        let (Some(stdout), Some(stderr)) = (read("stdout"), read("stderr")) else {
            return self.fall_back("twin_crashed", "twin crashed");
        };
        if (stdout.len() + stderr.len()) as u64 != bytes {
            return self.fall_back("twin_crashed", "twin crashed");
        }
        let _ = preparation::write_notice(&format!(
            "JOINED\nSharing the result of an identical running command.\nReference: {}\n",
            self.twin.as_str()
        ));
        let _ = write_fd(1, &stdout);
        let _ = write_fd(2, &stderr);
        self.resolve("replayed");
        Ok(ExitCode::from(code))
    }
}
