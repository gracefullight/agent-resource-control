//! A logging `git` placed first on the fixture daemon's PATH. The daemon's
//! Project discovery resolves `git` on its PATH (`check-ignore`, `ls-files`,
//! `rev-parse`), so every line of the log is one discovery call the daemon
//! made. A test can also make one repository's lookups fail, or hold them at
//! an observed barrier until it releases them. Anything else runs
//! `/usr/bin/git` unchanged.
use crate::{lab, sweep_daemon::SweepDaemon};
use std::{fs, path::Path, path::PathBuf};

pub struct GitShim {
    control: PathBuf,
}

impl GitShim {
    /// Write `<bin>/git` before the daemon starts.
    pub fn install(prepared: &SweepDaemon) -> Self {
        let control = prepared.fixture.root.join("git-shim");
        fs::create_dir_all(&control).unwrap();
        let dir = control.to_str().unwrap();
        assert!(!dir.contains('\''), "{dir}");
        // At most 3,000 polls of 20 ms (60 s) at the barrier, then fail.
        let script = format!(
            "#!/bin/sh\n\
             c='{dir}'\n\
             printf '%s %s\\n' \"$2\" \"$3\" >> \"$c/calls.log\"\n\
             if [ \"$1\" = -C ]; then\n\
               if [ -f \"$c/fail\" ] && [ \"$(/bin/cat \"$c/fail\")\" = \"$2\" ]; then exit 128; fi\n\
               if [ -f \"$c/hold\" ] && [ \"$(/bin/cat \"$c/hold\")\" = \"$2\" ]; then\n\
                 : > \"$c/held\"; n=0\n\
                 while [ ! -e \"$c/release\" ]; do\n\
                   n=$((n + 1)); [ \"$n\" -gt 3000 ] && exit 128; /bin/sleep 0.02\n\
                 done\n\
               fi\n\
             fi\n\
             exec /usr/bin/git \"$@\"\n"
        );
        prepared.stub("git", &script);
        Self { control }
    }

    /// Every discovery call so far: `<repository> <subcommand>`.
    pub fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.control.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The calls made for one repository.
    pub fn calls_for(&self, repository: &Path) -> usize {
        let prefix = format!("{} ", repository.to_str().unwrap());
        self.calls()
            .iter()
            .filter(|call| call.starts_with(&prefix))
            .count()
    }

    /// Every Git lookup in `repository` fails (exit 128), or none with `None`.
    pub fn fail(&self, repository: Option<&Path>) {
        let path = self.control.join("fail");
        match repository {
            Some(repository) => fs::write(path, repository.to_str().unwrap()).unwrap(),
            None => fs::remove_file(path).unwrap(),
        }
    }

    /// Hold `repository`'s lookups until [`Self::release`].
    pub fn hold(&self, repository: &Path) {
        let _ = fs::remove_file(self.control.join("release"));
        fs::write(self.control.join("hold"), repository.to_str().unwrap()).unwrap();
    }

    /// Wait (60 s watchdog) until a held lookup reached the barrier.
    pub fn wait_held(&self) {
        let held = self.control.join("held");
        lab::wait("git lookup held at the barrier", &mut || held.exists());
    }

    pub fn release(&self) {
        fs::write(self.control.join("release"), "").unwrap();
    }
}
