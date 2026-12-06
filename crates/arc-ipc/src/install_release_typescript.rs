//! Phase 5 seam (contract, frozen): the explicit test-only TypeScript export
//! of `power.state`, `daemon.capabilities` and `setup.status`, with the same
//! ts-rs/serde mechanism as `governor::typescript`.
use crate::{power, resource_control, setup};
use serde_json::json;
use std::{fs, path::PathBuf};
use ts_rs::{Config, TS};

fn generated() -> String {
    let cfg = Config::new();
    let mut out = String::from(
        "// Generated from Rust arc-ipc::{power, resource_control, setup} by ts-rs 12.0.1. Do not edit.\n\
         // biome-ignore-all format: Preserve reproducible ts-rs declarations.\n\
         // Timestamps are validated integers in 0..=9007199254740991.\n\
         // Regenerate: ARC_INSTALL_RELEASE_EXPORT=1 cargo test -p arc-ipc --lib install_release_typescript::regenerate -- --exact\n\n",
    );
    for (name, value) in [
        ("POWER_OPERATION", json!(power::OPERATION_POWER_STATE)),
        ("POWER_SCHEMA_VERSION", json!(power::SCHEMA_VERSION)),
        (
            "CAPABILITIES_OPERATION",
            json!(resource_control::OPERATION_CAPABILITIES),
        ),
        (
            "CAPABILITIES_SCHEMA_VERSION",
            json!(resource_control::SCHEMA_VERSION),
        ),
        ("SETUP_OPERATION", json!(setup::OPERATION_SETUP_STATUS)),
        ("SETUP_SCHEMA_VERSION", json!(setup::SCHEMA_VERSION)),
        ("SETUP_RECOVERY_COMMAND", json!(setup::RECOVERY_COMMAND)),
    ] {
        out.push_str(&format!("export const {name} = {value};\n"));
    }
    for declaration in [
        power::PowerSource::decl(&cfg),
        power::LowPowerMode::decl(&cfg),
        power::ThermalPressure::decl(&cfg),
        power::PowerReason::decl(&cfg),
        power::PowerState::decl(&cfg),
        resource_control::Platform::decl(&cfg),
        resource_control::CapabilityState::decl(&cfg),
        resource_control::ResourceControl::decl(&cfg),
        resource_control::DaemonCapabilities::decl(&cfg),
        setup::SetupMode::decl(&cfg),
        setup::ReducedCapability::decl(&cfg),
        setup::LeastPrivilegeReason::decl(&cfg),
        setup::SetupStatus::decl(&cfg),
    ] {
        out.push_str("export ");
        out.push_str(&declaration);
        out.push('\n');
    }
    out.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src/bridge/install-release.generated.ts")
}

#[test]
fn generated_types_are_current_without_writing() {
    assert_eq!(fs::read_to_string(path()).unwrap(), generated());
}

#[test]
fn regenerate() {
    if std::env::var_os("ARC_INSTALL_RELEASE_EXPORT").as_deref() == Some(std::ffi::OsStr::new("1"))
    {
        fs::write(path(), generated()).unwrap();
    }
    assert_eq!(fs::read_to_string(path()).unwrap(), generated());
}
