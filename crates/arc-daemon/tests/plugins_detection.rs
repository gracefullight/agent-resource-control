//! Lane A target (VND-001): offline, bounded vendor detection served by a
//! real resident daemon through `plugins.catalogue.v1.list`. Each test names
//! the VND-001 closing-list items (`docs/requirements/closing.md`) it closes.
//! Vendor facts are those of the cited fact table there; no re-search was
//! needed. Fixtures: `plugins_detection/fixture.rs`.
#[path = "plugins_detection/fixture.rs"]
mod fixture;
#[path = "support/plugins.rs"]
mod plugins;
#[allow(dead_code)] // The shared fixture also serves unrelated workloads.
#[path = "support/runtime.rs"]
mod runtime;
mod support;
#[path = "plugins_detection/vendors.rs"]
mod vendors;

use arc_ipc::plugins::{Detection, Scope, UnavailableReason, VendorId};
use fixture::{none_installed, of, version, Place, Vendors};
use std::path::Path;

fn installed(scope: Scope, version: &str, location: impl Into<String>) -> Detection {
    Detection::Installed {
        scope,
        version: version.into(),
        location: location.into(),
    }
}

fn unavailable(scope: Scope, reason: UnavailableReason) -> Detection {
    Detection::Unavailable { scope, reason }
}

/// The documented query, recorded exactly once, or nothing for a vendor
/// whose query is not documented (its stub must never run).
fn assert_only_documented_query(v: &Vendors, vendor: &vendors::Vendor, exe: &Path) {
    let expected = match vendor.version {
        vendors::Version::Query => vec![format!("{} --version", exe.display())],
        vendors::Version::Npm(_) => Vec::new(),
    };
    assert_eq!(v.records(vendor.exe), expected, "{:?}", vendor.id);
}

/// Seam: the request is bounded and validated before any detection, and a
/// catalogue read leaves the daemon's HOME byte-for-byte unchanged.
#[test]
fn seam_catalogue_request_is_validated_and_a_read_writes_nothing_under_home() {
    let _serial = support::serial();
    let fixture = runtime::Fixture::new();
    let mut daemon = fixture.spawn_isolated("");
    let home = plugins::daemon_home(&fixture);
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::fs::write(home.join(".config/sentinel"), b"user setting").unwrap();
    let before = plugins::snapshot(&home);
    let long = format!("/{}", "a".repeat(arc_ipc::plugins::MAX_PROJECT_ROOT_BYTES));
    for invalid in ["relative/project", "/a/../b", long.as_str()] {
        let response = plugins::list(&fixture, Some(invalid));
        assert_eq!(
            response.error.map(|e| e.code).as_deref(),
            Some(arc_ipc::ERROR_INVALID_REQUEST),
            "{invalid}"
        );
    }
    let project = fixture.root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    for root in [None, Some(project.to_str().unwrap())] {
        let report = plugins::report(&fixture, root);
        assert_eq!(report.vendors.len(), 11);
    }
    assert_eq!(plugins::snapshot(&home), before);
    daemon.stop(libc::SIGTERM);
}

/// VND-001 items 1-11: with no executable and no documented file, every
/// vendor is `not_installed` in every scope its documentation names, and
/// with no project root the project scope is `project_scope_not_requested`.
#[test]
fn vnd_001_items_01_to_11_nothing_installed_is_not_installed_in_every_documented_scope() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    v.start();
    let with_root = v.report(Some(&v.project));
    let without = v.report(None);
    for vendor in &vendors::ALL {
        assert_eq!(of(&with_root, vendor.id), none_installed(vendor, true));
        assert_eq!(of(&without, vendor.id), none_installed(vendor, false));
        assert!(v.records(vendor.exe).is_empty(), "{:?}", vendor.id);
    }
    v.stop();
}

/// VND-001 items 12-22: a stub under HOME on the explicit PATH is
/// `installed{user, V}` at its PATH location, and the stub recorded exactly
/// the documented version query (none for an npm-manifest vendor).
#[test]
fn vnd_001_items_12_to_22_user_install_reports_its_version_and_runs_only_the_documented_query() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let exes: Vec<_> = vendors::ALL
        .iter()
        .map(|vendor| v.install(vendor, Place::User, &version(vendor)))
        .collect();
    v.start();
    let report = v.report(Some(&v.project));
    for (vendor, exe) in vendors::ALL.iter().zip(&exes) {
        let mut expected = none_installed(vendor, true);
        let user = expected
            .iter_mut()
            .find(|d| d.scope() == Scope::User)
            .unwrap();
        *user = installed(Scope::User, &version(vendor), exe.to_str().unwrap());
        assert_eq!(of(&report, vendor.id), expected, "{:?}", vendor.id);
        assert_only_documented_query(&v, vendor, exe);
    }
    v.stop();
}

