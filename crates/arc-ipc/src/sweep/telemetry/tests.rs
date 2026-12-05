use super::*;
use serde_json::json;

fn install() -> InstallId {
    InstallId::parse(&"a1".repeat(16)).unwrap()
}

#[test]
fn every_event_of_the_set_round_trips_with_only_typed_properties() {
    let events = [
        TelemetryEvent::app_started("0.1.0").unwrap(),
        TelemetryEvent::SwitchChanged(SwitchChanged {
            key: GovernorSwitchKey::TelemetryEnabled,
            enabled: true,
        }),
        TelemetryEvent::sweep_completed(SweepKind::Docker, 3, 2_500_000_000),
        TelemetryEvent::SweepUnavailable(SweepUnavailable {
            kind: SweepKind::Docker,
            code: UnavailableReason::RemoteContext,
        }),
    ];
    let names: Vec<_> = events.iter().map(TelemetryEvent::name).collect();
    assert_eq!(names, EVENTS);
    for event in &events {
        assert_eq!(
            TelemetryEvent::decode(event.name(), &event.props()),
            Some(event.clone())
        );
    }
    assert_eq!(events[2].props()["reclaimed"], "1-10GB");
    assert_eq!(
        events[0].props(),
        json!({"daemon_version": "0.1.0", "os": json!(OsKind::current()), "arch": json!(Arch::current())})
    );
}

#[test]
fn forbidden_values_and_unknown_names_cannot_be_represented() {
    // Free text where a version, a range, an enum or a count belongs.
    for (name, props) in [
        (
            "app_started",
            json!({"daemon_version": "/Users/alex/repo", "os": "macos", "arch": "aarch64"}),
        ),
        (
            "app_started",
            json!({"daemon_version": "0.1.0", "os": "alex-mbp", "arch": "aarch64"}),
        ),
        (
            "app_started",
            json!({"daemon_version": "0.1.0", "os": "macos", "arch": "aarch64", "user": "alex"}),
        ),
        (
            "switch_changed",
            json!({"key": "HOME=/Users/alex", "enabled": true}),
        ),
        (
            "switch_changed",
            json!({"key": "telemetry.enabled", "enabled": true, "argv": ["rm", "-rf"]}),
        ),
        (
            "sweep_completed",
            json!({"kind": "project", "count": 1, "reclaimed": "123456789"}),
        ),
        (
            "sweep_completed",
            json!({"kind": "project", "count": 1, "reclaimed": "<100MB", "path": "/tmp/x"}),
        ),
        (
            "sweep_completed",
            json!({"kind": "my-secret-project", "count": 1, "reclaimed": "<100MB"}),
        ),
        (
            "sweep_completed",
            json!({"kind": "docker", "count": -1, "reclaimed": "<100MB"}),
        ),
        (
            "sweep_unavailable",
            json!({"kind": "docker", "code": "pid 4242"}),
        ),
        (
            "sweep_unavailable",
            json!({"kind": "docker", "code": "not_found", "ip": "10.0.0.1"}),
        ),
        ("chat_message", json!({})),
        (
            "app_started ",
            json!({"daemon_version": "0.1.0", "os": "macos", "arch": "aarch64"}),
        ),
    ] {
        assert_eq!(TelemetryEvent::decode(name, &props), None, "{name} {props}");
    }
    for bad in ["", "1.", "a.b", "1.2.3.4.5", "123456.1", "0.1.0-alex"] {
        assert!(Version::parse(bad).is_none(), "{bad}");
    }
    assert!(InstallId::parse(&"A1".repeat(16)).is_none());
    assert!(InstallId::parse("alex").is_none());
    assert!(TelemetryEvent::app_started("dev build").is_none());
}

#[test]
fn the_wire_envelope_carries_only_the_install_id_versions_and_os_type() {
    let event = TelemetryEvent::app_started("1.2.3").unwrap();
    let app = Version::parse("1.2.3").unwrap();
    let wire = WireEvent::new(&event, 1_764_324_000_123, &install(), &app);
    let body = serde_json::to_vec(&[&wire]).unwrap();
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value[0]["timestamp"], "2025-11-28T10:00:00.123Z");
    assert_eq!(value[0]["sessionId"], "a1".repeat(16));
    assert_eq!(value[0]["eventName"], "app_started");
    let system = &value[0]["systemProps"];
    for empty in ["locale", "osVersion", "appBuildNumber", "deviceModel"] {
        assert_eq!(system[empty], "", "{empty}");
    }
    assert_eq!(system["appVersion"], "1.2.3");
    assert_eq!(system["sdkVersion"], "arc-daemon@1.2.3");
    assert_eq!(system["osName"], OsKind::current().display());
    assert_eq!(decode_batch(&body).unwrap(), vec![(wire.clone(), event)]);
    // Any extra or non-empty identifying field is refused.
    let mut forged = value.clone();
    forged[0]["systemProps"]["locale"] = json!("en-US");
    assert!(decode_batch(&serde_json::to_vec(&forged).unwrap()).is_err());
    let mut forged = value.clone();
    forged[0]["ip"] = json!("127.0.0.1");
    assert!(decode_batch(&serde_json::to_vec(&forged).unwrap()).is_err());
    let mut forged = value;
    forged[0]["eventName"] = json!("command_line");
    assert!(decode_batch(&serde_json::to_vec(&forged).unwrap()).is_err());
    assert!(decode_batch(b"[]").is_err());
}

#[test]
fn timestamps_and_ranges_are_fixed() {
    assert_eq!(
        Timestamp::from_unix_ms(0).as_str(),
        "1970-01-01T00:00:00.000Z"
    );
    assert_eq!(
        Timestamp::from_unix_ms(951_782_400_000).as_str(),
        "2000-02-29T00:00:00.000Z"
    );
    assert!(Timestamp::parse("2026-11-28 10:00:00.000Z").is_none());
    for (bytes, range) in [
        (0, SizeRange::Under100Mb),
        (100_000_000, SizeRange::Under1Gb),
        (9_999_999_999, SizeRange::Under10Gb),
        (10_000_000_000, SizeRange::Over10Gb),
    ] {
        assert_eq!(SizeRange::of(bytes), range);
        assert_eq!(json!(range), json!(range.as_str()));
        assert!(SIZE_RANGES.contains(&range.as_str()));
    }
}

#[test]
fn the_status_carries_delivery_diagnostics_only_when_the_daemon_reports_them() {
    let plain = json!({"enabled": true, "endpoint_configured": false, "queued_events": 2});
    let status = decode_status(&plain).unwrap();
    assert_eq!(status.diagnostics, None);
    assert_eq!(serde_json::to_value(&status).unwrap(), plain);
    let counted = json!({
        "enabled": false, "endpoint_configured": true, "queued_events": 0,
        "diagnostics": {"attempts": 4, "connects": 2, "sent_events": 3, "cancelled": 1},
    });
    let status = decode_status(&counted).unwrap();
    assert_eq!(status.diagnostics.unwrap().cancelled, 1);
    assert_eq!(serde_json::to_value(&status).unwrap(), counted);
    let mut forged = counted;
    forged["diagnostics"]["path"] = json!("/tmp/x");
    assert!(decode_status(&forged).is_err());
}
