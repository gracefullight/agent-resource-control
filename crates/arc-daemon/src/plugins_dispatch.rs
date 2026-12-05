//! `plugins.catalogue.v1.list` (VND-001, VND-004, AT-PLG-04; DEC-003).
//!
//! The one negotiated operation both `arcctl plugins list` and the desktop
//! bridge read. It needs no database: the bounded, offline assembly in
//! [`assembly`] runs on a blocking thread under one deadline, and a reply is
//! validated before it is written. The daemon reads only its own HOME and
//! PATH and the request's optional project root; it never writes vendor
//! configuration.
use super::policy_dispatch::Handler;
use crate::{limits::RuntimeLimits, runtime_metrics::RuntimeMetrics};
use arc_ipc::{plugins as wire, Request, Response, PROTOCOL_VERSION};
use std::{sync::Arc, time::Instant};
use tokio::net::UnixStream;

#[path = "plugins/mod.rs"]
pub(crate) mod assembly;

/// Lane C: the advertisement lock for `plugins.catalogue.info.v1`. This
/// daemon serves catalogue information (VND-011), so it holds the lock for
/// its lifetime beside the socket; a request that asks for the information
/// is refused only by a daemon that does not hold it.
pub(crate) fn info_advertisement() -> &'static [&'static str] {
    &[wire::info::ADVERTISEMENT]
}

pub(super) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    _limits: &RuntimeLimits,
    policy: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    if request.protocol_version != PROTOCOL_VERSION || request.operation != wire::OPERATION_LIST {
        return false;
    }
    let deadline = Instant::now() + assembly::DEADLINE;
    let response = match wire::decode_request(&request.payload) {
        Err(code) => Response::error(&request.request_id, code),
        Ok(query) if query.wants_info() && info_advertisement().is_empty() => {
            Response::error(&request.request_id, arc_ipc::ERROR_UNSUPPORTED_CAPABILITY)
        }
        Ok(query) => {
            let mut context = assembly::Context::from_environment(query.project_root.as_deref());
            context.include_info = query.wants_info();
            // Lane A: each vendor's switch, read before the blocking assembly.
            for vendor in wire::VendorId::ALL {
                let field =
                    super::plugins_switch_dispatch::enabled_field(policy, vendor, deadline).await;
                context.enabled.push(field);
            }
            let work = tokio::task::spawn_blocking(move || assembly::assemble(&context));
            match tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), work).await {
                Ok(Ok(report)) => {
                    let value = serde_json::json!(report);
                    if wire::decode_report(&value).is_ok() {
                        Response::ok(&request.request_id, value)
                    } else {
                        Response::error(&request.request_id, wire::ERROR_UNAVAILABLE)
                    }
                }
                _ => Response::error(&request.request_id, wire::ERROR_UNAVAILABLE),
            }
        }
    };
    let end = Instant::now() + assembly::WRITE_TIMEOUT;
    super::policy_dispatch::write(stream, &response, end, metrics).await;
    true
}