/// VND-001 item 23: a stub outside HOME on the explicit PATH is
/// `installed{global, V}` for each vendor with a documented global scope. A
/// vendor without a documented global scope (Kiro) reports an executable
/// outside HOME as its user install, never as an undocumented global scope.
#[test]
fn vnd_001_item_23_install_outside_home_is_global_for_documented_global_vendors() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let globals = [
        VendorId::ClaudeCode,
        VendorId::Codex,
        VendorId::Cursor,
        VendorId::GrokBuild,
        VendorId::QwenCode,
        VendorId::Opencode,
    ];
    let exes: Vec<_> = globals
        .iter()
        .map(|id| {
            let vendor = vendors::get(*id);
            v.install(vendor, Place::Outside, &version(vendor))
        })
        .collect();
    let kiro = vendors::get(VendorId::Kiro);
    let kiro_exe = v.install(kiro, Place::Outside, &version(kiro));
    v.start();
    let report = v.report(None);
    for (id, exe) in globals.iter().zip(&exes) {
        let vendor = vendors::get(*id);
        let expected = vec![
            installed(Scope::Global, &version(vendor), exe.to_str().unwrap()),
            Detection::NotInstalled { scope: Scope::User },
            unavailable(Scope::Project, UnavailableReason::ProjectScopeNotRequested),
        ];
        assert_eq!(of(&report, *id), expected, "{id:?}");
        assert_only_documented_query(&v, vendor, exe);
    }
    assert_eq!(
        of(&report, VendorId::Kiro),
        [
            installed(Scope::User, &version(kiro), kiro_exe.to_str().unwrap()),
            unavailable(Scope::Project, UnavailableReason::ProjectScopeNotRequested),
        ]
    );
    assert_only_documented_query(&v, kiro, &kiro_exe);
    v.stop();
}

/// VND-001 item 23 (documented global file): Cursor's documented global
/// `hooks.json` under the system root is a global install at that file,
/// versioned by the user executable, whose query runs once for both scopes.
#[test]
fn vnd_001_item_23_documented_global_file_is_a_global_install_queried_once() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let cursor = vendors::get(VendorId::Cursor);
    let exe = v.install(cursor, Place::User, &version(cursor));
    let global = v.file(&v.system, cursor.global.unwrap(), "{\"hooks\":{}}");
    v.start();
    assert_eq!(
        of(&v.report(None), VendorId::Cursor),
        [
            installed(Scope::Global, &version(cursor), global),
            installed(Scope::User, &version(cursor), exe.to_str().unwrap()),
            unavailable(Scope::Project, UnavailableReason::ProjectScopeNotRequested),
        ]
    );
    assert_only_documented_query(&v, cursor, &exe);
    v.stop();
}

/// VND-001 item 24: a documented project file under the CLI's working
/// directory is `installed{project}` at that file; the same daemon read
/// without a project root (the desktop) is `project_scope_not_requested`.
/// DeepSeek Harness documents no project location and reports none.
#[test]
fn vnd_001_item_24_project_file_is_a_project_install_only_when_a_root_is_requested() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let mut files = Vec::new();
    for vendor in &vendors::ALL {
        v.install(vendor, Place::User, &version(vendor));
        files.push(
            vendor
                .project
                .map(|relative| v.file(&v.project, relative, "{}")),
        );
    }
    v.start();
    let with_root = v.report(Some(&v.project));
    let without = v.report(None);
    for (vendor, file) in vendors::ALL.iter().zip(files) {
        let project = |report| {
            of(report, vendor.id)
                .iter()
                .find(|d| d.scope() == Scope::Project)
                .cloned()
        };
        match file {
            Some(file) => {
                assert_eq!(
                    project(&with_root),
                    Some(installed(Scope::Project, &version(vendor), file)),
                    "{:?}",
                    vendor.id
                );
                assert_eq!(
                    project(&without),
                    Some(unavailable(
                        Scope::Project,
                        UnavailableReason::ProjectScopeNotRequested
                    ))
                );
            }
            None => {
                assert_eq!(vendor.id, VendorId::DeepseekHarness);
                assert_eq!(project(&with_root), None);
                assert_eq!(project(&without), None);
            }
        }
    }
    v.stop();
}

