//! Current-directory enumeration of the current user's processes
//! (owned-resources contract, wave 1): the "no process cwd inside it" check
//! of the Worktree Janitor (SRS 12.9) and the Browser Reaper (SRS 12.7).
//!
//! One bounded [`crate::process_scan::scan`] pass; each listed process's cwd
//! is read natively and kept only while that very process (PID, start time,
//! boot) is still alive after the read. Read-only: no signal, no subprocess.
//! A process whose cwd cannot be read is counted in `unreadable`, never
//! treated as outside a path.
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use std::path::{Path, PathBuf};

/// One process and its current directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessCwd {
    pub identity: ProcessIdentity,
    pub cwd: PathBuf,
}

/// The cwds read in one pass. `unreadable` counts listed processes whose
/// cwd could not be read or that exited during the read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cwds {
    pub processes: Vec<ProcessCwd>,
    pub unreadable: u64,
}

impl Cwds {
    /// The processes whose cwd is `root` or below it (component-wise).
    pub fn inside<'a>(&'a self, root: &'a Path) -> impl Iterator<Item = &'a ProcessCwd> + 'a {
        self.processes
            .iter()
            .filter(move |p| p.cwd.starts_with(root))
    }
}

/// The current directories of the current user's processes.
pub fn current_directories() -> Cwds {
    let scan = crate::process_scan::scan();
    let mut cwds = Cwds {
        processes: Vec::with_capacity(scan.processes.len()),
        unreadable: scan.unreadable,
    };
    for process in scan.processes {
        match crate::footprint::native_cwd(process.identity.pid) {
            Some(cwd) if probe_live(&process.identity) == IdentityStatus::VerifiedMatch => {
                cwds.processes.push(ProcessCwd {
                    identity: process.identity,
                    cwd,
                });
            }
            _ => cwds.unreadable += 1,
        }
    }
    cwds
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_listed_with_its_own_cwd() {
        let own = std::env::current_dir().unwrap().canonicalize().unwrap();
        let cwds = current_directories();
        let pid = std::process::id();
        let me = cwds
            .processes
            .iter()
            .find(|p| p.identity.pid == pid)
            .expect("the test process is listed");
        assert_eq!(me.cwd.canonicalize().unwrap(), own);
        assert!(cwds.inside(&me.cwd).any(|p| p.identity.pid == pid));
        assert!(cwds
            .inside(Path::new("/nonexistent-arc-cwd-root"))
            .next()
            .is_none());
    }
}
