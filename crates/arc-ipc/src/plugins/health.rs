//! `arcctl plugins health --json` (VND-012) and the override warning that
//! `plugins list` and `health` share (VND-015 item 1).
//!
//! Health covers each switchable vendor (`switch::SWITCHABLE`)
//! in one scope: the user's HOME, or `--project <dir>`. It runs only the
//! entries ARC's own identity or marker recognises, exactly as the vendor's
//! settings file records them, with a contract-derived PreToolUse probe for
//! an offline `cargo build` stub; it never runs or prints another entry.
//! The report is printed by the CLI; no daemon operation serves it.
use super::{descriptor::text, VendorId};
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
/// Largest reason, fix or settings-file text, in bytes.
pub const MAX_HEALTH_TEXT_BYTES: usize = 512;

/// The scope one health run inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum HealthScope {
    User,
    Workspace,
}

/// The step a failing probe stopped at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum HealthStep {
    /// The recorded hook command could not be started or did not answer.
    HookCommand,
    /// The hook answered without the managed rewrite.
    ExecutePath,
    /// The daemon is not running or refused the probe; health starts none.
    Daemon,
    /// The returned command ran, but the daemon did not record exactly one
    /// job or the stub did not run exactly once.
    ObservePath,
}

/// One vendor's result. `off` is a vendor whose switch is OFF: its hook
/// passes through by design, so the execute path is not probed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum HealthState {
    Pass,
    Fail {
        failed_step: HealthStep,
        reason: String,
        /// The exact next action, e.g. an `arcctl hooks install` command.
        fix: String,
    },
    NotInstalled,
    Off,
}

/// Another PreToolUse entry for the same tool, placed after ARC's entry,
/// whose documented vendor semantics let it replace ARC's updated input.
/// Positions are 1-based within that event's list as the settings file
/// orders it; the other entry's content is never reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct OverrideWarning {
    pub vendor: VendorId,
    pub settings_file: String,
    pub arc_position: u32,
    pub overriding_position: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct VendorHealth {
    pub vendor: VendorId,
    pub health: HealthState,
    /// The job the probe recorded, labelled as a health probe; absent when
    /// no probe job was recorded.
    #[serde(deserialize_with = "crate::jobs::required_option")]
    pub probe_job_id: Option<String>,
    pub override_warnings: Vec<OverrideWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct HealthReport {
    #[cfg_attr(test, ts(type = "1"))]
    pub schema_version: u32,
    pub scope: HealthScope,
    /// Exactly one entry per switchable vendor, in `switch::SWITCHABLE` order.
    pub vendors: Vec<VendorHealth>,
}

fn health_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_HEALTH_TEXT_BYTES
        && value.chars().all(|c| !c.is_control())
}

impl OverrideWarning {
    pub fn is_valid(&self) -> bool {
        super::switch::is_switchable(self.vendor)
            && health_text(&self.settings_file)
            && self.settings_file.starts_with('/')
            && self.arc_position >= 1
            && self.overriding_position > self.arc_position
    }
}

impl VendorHealth {
    pub fn is_valid(&self) -> bool {
        let state = match &self.health {
            HealthState::Fail { reason, fix, .. } => health_text(reason) && health_text(fix),
            _ => true,
        };
        state
            && self.probe_job_id.as_deref().is_none_or(text)
            && self
                .override_warnings
                .iter()
                .all(|w| w.vendor == self.vendor && w.is_valid())
    }
}

impl HealthReport {
    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.vendors.len() == super::switch::SWITCHABLE.len()
            && self
                .vendors
                .iter()
                .zip(super::switch::SWITCHABLE)
                .all(|(v, id)| v.vendor == id && v.is_valid())
    }
}
