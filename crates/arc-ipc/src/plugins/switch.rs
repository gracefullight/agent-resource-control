//! The per-vendor switch `plugins.switch.v1` (VND-007, VND-014; ADR-004).
//!
//! One durable switch per registered vendor adapter (all eleven
//! [`VendorId::ALL`], phase-2-vendor-adapters), ON by default, kept in the daemon's `policy_states` table under
//! [`storage_key`]. `plugins.switch.v1.get` is the bounded read-only request
//! the installed hook makes; `plugins.switch.v1.set` is the only mutation,
//! used by `arcctl plugins enable|disable` and the registered desktop bridge.
//! A peer that does not hold [`ADVERTISEMENT`] never sends either operation,
//! and a hook that cannot read the switch keeps today's fail-open behaviour.
use super::VendorId;
use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "plugins.switch.v1";
pub const OPERATION_GET: &str = "plugins.switch.v1.get";
pub const OPERATION_SET: &str = "plugins.switch.v1.set";
/// Held beside the socket for the daemon lifetime, like `plugins.catalogue.v1`.
pub const ADVERTISEMENT: &str = ".plugins-switch-v1";
/// The read could not be answered (e.g. the database was busy). The hook
/// treats it as unreachable and fails open.
pub const ERROR_UNAVAILABLE: &str = "PLUGINS_SWITCH_UNAVAILABLE";
/// A set whose commit is not known; read the switch before retrying.
pub const ERROR_WRITE_UNCERTAIN: &str = "PLUGINS_SWITCH_WRITE_UNCERTAIN";
/// The vendor has no ARC adapter, so it has no switch.
pub const ERROR_NO_ADAPTER: &str = "PLUGINS_SWITCH_NO_ADAPTER";
/// Upper bound of the hook's whole switch read, connect included; the same
/// bound as the existing session observation.
pub const HOOK_READ_BUDGET_MS: u64 = 250;
/// Largest accepted request payload, in bytes.
pub const MAX_REQUEST_BYTES: usize = 256;
/// Largest accepted reply payload, in bytes.
pub const MAX_REPLY_BYTES: usize = 1024;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// The vendors with a switch: every vendor in the arc-cli adapter registry,
/// in catalogue order. A vendor whose adapter is not yet supported still has
/// a switch; its hook passes events through either way.
pub const SWITCHABLE: [VendorId; 11] = VendorId::ALL;

pub fn is_switchable(vendor: VendorId) -> bool {
    SWITCHABLE.contains(&vendor)
}

/// The `policy_states.key` of a vendor's switch. A missing row is ON at
/// revision 0; no migration is needed (the key column has no CHECK).
pub fn storage_key(vendor: VendorId) -> String {
    format!("plugins.{}.enabled", vendor.as_str())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct GetPluginSwitchRequest {
    pub vendor: VendorId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SetPluginSwitchRequest {
    pub vendor: VendorId,
    pub enabled: bool,
}

/// The committed switch. `updated_at_ms` is absent only for the default
/// ON / revision-0 state, never a guessed OFF.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PluginSwitchState {
    pub vendor: VendorId,
    pub enabled: bool,
    #[cfg_attr(test, ts(type = "number"))]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub updated_at_ms: Option<u64>,
}

impl PluginSwitchState {
    /// The state of a vendor with no stored row.
    pub fn default_on(vendor: VendorId) -> Self {
        Self {
            vendor,
            enabled: true,
            revision: 0,
            updated_at_ms: None,
        }
    }
    pub fn is_valid(&self) -> bool {
        is_switchable(self.vendor)
            && self.revision <= MAX_SAFE_INTEGER
            && match self.updated_at_ms {
                Some(at) => at <= MAX_SAFE_INTEGER,
                None => self.enabled && self.revision == 0,
            }
    }
}

/// The committed outcome of one set: the values before and after, whether
/// it changed anything, and the resulting switch. One `policy.changed`
/// audit row records `before` and `after` for each change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PluginSwitchMutation {
    pub vendor: VendorId,
    pub before: bool,
    pub after: bool,
    pub changed: bool,
    pub switch: PluginSwitchState,
}

impl PluginSwitchMutation {
    pub fn is_valid_for(&self, request: &SetPluginSwitchRequest) -> bool {
        self.vendor == request.vendor
            && self.switch.vendor == request.vendor
            && self.switch.is_valid()
            && self.after == request.enabled
            && self.switch.enabled == self.after
            && self.changed == (self.before != self.after)
    }
}

