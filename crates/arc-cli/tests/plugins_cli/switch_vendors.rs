//! VND-014 for every registered vendor: built `arcctl plugins enable|disable`
//! against a real resident daemon takes each canonical wire id in
//! `SWITCHABLE` (and the existing `claude`, `codex`, `cursor` spellings),
//! moves exactly that vendor's switch, and refuses an unknown name with the
//! valid list, changing nothing. Uses the fixtures in `health`, `cases` and
//! `plugins_daemon`.
use crate::{cases, coordination, health::arcctl, plugins_daemon::Daemon};
use arc_ipc::plugins::{switch::SWITCHABLE, Observation, VendorId};

/// Every switchable vendor's `enabled` as `plugins list --json` serves it.
fn enabled(daemon: &Daemon) -> Vec<(VendorId, bool)> {
    let project = daemon.fixture.root.join("project");
    let (_, report) = cases::report(daemon, &project);
    report
        .vendors
        .iter()
        .map(|record| match record.enabled {
            Observation::Observed { value } => (record.vendor_id(), value),
            ref other => panic!("{:?}: {other:?}", record.vendor_id()),
        })
        .collect()
}

/// Only `off` reads false.
fn all_on_except(off: Option<VendorId>) -> Vec<(VendorId, bool)> {
    SWITCHABLE.iter().map(|v| (*v, Some(*v) != off)).collect()
}

fn run_switch(daemon: &Daemon, action: &str, name: &str, vendor: VendorId) {
    let output = arcctl(daemon, &["plugins", action, name]);
    assert!(output.status.success(), "{action} {name}: {output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let state = if action == "disable" { "OFF" } else { "ON" };
    assert!(
        text.starts_with(&format!(
            "{}: ARC handling is now {state} (was ",
            vendor.display_name()
        )),
        "{text}"
    );
    assert_eq!(
        enabled(daemon),
        all_on_except((action == "disable").then_some(vendor)),
        "{action} {name}"
    );
}

/// Each canonical wire id switches exactly its own vendor off and on, each
/// legacy spelling does the same for its vendor, and every refusal of an
/// unknown name names the valid ids and leaves every switch ON.
#[test]
fn every_registered_vendor_switches_by_its_wire_id_and_unknown_names_are_refused() {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    assert_eq!(enabled(&daemon), all_on_except(None));
    for vendor in SWITCHABLE {
        run_switch(&daemon, "disable", vendor.as_str(), vendor);
        run_switch(&daemon, "enable", vendor.as_str(), vendor);
    }
    for (spelling, vendor) in [
        ("claude", VendorId::ClaudeCode),
        ("codex", VendorId::Codex),
        ("cursor", VendorId::Cursor),
    ] {
        run_switch(&daemon, "disable", spelling, vendor);
        run_switch(&daemon, "enable", spelling, vendor);
    }
    for unknown in ["kiro2", "Claude", "KIRO"] {
        for action in ["enable", "disable"] {
            let output = arcctl(&daemon, &["plugins", action, unknown]);
            assert!(!output.status.success(), "{action} {unknown}: {output:?}");
            assert!(output.stdout.is_empty(), "{action} {unknown}: {output:?}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            for vendor in SWITCHABLE {
                assert!(
                    stderr.contains(vendor.as_str()),
                    "{action} {unknown} does not list {}: {stderr}",
                    vendor.as_str()
                );
            }
        }
    }
    assert_eq!(enabled(&daemon), all_on_except(None));
    daemon.stop();
}
