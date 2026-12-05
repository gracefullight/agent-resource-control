//! Fixture vendor installs for one real resident daemon.
//!
//! The daemon starts with a cleared environment, its fixture HOME, explicit
//! socket and database paths, `ARC_PLUGINS_SYSTEM_ROOT` set to a fixture
//! directory and an explicit PATH of fixture directories only: no host
//! directory is on it, so no real vendor executable can resolve and no host
//! `/etc` or `/Library` file is read. Vendor executables are offline `/bin/sh`
//! stubs that append their argv to a record file outside HOME and the
//! project. The daemon is stopped and the fixture directory removed on drop.
use super::vendors::{self, Vendor, Version};
use crate::{
    plugins,
    runtime::{Fixture, OwnedChild},
};
use arc_ipc::plugins::{Detection, PluginCatalogueReport, VendorId};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Where a vendor executable is installed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Under HOME on the explicit PATH (`~/.local/bin`, `~/.npm-global`).
    User,
    /// Outside HOME on the explicit PATH (`<root>/opt`).
    Outside,
}

pub struct Vendors {
    // Declared first, so the daemon is stopped before the directory goes.
    daemon: Option<OwnedChild>,
    pub home: PathBuf,
    pub system: PathBuf,
    pub project: PathBuf,
    records: PathBuf,
    path: String,
    /// Processes a stub reported; killed on drop if still alive.
    reported: Vec<i32>,
    pub fixture: Fixture,
}

impl Vendors {
    pub fn new() -> Self {
        let fixture = Fixture::new();
        let home = plugins::daemon_home(&fixture);
        let (system, project, records) = (
            fixture.root.join("system"),
            fixture.root.join("project"),
            fixture.root.join("records"),
        );
        let bins = [
            home.join(".local/bin"),
            home.join(".npm-global/bin"),
            fixture.root.join("opt/bin"),
            fixture.root.join("opt/npm/bin"),
        ];
        for directory in bins.iter().chain([&system, &project, &records]) {
            fs::create_dir_all(directory).unwrap();
        }
        let path = bins
            .iter()
            .map(|b| b.to_str().unwrap())
            .collect::<Vec<_>>()
            .join(":");
        Self {
            daemon: None,
            home,
            system,
            project,
            records,
            path,
            reported: Vec::new(),
            fixture,
        }
    }

    /// Start the production daemon on the fixture configuration.
    pub fn start(&mut self) {
        let mut command = self.fixture.isolated_command("");
        command
            .env("PATH", &self.path)
            .env("ARC_PLUGINS_SYSTEM_ROOT", &self.system);
        let mut child = OwnedChild::new(command.spawn().unwrap());
        self.fixture.wait_for(&mut child, "arc-daemon ready.");
        self.daemon = Some(child);
    }

