//! Lane C: declared client identity and the operations capability (R-016
//! item 3; SRS §13.3 L1727-L1745, §13.4 L1750, §17.1 L2333).
//!
//! Every decoded request passes [`gate`] before any other dispatcher. It
//! answers `client.identity.v1.declare` and `plugins.install.v1.record`, and
//! asks [`check`] whether the connection's declared role may run the
//! operation. A connection declares its role at most once; the role can only
//! narrow the trusted default. `adapter` and `hook_exec` roles are refused
//! every [`identity::DESTRUCTIVE_OPERATIONS`] entry with `UNTRUSTED_ADAPTER`
//! and one `security.denied` audit row (payload: operation, caller class and
//! vendor); every other operation they send, including all job, traffic,
//! Reaper registration and observation operations, is unchanged.
//! Undeclared connections (every protocol-1 peer and the CLI and GUI, which
//! declare nothing) and declared `cli` and `gui` roles keep today's
//! behaviour. The identity is declared, not OS-attested: a same-user process
//! that never declares a role is a trusted CLI (contract D5).
//!
//! Since cycle `phase-2-packages-sdk` it also routes
//! `plugins.update.v1.refusal` (VND-016) to Lane C's
//! [`super::package_update_dispatch`], which appends its `security.denied`
//! row through [`append_security_denied`].
use super::{audit_handler, policy_dispatch, respond};
use crate::{limits::RuntimeLimits, runtime_metrics::RuntimeMetrics};
use arc_ipc::{
    client::identity::{self, ClientRole},
    plugins::{install_record, package_update},
    Request, Response, PROTOCOL_VERSION,
};
use arc_storage::audit::{Class, Event, Severity};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::net::UnixStream;

/// The longest a refusal waits for its audit row before replying.
const AUDIT_BUDGET: Duration = Duration::from_millis(500);

/// The decision for one operation from one connection.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Allow,
    /// A narrowed role asked for a destructive operation.
    Deny {
        operation: &'static str,
        role: ClientRole,
    },
}

/// Whether a connection with `role` (`None`: undeclared, a trusted CLI) may
/// run `operation`.
pub(crate) fn check(role: Option<ClientRole>, operation: &str) -> Verdict {
    let Some(role) = role.filter(|role| role.vendor().is_some()) else {
        return Verdict::Allow;
    };
    match identity::DESTRUCTIVE_OPERATIONS
        .iter()
        .find(|destructive| **destructive == operation)
    {
        Some(operation) => Verdict::Deny { operation, role },
        None => Verdict::Allow,
    }
}

/// `None` when the request is not handled here; `Some(written)` otherwise,
/// where `false` means the reply could not be written and the connection
/// closes.
pub(crate) async fn gate(
    stream: &UnixStream,
    request: &Request,
    role: &mut Option<ClientRole>,
    limits: &RuntimeLimits,
    policy: Option<&policy_dispatch::Handler>,
    audit: Option<&audit_handler::Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> Option<bool> {
    let response = if request.operation == identity::OPERATION_DECLARE {
        declare(request, role)
    } else if request.operation == install_record::OPERATION_RECORD {
        super::install_record_dispatch::response(stream, request, limits, policy).await
    } else if request.operation == package_update::OPERATION_REFUSAL {
        super::package_update_dispatch::response(stream, request, limits, audit).await
    } else {
        match check(*role, &request.operation) {
            Verdict::Allow => return None,
            Verdict::Deny { operation, role } => {
                denied(audit, operation, role, limits).await;
                Response::error(&request.request_id, identity::ERROR_UNTRUSTED_ADAPTER)
            }
        }
    };
    Some(respond(stream, &response, limits, metrics, false).await)
}

/// Record the connection's role once; a second declaration is refused and
/// leaves the first in place.
fn declare(request: &Request, role: &mut Option<ClientRole>) -> Response {
    if request.protocol_version != PROTOCOL_VERSION {
        return unsupported(request);
    }
    let declared = match identity::decode_declare(&request.payload) {
        Ok(declared) => declared,
        Err(code) => return Response::error(&request.request_id, code),
    };
    if role.is_some() {
        return Response::error(
            &request.request_id,
            identity::ERROR_CLIENT_IDENTITY_ALREADY_DECLARED,
        );
    }
    *role = Some(declared.role);
    Response::ok(&request.request_id, serde_json::json!(declared))
}

/// The caller class stored in a `security.denied` row.
fn caller_class(role: ClientRole) -> &'static str {
    match role {
        ClientRole::Cli => "cli",
        ClientRole::Gui => "gui",
        ClientRole::Adapter { .. } => "adapter",
        ClientRole::HookExec { .. } => "hook_exec",
    }
}

