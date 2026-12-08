//! `arcctl switch get|set <key> [on|off]`: the Phase 3 sweep and
//! usage-statistics switches and the Phase 4 `learning.enabled`,
//! `traffic.adaptive`, `traffic.foreground_priority` and
//! `notifications.critical_pressure` and `diagnostics.local` switches and
//! the switch-catalogue keys (`GovernorSwitchKey::CATALOGUE`) on the existing `policy.set_switch` /
//! `policy.get_switch` route (SRS 15.5). A set is a compare-and-set on the
//! revision just read; a lost reply is reported, never retried blindly.
use arc_ipc::governor::{
    decode_get_switch, decode_mutation_result, decode_switch_read_result, GetGovernorSwitchRequest,
    GovernorConflictReason, GovernorMutationResult, GovernorRejectionReason, GovernorSwitchKey,
    GovernorSwitchReadResult, SetGovernorSwitchRequest, OPERATION_GET_SWITCH, OPERATION_SET_SWITCH,
};
use clap::{Subcommand, ValueEnum};
use serde_json::json;
use std::path::Path;

#[derive(Debug, Subcommand)]
pub(crate) enum SwitchCommand {
    /// Read one switch
    Get {
        #[arg(value_parser = parse_key)]
        key: GovernorSwitchKey,
        #[arg(long)]
        json: bool,
    },
    /// Turn one switch on or off
    Set {
        #[arg(value_parser = parse_key)]
        key: GovernorSwitchKey,
        #[arg(value_enum)]
        value: OnOff,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum OnOff {
    On,
    Off,
}

/// The sweep, usage-statistics, Phase 4 and switch-catalogue keys (SRS 15.5).
fn keys() -> impl Iterator<Item = GovernorSwitchKey> {
    GovernorSwitchKey::SWEEP
        .into_iter()
        .chain(GovernorSwitchKey::LEARNING)
        .chain([GovernorSwitchKey::ForegroundPriority])
        .chain(GovernorSwitchKey::NOTIFICATIONS)
        .chain(GovernorSwitchKey::DIAGNOSTICS)
        .chain(GovernorSwitchKey::CATALOGUE)
}

fn parse_key(value: &str) -> Result<GovernorSwitchKey, String> {
    keys().find(|key| key.as_str() == value).ok_or_else(|| {
        let keys: Vec<_> = keys().map(|key| key.as_str()).collect();
        format!("expected one of: {}", keys.join(", "))
    })
}

pub(crate) fn read(
    socket: &Path,
    key: GovernorSwitchKey,
) -> Result<GovernorSwitchReadResult, String> {
    let query = GetGovernorSwitchRequest {
        key,
        mutation_id: None,
    };
    decode_get_switch(&json!(query)).map_err(str::to_owned)?;
    let value = crate::sweep::exchange(
        socket,
        OPERATION_GET_SWITCH,
        json!(query),
        crate::sweep::READ,
    )?;
    decode_switch_read_result(&value, &query).map_err(|_| crate::IPC_ERROR.to_owned())
}

/// The daemon's refusal reason in plain words (AT-GUI-03 item 2): each
/// names the real cause, and only a cause a later attempt can clear asks
/// for one.
fn conflict_message(reason: GovernorConflictReason) -> &'static str {
    match reason {
        GovernorConflictReason::RevisionConflict => {
            "SWITCH_CONFLICT: REVISION_CONFLICT: the switch was changed elsewhere; nothing was changed. Read it and try again"
        }
        GovernorConflictReason::MutationIdConflict => {
            "SWITCH_CONFLICT: MUTATION_ID_CONFLICT: the request id was already used for another change; nothing was changed. Try again"
        }
    }
}

fn rejection_message(reason: GovernorRejectionReason) -> &'static str {
    match reason {
        GovernorRejectionReason::RevisionExhausted => {
            "SWITCH_REJECTED: REVISION_EXHAUSTED: ARC can no longer record changes to this switch; nothing was changed"
        }
        GovernorRejectionReason::ReceiptCapacity => {
            "SWITCH_REJECTED: RECEIPT_CAPACITY: too many recent changes; nothing was changed. Try again shortly"
        }
        GovernorRejectionReason::LoginItemRefused => {
            "SWITCH_REJECTED: LOGIN_ITEM_REFUSED: launchctl refused to change the login item; nothing was changed"
        }
        GovernorRejectionReason::LoginItemUnavailable => {
            "SWITCH_REJECTED: LOGIN_ITEM_UNAVAILABLE: launchctl could not be run or the login item is not installed; nothing was changed. Run arcctl setup status"
        }
    }
}

fn show(key: GovernorSwitchKey, enabled: bool, revision: u64) {
    println!(
        "{} {} · revision {revision}",
        key.as_str(),
        if enabled { "on" } else { "off" }
    );
}

pub(crate) fn run(socket: &Path, command: SwitchCommand) -> Result<(), String> {
    match command {
        SwitchCommand::Get { key, json } => {
            let result = read(socket, key)?;
            if json {
                println!("{}", json!(result.switch));
            } else {
                show(key, result.switch.enabled, result.switch.revision);
            }
            Ok(())
        }
        SwitchCommand::Set { key, value, json } => {
            let current = read(socket, key)?.switch;
            let nonce = arc_core::process_identity::random_job_id()
                .map_err(|_| "LOCAL_PREPARATION_FAILED".to_owned())?;
            let request = SetGovernorSwitchRequest {
                key,
                enabled: matches!(value, OnOff::On),
                expected_revision: current.revision,
                mutation_id: format!("{}-{nonce}", current.revision),
            };
            if !request.is_valid() {
                return Err(arc_ipc::ERROR_INVALID_REQUEST.into());
            }
            let value = crate::sweep::exchange(
                socket,
                OPERATION_SET_SWITCH,
                json!(request),
                crate::sweep::READ,
            )
            .map_err(|code| {
                format!(
                    "{code}: read the switch back with arcctl switch get {}",
                    key.as_str()
                )
            })?;
            let result = decode_mutation_result(&value, &request)
                .map_err(|_| crate::IPC_ERROR.to_owned())?;
            if json {
                println!("{value}");
                return Ok(());
            }
            match result {
                GovernorMutationResult::Committed { switch, .. } => {
                    show(key, switch.enabled, switch.revision);
                    Ok(())
                }
                GovernorMutationResult::Conflict { switch, reason, .. } => {
                    show(key, switch.enabled, switch.revision);
                    Err(conflict_message(reason).into())
                }
                GovernorMutationResult::Rejected { switch, reason, .. } => {
                    show(key, switch.enabled, switch.revision);
                    Err(rejection_message(reason).into())
                }
            }
        }
    }
}