/// VND-001 item 25: a version query that does not finish within the
/// daemon's timeout is `unavailable{timeout}` in every scope it serves,
/// never `not_installed`, and the query and its descendant are stopped.
#[test]
fn vnd_001_item_25_timed_out_query_is_unavailable_timeout_and_is_stopped() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let claude = vendors::get(VendorId::ClaudeCode);
    let pids = v.records_dir().join("claude.pids");
    let body = format!(
        "echo $$ >> '{0}'\n/bin/sleep 30 &\necho $! >> '{0}'\nwait",
        pids.display()
    );
    let exe = v.query_stub(claude, Place::User, &body);
    v.file(&v.project, claude.project.unwrap(), "{}");
    v.start();
    let report = v.report(Some(&v.project));
    assert_eq!(
        of(&report, VendorId::ClaudeCode),
        [
            Detection::NotInstalled {
                scope: Scope::Global
            },
            unavailable(Scope::User, UnavailableReason::Timeout),
            unavailable(Scope::Project, UnavailableReason::Timeout),
        ]
    );
    assert_only_documented_query(&v, claude, &exe);
    let started = v.reported_pids("claude.pids");
    assert_eq!(started.len(), 2, "the query and its descendant");
    for pid in started {
        fixture::eventually("timed-out query process stopped", || !fixture::alive(pid));
    }
    v.stop();
}

/// VND-001 item 26: a version query that exits non-zero, or exits zero
/// without a version, is `unavailable{version_query_failed}`.
#[test]
fn vnd_001_item_26_failed_or_versionless_query_is_version_query_failed() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let cursor = vendors::get(VendorId::Cursor);
    let grok = vendors::get(VendorId::GrokBuild);
    let failed = v.query_stub(cursor, Place::User, "echo 'agent 1.0.0'\nexit 3");
    let versionless = v.query_stub(grok, Place::User, "echo 'no version here'");
    v.start();
    let report = v.report(None);
    for (vendor, exe) in [(cursor, failed), (grok, versionless)] {
        assert_eq!(
            of(&report, vendor.id),
            [
                Detection::NotInstalled {
                    scope: Scope::Global
                },
                unavailable(Scope::User, UnavailableReason::VersionQueryFailed),
                unavailable(Scope::Project, UnavailableReason::ProjectScopeNotRequested),
            ],
            "{:?}",
            vendor.id
        );
        assert_only_documented_query(&v, vendor, &exe);
    }
    v.stop();
}

/// VND-001 item 27: a malformed npm package manifest, a malformed documented
/// user file and a malformed documented project file are each
/// `unavailable{unreadable_manifest}` for their scope only.
#[test]
fn vnd_001_item_27_malformed_manifest_or_documented_file_is_unreadable_manifest() {
    let _serial = support::serial();
    let mut v = Vendors::new();
    let codex = vendors::get(VendorId::Codex);
    let codex_exe = v.npm(codex, Place::User, "@openai/codex", "{\"name\":");
    let claude = vendors::get(VendorId::ClaudeCode);
    v.install(claude, Place::User, &version(claude));
    v.file(&v.home, claude.user.unwrap(), "{not json");
    let pi = vendors::get(VendorId::Pi);
    let pi_exe = v.install(pi, Place::User, &version(pi));
    v.file(&v.project, pi.project.unwrap(), "[1,");
    v.start();
    let report = v.report(Some(&v.project));
    let unreadable = |scope| unavailable(scope, UnavailableReason::UnreadableManifest);
    assert_eq!(
        of(&report, VendorId::Codex),
        [
            Detection::NotInstalled {
                scope: Scope::Global
            },
            unreadable(Scope::User),
            Detection::NotInstalled {
                scope: Scope::Project
            },
        ]
    );
    assert_eq!(
        of(&report, VendorId::ClaudeCode),
        [
            Detection::NotInstalled {
                scope: Scope::Global
            },
            unreadable(Scope::User),
            Detection::NotInstalled {
                scope: Scope::Project
            },
        ]
    );
    assert_eq!(
        of(&report, VendorId::Pi),
        [
            installed(Scope::User, &version(pi), pi_exe.to_str().unwrap()),
            unreadable(Scope::Project),
        ]
    );
    assert_only_documented_query(&v, codex, &codex_exe);
    // An unreadable documented file decides its scope before any query.
    assert!(
        v.records(claude.exe).is_empty(),
        "{:?}",
        v.records("claude")
    );
    v.stop();
}

#[path = "plugins_detection/full.rs"]
mod full;