/// Append one `security.denied` row (SRS §19.1: operation, caller class)
/// within [`AUDIT_BUDGET`]; a stalled writer only loses the row, never the
/// refusal.
async fn denied(
    audit: Option<&audit_handler::Handler>,
    operation: &'static str,
    role: ClientRole,
    limits: &RuntimeLimits,
) {
    let vendor = role.vendor().map(|vendor| vendor.as_str());
    let payload = serde_json::json!({
        "operation": operation,
        "caller_class": caller_class(role),
        "vendor": vendor,
        "error": identity::ERROR_UNTRUSTED_ADAPTER,
    });
    append_security_denied(audit, vendor.map(str::to_owned), payload, limits).await;
}

/// Append one `security.denied` warning row with `payload` (already
/// redacted) within [`AUDIT_BUDGET`]; a stalled writer only loses the row.
pub(crate) async fn append_security_denied(
    audit: Option<&audit_handler::Handler>,
    entity_id: Option<String>,
    payload: serde_json::Value,
    limits: &RuntimeLimits,
) {
    let Some(audit) = audit else { return };
    let Some(created_at_ms) = arc_ipc::locality::now_ms() else {
        return;
    };
    let event = Event {
        class: Class::SecurityDenied,
        severity: Severity::Warn,
        entity_id,
        payload_redacted: Some(payload),
        created_at_ms,
    };
    let deadline = Instant::now() + limits.db_response_timeout.min(AUDIT_BUDGET);
    let _ = tokio::time::timeout_at(
        tokio::time::Instant::from_std(deadline),
        audit(event, deadline),
    )
    .await;
}

/// Today's reply to an operation this daemon does not serve, including the
/// version mismatch reply of a non-protocol-1 request.
pub(crate) fn unsupported(request: &Request) -> Response {
    arc_ipc::dispatch(request, || {
        unreachable!("identity and install operations never use the database")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::plugins::VendorId;

    /// Only a narrowed role is refused, and only the four destructive
    /// operations; every hook and hook-exec operation stays allowed.
    #[test]
    fn narrowed_roles_are_refused_exactly_the_destructive_operations() {
        let narrowed = [
            ClientRole::Adapter {
                vendor: VendorId::Cursor,
            },
            ClientRole::HookExec {
                vendor: VendorId::Codex,
            },
        ];
        for operation in identity::DESTRUCTIVE_OPERATIONS {
            for role in [None, Some(ClientRole::Cli), Some(ClientRole::Gui)] {
                assert_eq!(check(role, operation), Verdict::Allow, "{operation}");
            }
            for role in narrowed {
                assert_eq!(
                    check(Some(role), operation),
                    Verdict::Deny { operation, role }
                );
            }
        }
        for operation in [
            arc_ipc::jobs::OPERATION_JOB_START,
            arc_ipc::reaper::OPERATION_REGISTER,
            arc_ipc::audit::OPERATION_ADAPTER_OBSERVATION,
            arc_ipc::plugins::switch::OPERATION_GET,
            arc_ipc::governor::OPERATION_GET_SWITCH,
            identity::OPERATION_DECLARE,
            install_record::OPERATION_RECORD,
            package_update::OPERATION_REFUSAL,
        ] {
            for role in narrowed {
                assert_eq!(check(Some(role), operation), Verdict::Allow, "{operation}");
            }
        }
        assert_eq!(caller_class(narrowed[1]), "hook_exec");
    }

    /// One declaration per connection: a second, even of the same role, is
    /// refused and the first stays; a non-protocol-1 or malformed one
    /// records nothing.
    #[test]
    fn a_connection_declares_its_role_once() {
        let request = |role: serde_json::Value| {
            let mut request = Request::new("r", identity::OPERATION_DECLARE);
            request.payload = serde_json::json!({ "role": role });
            request
        };
        let adapter = serde_json::json!({"role": "adapter", "vendor": "cursor"});
        let mut role = None;
        let mut old = request(adapter.clone());
        old.protocol_version = 2;
        assert_eq!(
            declare(&old, &mut role).error.unwrap().code,
            arc_ipc::ERROR_PROTOCOL_INCOMPATIBLE
        );
        let malformed = request(serde_json::json!({"role": "daemon"}));
        assert_eq!(
            declare(&malformed, &mut role).error.unwrap().code,
            arc_ipc::ERROR_INVALID_REQUEST
        );
        assert_eq!(role, None);
        assert!(declare(&request(adapter.clone()), &mut role)
            .error
            .is_none());
        let first = Some(ClientRole::Adapter {
            vendor: VendorId::Cursor,
        });
        assert_eq!(role, first);
        for again in [adapter, serde_json::json!({"role": "cli"})] {
            assert_eq!(
                declare(&request(again), &mut role).error.unwrap().code,
                identity::ERROR_CLIENT_IDENTITY_ALREADY_DECLARED
            );
            assert_eq!(role, first);
        }
    }
}
