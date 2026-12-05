//! Controlled Meter data through the resident supervisor and its audit writer.
use super::audit_rows;
use crate::{fixture, journey, native_exec, runtime, support};
use arc_core::meter::{MemoryPressure, SamplingMode};
use std::{
    fs,
    io::Write,
    os::unix::net::UnixListener,
    path::PathBuf,
    process::Stdio,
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
    journey::eventually("first controlled normal observation", || {
        normal_sequence = snapshot(&f)
            .filter(|s| s.host.memory_pressure.reading.value() == Some(&MemoryPressure::Normal))
            .map(|s| s.sequence);
        normal_sequence.is_some()
    });
    let normal_sequence = normal_sequence.unwrap();

    // Hold a managed build at its execution barrier through the remaining
    // observations so the fixture uses its one-second active Meter cadence.
    let sandbox = journey::Sandbox::provisioned(&f);
    sandbox.stub("cargo");
    let project = sandbox.project("pressure-project");
    let barrier = f.root.join("held-build");
    let listener = UnixListener::bind(&barrier).unwrap();
    let mut holder = fixture::cargo(&f, &sandbox, &project, "build", &f.root.join("starts"));
    holder
        .env("ARC_FIXTURE_CONTROL", &barrier)
        .stderr(Stdio::null());
    let mut holder = runtime::child_watchdog::Owned::spawn(&mut holder).unwrap();
    let (mut release, _) = native_exec::accept(&listener);

    journey::eventually(
        "second controlled normal observation on active cadence",
        || {
            snapshot(&f).is_some_and(|s| {
                s.sequence > normal_sequence
                    && s.host.memory_pressure.reading.value() == Some(&MemoryPressure::Normal)
                    && s.cadence.mode == SamplingMode::Active
            })
        },
    );
    fs::write(&control, "Warning").unwrap();
    journey::eventually("warning pressure audit", || memory_rows().len() == 2);
    let later = memory_rows();
    assert_eq!(&later[..1], &initial);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&later[1].4).unwrap()["level"],
        "warning"
    );

    release.write_all(b"x").unwrap();
    assert!(holder.wait("pressure audit held build").unwrap().success());
    fixture::stop(&f, daemon);
    let mut restart = f.isolated_command("");
    restart.env("ARC_PRESSURE_CONTROL", &control);
    let mut daemon = runtime::OwnedChild::new(restart.spawn().unwrap());
    f.wait_for(&mut daemon, "arc-daemon ready.");
    assert_eq!(&memory_rows()[..2], &later);
    fixture::stop(&f, daemon);
}
