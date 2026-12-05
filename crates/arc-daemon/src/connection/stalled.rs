//! NFR-027 item 2 (Phase 4 traffic-polish contract; Lane C): every reply
//! write that reached its write limit (`RuntimeLimits::write_timeout`) on a
//! client that stopped reading. The caller then closes the connection;
//! nothing waits on it any longer, and no admission waits on it.
//!
//! This path only counts the close in `write_timeouts`: it never touches
//! the database writer. `db_worker::audit::StalledAuditor`, on the
//! resource-audit task, appends one `ipc.connection.closed` audit row
//! (reason `stalled_connection_closed`, no peer identity) per counted close
//! through the reserved maintenance position.
use crate::runtime_metrics::{Counter, RuntimeMetrics};
use std::sync::Arc;

pub(crate) fn closed(metrics: &Arc<RuntimeMetrics>) {
    metrics.increment(Counter::WriteTimeouts);
}
