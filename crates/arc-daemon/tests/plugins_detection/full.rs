//! VND-001 items 28 and 29 over one full fixture: every vendor installed
//! under HOME and outside it, with documented user, global and project files.
use super::{fixture::Place, vendors, Vendors};
use crate::{plugins, runtime::instrumentation, support};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Every vendor at both places, with every documented file of the oracle.
fn full(v: &Vendors) -> Vec<(PathBuf, PathBuf)> {
    vendors::ALL
        .iter()
        .map(|vendor| {
            let user = v.install(vendor, Place::User, &super::version(vendor));
            let outside = v.install(vendor, Place::Outside, "9.9.9");
            for (base, relative) in [
                (&v.system, vendor.global),
                (&v.home, vendor.user),
                (&v.project, vendor.project),
            ] {
                if let Some(relative) = relative {
                    v.file(base, relative, "{\"hooks\":{}}");
                }
            }
            (user, outside)
        })
        .collect()
}

/// VND-001 item 28: detection reads leave HOME, the project root and the
/// system root byte-for-byte unchanged, and start nothing but documented
/// version queries: each query vendor's stubs record exactly one
/// `--version` per resolved executable, and npm-manifest stubs never run.
#[test]
fn vnd_001_item_28_detection_writes_nothing_and_runs_only_documented_queries() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let installs = full(&v);
    let before = [&v.home, &v.project, &v.system].map(|root| plugins::snapshot(root));
    v.start();
    let with_root = v.report(Some(&v.project));
    let without = v.report(None);
    assert!(with_root.is_valid() && without.is_valid());
    let after = [&v.home, &v.project, &v.system].map(|root| plugins::snapshot(root));
    assert_eq!(after, before);
    for (vendor, (user, outside)) in vendors::ALL.iter().zip(&installs) {
        let mut records = v.records(vendor.exe);
        records.sort();
        let mut expected = match vendor.version {
            vendors::Version::Query => {
                let queried = |exe: &Path| format!("{} --version", exe.display());
                let mut lines = vec![queried(user), queried(user)];
                // Only vendors with a documented global scope query the
                // executable outside HOME; the others report the HOME one.
                if vendor.global.is_some() {
                    lines.extend([queried(outside), queried(outside)]);
                }
                lines
            }
            vendors::Version::Npm(_) => Vec::new(),
        };
        expected.sort();
        assert_eq!(records, expected, "{:?}", vendor.id);
    }
    v.stop();
}

/// `plugins.catalogue.v1.list` for `project_root` with the negotiated
/// catalogue information, on a fresh authenticated connection.
fn informed_list(v: &Vendors, project_root: &str) -> arc_ipc::Response {
    let mut stream = crate::runtime::connect(&v.fixture.socket);
    let mut request =
        arc_ipc::Request::new("plugins-fixture-info", arc_ipc::plugins::OPERATION_LIST);
    request.payload = serde_json::json!(arc_ipc::plugins::CatalogueRequest {
        project_root: Some(project_root.to_owned()),
        catalogue_info: Some(true),
    });
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    assert_eq!(response.request_id, request.request_id);
    response
}

/// VND-001 item 29 (CLI half): built `arcctl plugins list --json`, run in the
/// project directory, prints exactly the record the daemon serves for that
/// project root; the desktop bridge's request (`project_root: null`) is the
/// daemon read without a root, which the same daemon serves unchanged.
#[test]
fn vnd_001_item_29_arcctl_json_is_the_daemon_record_for_its_working_directory() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let installs = full(&v);
    v.start();
    let arcctl = Path::new(env!("CARGO_BIN_EXE_arc-daemon")).with_file_name("arcctl");
    assert!(
        arcctl.is_file(),
        "prerequisite missing: {} (build it with cargo build -p arc-cli --bin arcctl)",
        arcctl.display()
    );
    let mut command = Command::new(&arcctl);
    command
        .args(["plugins", "list", "--json"])
        .env_clear()
        .env("HOME", &v.home)
        .env("PATH", v.path())
        .env(arc_core::ARC_SOCKET_PATH, &v.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &v.fixture.database)
        .current_dir(&v.project)
        .stdin(Stdio::null());
    instrumentation::forward(&mut command);
    let output =
        crate::runtime::child_watchdog::output(&mut command, "arcctl plugins list").unwrap();
    assert!(output.status.success(), "{output:?}");
    let printed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let cwd = fs::canonicalize(&v.project).unwrap();
    // arcctl negotiates `plugins.catalogue.info.v1` (VND-011), so the daemon
    // record it prints is the one served to a request carrying that flag.
    let served = informed_list(&v, cwd.to_str().unwrap());
    assert_eq!(Some(printed), served.result);
    let desktop = plugins::list(&v.fixture, None).result.unwrap();
    assert_eq!(
        arc_ipc::plugins::decode_report(&desktop).unwrap(),
        v.report(None)
    );
    // Both reads detected the fixture installs (not an empty catalogue).
    let report = v.report(Some(&cwd));
    for (vendor, (user, _)) in vendors::ALL.iter().zip(&installs) {
        let detections = super::of(&report, vendor.id);
        assert!(
            detections.iter().any(|d| matches!(d,
                arc_ipc::plugins::Detection::Installed { location, .. }
                    if location == user.to_str().unwrap())),
            "{:?}: {detections:?}",
            vendor.id
        );
    }
    // Only documented queries ran, once per resolved executable and read.
    for vendor in &vendors::ALL {
        let records = v.records(vendor.exe);
        match vendor.version {
            vendors::Version::Query => assert!(
                !records.is_empty() && records.iter().all(|line| line.ends_with(" --version")),
                "{:?}: {records:?}",
                vendor.id
            ),
            vendors::Version::Npm(_) => assert!(records.is_empty(), "{:?}", vendor.id),
        }
    }
    v.stop();
}