fn bounded<T: serde::de::DeserializeOwned>(
    value: &serde_json::Value,
    limit: usize,
) -> Result<T, &'static str> {
    if !value.is_object() || serde_json::to_vec(value).map_or(true, |b| b.len() > limit) {
        return Err(crate::ERROR_INVALID_REQUEST);
    }
    T::deserialize(value).map_err(|_| crate::ERROR_INVALID_REQUEST)
}

fn switchable(vendor: VendorId) -> Result<(), &'static str> {
    is_switchable(vendor).then_some(()).ok_or(ERROR_NO_ADAPTER)
}

pub fn decode_get(value: &serde_json::Value) -> Result<GetPluginSwitchRequest, &'static str> {
    let request: GetPluginSwitchRequest = bounded(value, MAX_REQUEST_BYTES)?;
    switchable(request.vendor).map(|()| request)
}

pub fn decode_set(value: &serde_json::Value) -> Result<SetPluginSwitchRequest, &'static str> {
    let request: SetPluginSwitchRequest = bounded(value, MAX_REQUEST_BYTES)?;
    switchable(request.vendor).map(|()| request)
}

/// Validate an untrusted read reply for the vendor that was asked about.
pub fn decode_state(
    value: &serde_json::Value,
    query: &GetPluginSwitchRequest,
) -> Result<PluginSwitchState, &'static str> {
    let state: PluginSwitchState = bounded(value, MAX_REPLY_BYTES)?;
    (state.vendor == query.vendor && state.is_valid())
        .then_some(state)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

/// Validate an untrusted set reply against the request that produced it.
pub fn decode_mutation(
    value: &serde_json::Value,
    request: &SetPluginSwitchRequest,
) -> Result<PluginSwitchMutation, &'static str> {
    let mutation: PluginSwitchMutation = bounded(value, MAX_REPLY_BYTES)?;
    mutation
        .is_valid_for(request)
        .then_some(mutation)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_registered_vendor_has_a_switch_and_its_key_is_per_vendor() {
        assert_eq!(SWITCHABLE, VendorId::ALL);
        for vendor in SWITCHABLE {
            assert_eq!(
                storage_key(vendor),
                format!("plugins.{}.enabled", vendor.as_str())
            );
        }
        assert_eq!(storage_key(VendorId::Cursor), "plugins.cursor.enabled");
        for vendor in VendorId::ALL {
            let request = json!({"vendor": vendor, "enabled": false});
            let expected = if is_switchable(vendor) {
                Ok(SetPluginSwitchRequest {
                    vendor,
                    enabled: false,
                })
            } else {
                Err(ERROR_NO_ADAPTER)
            };
            assert_eq!(decode_set(&request), expected, "{vendor:?}");
            assert_eq!(
                decode_get(&json!({"vendor": vendor})).is_ok(),
                is_switchable(vendor)
            );
        }
        for invalid in [
            json!({"vendor": "cursor"}),
            json!({"vendor": "cursor", "enabled": "no"}),
            json!({"vendor": "cursor", "enabled": true, "extra": 1}),
            json!({"vendor": "claude", "enabled": true}),
            json!([]),
        ] {
            assert_eq!(
                decode_set(&invalid),
                Err(crate::ERROR_INVALID_REQUEST),
                "{invalid}"
            );
        }
    }

    #[test]
    fn replies_are_bound_to_the_request_and_never_guess_off() {
        let query = GetPluginSwitchRequest {
            vendor: VendorId::Codex,
        };
        let on = PluginSwitchState::default_on(VendorId::Codex);
        assert_eq!(decode_state(&json!(on), &query), Ok(on.clone()));
        let wrong_vendor = PluginSwitchState::default_on(VendorId::Cursor);
        assert!(decode_state(&json!(wrong_vendor), &query).is_err());
        let guessed_off = PluginSwitchState {
            enabled: false,
            ..on.clone()
        };
        assert!(decode_state(&json!(guessed_off), &query).is_err());
        let set = SetPluginSwitchRequest {
            vendor: VendorId::Codex,
            enabled: false,
        };
        let mutation = PluginSwitchMutation {
            vendor: VendorId::Codex,
            before: true,
            after: false,
            changed: true,
            switch: PluginSwitchState {
                vendor: VendorId::Codex,
                enabled: false,
                revision: 1,
                updated_at_ms: Some(5),
            },
        };
        assert_eq!(
            decode_mutation(&json!(mutation), &set),
            Ok(mutation.clone())
        );
        for broken in [
            PluginSwitchMutation {
                changed: false,
                ..mutation.clone()
            },
            PluginSwitchMutation {
                after: true,
                ..mutation.clone()
            },
            PluginSwitchMutation {
                vendor: VendorId::Cursor,
                ..mutation.clone()
            },
        ] {
            assert!(decode_mutation(&json!(broken), &set).is_err());
        }
    }
}