    pub fn stop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.stop(libc::SIGTERM);
        }
    }

    /// The explicit PATH the daemon and the built CLI receive.
    pub fn path(&self) -> &str {
        &self.path
    }

    fn bin(&self, place: Place, npm: bool) -> PathBuf {
        match (place, npm) {
            (Place::User, false) => self.home.join(".local/bin"),
            (Place::User, true) => self.home.join(".npm-global/bin"),
            (Place::Outside, false) => self.fixture.root.join("opt/bin"),
            (Place::Outside, true) => self.fixture.root.join("opt/npm/bin"),
        }
    }

    /// A recording `/bin/sh` stub named `name` in `directory`; `body` runs
    /// after the record line.
    fn stub(&self, directory: &Path, name: &str, body: &str) -> PathBuf {
        let record = self.records.join(format!("{name}.log"));
        let path = directory.join(name);
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$0 $*\" >> '{}'\n{body}\n",
            record.display()
        );
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Install `vendor` at `place` answering version `version`: a query
    /// vendor's stub prints `<exe> <version>`; an npm vendor gets a package
    /// manifest and a bin symlink to a stub that must never run. Returns the
    /// executable's path on the explicit PATH.
    pub fn install(&self, vendor: &Vendor, place: Place, version: &str) -> PathBuf {
        match vendor.version {
            Version::Query => {
                self.query_stub(vendor, place, &format!("echo '{} {version}'", vendor.exe))
            }
            Version::Npm(package) => {
                let manifest = format!("{{\"name\":\"{package}\",\"version\":\"{version}\"}}");
                self.npm(vendor, place, package, &manifest)
            }
        }
    }

    /// A query vendor's stub with an explicit `body`.
    pub fn query_stub(&self, vendor: &Vendor, place: Place, body: &str) -> PathBuf {
        assert!(matches!(vendor.version, Version::Query));
        self.stub(&self.bin(place, false), vendor.exe, body)
    }

    /// An npm global install under the prefix of `place` whose package
    /// manifest holds exactly `manifest`.
    pub fn npm(&self, vendor: &Vendor, place: Place, package: &str, manifest: &str) -> PathBuf {
        let bin = self.bin(place, true);
        let package_dir = bin.parent().unwrap().join("lib/node_modules").join(package);
        fs::create_dir_all(package_dir.join("bin")).unwrap();
        fs::write(package_dir.join("package.json"), manifest).unwrap();
        let target = self.stub(&package_dir.join("bin"), vendor.exe, "exit 9");
        let link = bin.join(vendor.exe);
        symlink(&target, &link).unwrap();
        link
    }

    /// Write `relative` under `base` (a directory when it ends in `/`) and
    /// return the location the daemon reports for it.
    pub fn file(&self, base: &Path, relative: &str, contents: &str) -> String {
        let path = base.join(relative.trim_end_matches('/'));
        if relative.ends_with('/') {
            fs::create_dir_all(&path).unwrap();
        } else {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
        }
        path.to_str().unwrap().to_owned()
    }

    /// Every invocation the stubs of `exe` recorded, as `<path> <args>`.
    pub fn records(&self, exe: &str) -> Vec<String> {
        fs::read_to_string(self.records.join(format!("{exe}.log")))
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// Process ids a stub wrote to `<records>/<name>`, owned by this fixture.
    pub fn reported_pids(&mut self, name: &str) -> Vec<i32> {
        let pids: Vec<i32> = fs::read_to_string(self.records.join(name))
            .unwrap_or_default()
            .lines()
            .map(|line| line.parse().unwrap())
            .collect();
        self.reported.extend(&pids);
        pids
    }

    pub fn records_dir(&self) -> &Path {
        &self.records
    }

    /// The validated catalogue record for `project_root`.
    pub fn report(&self, project_root: Option<&Path>) -> PluginCatalogueReport {
        plugins::report(&self.fixture, project_root.map(|p| p.to_str().unwrap()))
    }
}

impl Drop for Vendors {
    fn drop(&mut self) {
        self.stop();
        for pid in &self.reported {
            // SAFETY: signal 0 probes; SIGKILL only a process this fixture's
            // stub reported and that is still alive.
            if unsafe { libc::kill(*pid, 0) } == 0 {
                unsafe { libc::kill(*pid, libc::SIGKILL) };
            }
        }
    }
}

/// The detections of `vendor` in `report`.
pub fn of(report: &PluginCatalogueReport, vendor: VendorId) -> &[Detection] {
    &report
        .vendors
        .iter()
        .find(|record| record.vendor_id() == vendor)
        .unwrap()
        .detections
}

/// Whether a process with this id still exists (a zombie counts).
pub fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only probes for existence.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Wait for observed state; the deadline is a diagnostic watchdog only.
#[track_caller]
pub fn eventually(label: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !check() {
        assert!(Instant::now() < deadline, "{label}: 60 s watchdog");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The detections a vendor reports when nothing of it is installed.
pub fn none_installed(vendor: &Vendor, project: bool) -> Vec<Detection> {
    use arc_ipc::plugins::{Scope, UnavailableReason};
    let mut expected = Vec::new();
    if vendor.global.is_some() {
        expected.push(Detection::NotInstalled {
            scope: Scope::Global,
        });
    }
    expected.push(Detection::NotInstalled { scope: Scope::User });
    if vendor.project.is_some() {
        expected.push(if project {
            Detection::NotInstalled {
                scope: Scope::Project,
            }
        } else {
            Detection::Unavailable {
                scope: Scope::Project,
                reason: UnavailableReason::ProjectScopeNotRequested,
            }
        });
    }
    expected
}

pub fn version(vendor: &Vendor) -> String {
    vendors::version_of(vendor.id)
}
