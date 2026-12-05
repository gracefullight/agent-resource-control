//! Integration case (VND-012 item 1 with VND-014): Lane C's health check
//! reads Lane A's per-vendor switch. Built `arcctl` and a real resident
//! daemon; the hooks ARC can install are installed by built `arcctl hooks install` in
//! the fixture HOME and Cursor is switched OFF by built `arcctl plugins
//! disable cursor`. Uses the fixtures in `health`, `cases` and
//! `plugins_daemon`.
use crate::{
    cases, coordination,
    health::{arcctl, expected_health, health, install, tmpdir, VENDORS},
    plugins_daemon::Daemon,
};
use arc_ipc::plugins::{health::HealthState, switch::SWITCHABLE, Observation, VendorId};
use std::fs;

fn switch(daemon: &Daemon, action: &str, vendor: &str) {
    let output = arcctl(daemon, &["plugins", action, vendor]);
    assert!(output.status.success(), "{action} {vendor}: {output:?}");
}

/// The health state of each vendor ARC installs into, in fixed order.
fn states(daemon: &Daemon) -> Vec<(VendorId, HealthState, bool)> {
    let (output, report) = health(daemon);
    assert!(output.status.success(), "{output:?}");
    report
        .vendors
        .iter()
        .map(|v| (v.vendor, v.health.clone(), v.probe_job_id.is_some()))
        .collect()
}

/// With Cursor OFF, `plugins health --json` reports Cursor `off` with no
/// probe job and Claude Code and Codex `pass`, each with its own probe job;
/// every vendor with no installed hook is `not_installed` and never probed;
/// the human output names Cursor as paused. `plugins list --json` shows
/// `enabled` Observed for every switchable vendor (Cursor false, all others
/// true) together with the catalogue information for every vendor.
/// Switching Cursor back ON makes it pass and be probed again. No probe
/// directory is left behind.
#[test]
fn health_reports_off_for_a_switched_off_vendor_and_pass_for_the_others() {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    for (vendor, ..) in VENDORS {
        install(&daemon, vendor);
    }
    switch(&daemon, "disable", "cursor");
    // Every other switchable vendor has no installed hook: not_installed
    // and never probed.
    let expected = |cursor: HealthState| -> Vec<_> {
        let known = [
            (VendorId::ClaudeCode, HealthState::Pass),
            (VendorId::Codex, HealthState::Pass),
            (VendorId::Cursor, cursor),
        ];
        expected_health(&known)
            .into_iter()
            .map(|(vendor, state)| {
                let probed = state == HealthState::Pass;
                (vendor, state, probed)
            })
            .collect()
    };
    assert_eq!(states(&daemon), expected(HealthState::Off));
    let human = arcctl(&daemon, &["plugins", "health"]);
    assert!(human.status.success(), "{human:?}");
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(
        text.contains(
            "Cursor: Off · ARC is paused for this vendor; the hook passes commands through\n"
        ),
        "{text}"
    );
    for name in ["Claude Code", "Codex"] {
        assert!(
            text.contains(&format!("{name}: Pass · probe job ")),
            "{text}"
        );
    }
    let project = daemon.fixture.root.join("project");
    let (_, report) = cases::report(&daemon, &project);
    assert_eq!(report.vendors.len(), SWITCHABLE.len());
    for record in &report.vendors {
        assert!(
            record.descriptor.info.is_some(),
            "{:?} has no catalogue info",
            record.vendor_id()
        );
        // Every registered vendor has a switch, ON by default; only the
        // one switched off reads false.
        assert!(SWITCHABLE.contains(&record.vendor_id()));
        assert_eq!(
            record.enabled,
            Observation::Observed {
                value: record.vendor_id() != VendorId::Cursor
            },
            "{:?}",
            record.vendor_id()
        );
    }
    switch(&daemon, "enable", "cursor");
    assert_eq!(
        states(&daemon),
        expected(HealthState::Pass),
        "Cursor ON is probed again; vendors with no installed hook stay not_installed"
    );
    assert_eq!(
        fs::read_dir(tmpdir(&daemon)).unwrap().count(),
        0,
        "probe directory left"
    );
    daemon.stop();
}
