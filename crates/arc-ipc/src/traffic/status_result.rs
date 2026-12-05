//! The Traffic status reply (split from `traffic.rs`; unchanged).
use super::{valid_queue, valid_resources, Outcome, Resources, MAX_TIMESTAMP};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "SCREAMING_SNAKE_CASE",
    deny_unknown_fields
)]
pub enum StatusResult {
    Queued {
        sequence: u64,
        queued_at_ms: u64,
    },
    Reserved {
        sequence: u64,
        queued_at_ms: u64,
        granted_at_ms: u64,
        #[serde(deserialize_with = "crate::jobs::object")]
        reservation: Resources,
    },
    Running {
        queue_wait_ms: u64,
    },
    Completed {
        queue_wait_ms: u64,
        outcome: Outcome,
    },
    Cancelled {},
    Abandoned {},
    /// A grant exists, but there is no verified evidence that a child started.
    /// Its reservation may still be active.
    Unconfirmed {},
    NotFound {},
}

impl StatusResult {
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Queued {
                sequence,
                queued_at_ms,
            } => valid_queue(*sequence, *queued_at_ms),
            Self::Reserved {
                sequence,
                queued_at_ms,
                granted_at_ms,
                reservation,
            } => {
                valid_queue(*sequence, *queued_at_ms)
                    && (*queued_at_ms..=MAX_TIMESTAMP).contains(granted_at_ms)
                    && valid_resources(*reservation)
            }
            Self::Running { queue_wait_ms } => *queue_wait_ms <= MAX_TIMESTAMP,
            Self::Completed {
                queue_wait_ms,
                outcome,
            } => *queue_wait_ms <= MAX_TIMESTAMP && outcome.is_valid(),
            Self::Cancelled {} | Self::Abandoned {} | Self::Unconfirmed {} | Self::NotFound {} => {
                true
            }
        }
    }
}
