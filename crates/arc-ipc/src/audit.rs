//! Bounded observations from an installed local adapter; no raw session ID.
use crate::jobs::usage::{SessionKey, Vendor};
use serde::{Deserialize, Serialize};

pub const OPERATION_ADAPTER_OBSERVATION: &str = "adapter.observe.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionEvent {
    Opened,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnhealthyReason {
    MissingSessionIdentity,
    InvalidSessionEvent,
    SessionDigestUnavailable,
}

/// A validated, finite observation. The hook computes `session_key` locally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AdapterObservation {
    Detected {
        vendor: Vendor,
    },
    Unhealthy {
        vendor: Vendor,
        reason: UnhealthyReason,
    },
    Session {
        vendor: Vendor,
        event: SessionEvent,
        session_key: SessionKey,
    },
}

pub fn decode(payload: &serde_json::Value) -> Result<AdapterObservation, &'static str> {
    crate::jobs::decode_payload(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn session_observation_requires_a_digest_and_rejects_extra_fields() {
        let payload = json!({"kind":"session", "vendor":"claude-code", "event":"opened",
            "session_key":"a".repeat(64)});
        let decoded = decode(&payload).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), payload);
        for invalid in [
            json!({"kind":"session", "vendor":"claude-code", "event":"opened", "session_key":"raw session"}),
            json!({"kind":"session", "vendor":"claude-code", "event":"opened", "session_key":"a".repeat(64), "command":"secret"}),
            json!({"kind":"unhealthy", "vendor":"claude-code", "reason":"arbitrary text"}),
        ] {
            assert!(decode(&invalid).is_err());
        }
    }
}
