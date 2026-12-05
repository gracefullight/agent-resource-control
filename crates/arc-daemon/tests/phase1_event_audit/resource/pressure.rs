//! Controlled Meter data through the resident supervisor and its audit writer.
use super::audit_rows;
use crate::{fixture, journey, runtime, support};
use arc_core::meter::MemoryPressure;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

fn snapshot(f: &runtime::Fixture) -> Option<arc_core::meter::MeterSnapshot> {
    arc_ipc::meter::snapshot_until(
        &f.socket,
        "resource-audit-meter",
        Instant::now() + Duration::from_secs(10),
        &|| false,
    )
    .ok()
}

/// The injected source establishes daemon logging of a Meter observation;
/// it is not evidence of an operating-system-raised pressure event.
#[test]
fn controlled_meter_pressure_is_audited_by_the_daemon() {
    let _serial = support::serial();
    let f = runtime::Fixture::with_binary(PathBuf::from(env!(
        "CARGO_BIN_EXE_arc-pressure-daemon-fixture"
    )));
    let control = f.root.join("pressure-control");
    fs::write(&control, "Critical").unwrap();
    let mut command = f.isolated_command("");
    command.env("ARC_PRESSURE_CONTROL", &control);
    let mut daemon = runtime::OwnedChild::new(command.spawn().unwrap());
    f.wait_for(&mut daemon, "arc-daemon ready.");

    journey::eventually("controlled critical Meter sample", || {
        snapshot(&f).is_some_and(|s| {
            s.host.memory_pressure.reading.value() == Some(&MemoryPressure::Critical)
        })
    });
    journey::eventually("critical pressure audit", || {
        audit_rows(&f, "resource.pressure")
            .iter()
            .any(|row| row.3 == "memory")
    });
    let memory_rows = || {
        audit_rows(&f, "resource.pressure")
            .into_iter()
            .filter(|row| row.3 == "memory")
            .collect::<Vec<_>>()
    };
    let initial = memory_rows();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].1, "WARN");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&initial[0].4).unwrap(),
        serde_json::json!({"resource":"memory","level":"critical","source":"meter"})
    );
    let sequence = snapshot(&f).unwrap().sequence;
    journey::eventually("another critical Meter sample", || {
        snapshot(&f).is_some_and(|s| s.sequence > sequence)
    });
    assert_eq!(
        memory_rows(),
        initial,
        "one event per unchanged pressure level"
    );

    fs::write(&control, "Normal").unwrap();
    let mut normal_sequence = None;
    journey::eventually("two controlled normal observations", || {
        let Some(s) = snapshot(&f) else {
            return false;
        };
        if s.host.memory_pressure.reading.value() != Some(&MemoryPressure::Normal) {
            return false;
        }
        let first = *normal_sequence.get_or_insert(s.sequence);
        s.sequence > first
    });
    fs::write(&control, "Warning").unwrap();
    journey::eventually("warning pressure audit", || memory_rows().len() == 2);
    let later = memory_rows();
    assert_eq!(&later[..1], &initial);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&later[1].4).unwrap()["level"],
        "warning"
    );

    fixture::stop(&f, daemon);
    let mut restart = f.isolated_command("");
    restart.env("ARC_PRESSURE_CONTROL", &control);
    let mut daemon = runtime::OwnedChild::new(restart.spawn().unwrap());
    f.wait_for(&mut daemon, "arc-daemon ready.");
    assert_eq!(&memory_rows()[..2], &later);
    fixture::stop(&f, daemon);
}
