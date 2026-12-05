//! Lane C (VND-016): `plugins.update.v1.refusal`. Lane C owns this module in
//! wave 2 (contract `.arc-verify/phase-2-packages-sdk/contract.md`). One
//! refused `arcctl plugins update` is decoded
//! (`arc_ipc::plugins::package_update::decode_refusal`) and appended as one
//! `security.denied` row through
//! `operations_capability::append_security_denied`; the reply is
//! `{"recorded": true}`. The row's entity is the vendor id, and its payload
//! names the operation, the failed check, the scope, the subject path and
//! `UNTRUSTED_ADAPTER`. A daemon without an audit writer answers
//! `UNSUPPORTED_CAPABILITY`, so the CLI reports the refusal as unrecorded.
use super::audit_handler;
use crate::limits::RuntimeLimits;
use arc_ipc::{
    client::identity,
    plugins::package_update::{self as wire, RefusalResult, UpdateRefusal},
    Request, Response, PROTOCOL_VERSION,
};
use tokio::net::UnixStream;

/// The redacted `security.denied` payload of one refusal.
pub(crate) fn payload(refusal: &UpdateRefusal) -> serde_json::Value {
    serde_json::json!({
        "operation": wire::CAPABILITY,
        "vendor": refusal.vendor.as_str(),
        "scope": refusal.scope,
        "check": refusal.check.as_str(),
        "subject": refusal.subject,
        "error": identity::ERROR_UNTRUSTED_ADAPTER,
    })
}

/// The reply to one refusal request.
pub(crate) async fn response(
    _stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    audit: Option<&audit_handler::Handler>,
) -> Response {
    if request.protocol_version != PROTOCOL_VERSION {
        return super::operations_capability::unsupported(request);
    }
    let Some(audit) = audit else {
        return Response::error(&request.request_id, arc_ipc::ERROR_UNSUPPORTED_CAPABILITY);
    };
    let refusal = match wire::decode_refusal(&request.payload) {
        Ok(refusal) => refusal,
        Err(code) => return Response::error(&request.request_id, code),
    };
    super::operations_capability::append_security_denied(
        Some(audit),
        Some(refusal.vendor.as_str().to_owned()),
        payload(&refusal),
        limits,
    )
    .await;
    Response::ok(
        &request.request_id,
        serde_json::json!(RefusalResult { recorded: true }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::plugins::{install_record::InstallScope, package_update::UpdateCheck, VendorId};

    /// The payload carries the operation, vendor, scope, check, subject and
    /// error, and no package path.
    #[test]
    fn refusal_payload_names_the_check_and_subject() {
        let refusal = UpdateRefusal {
            vendor: VendorId::Codex,
            scope: InstallScope::User,
            package_path: "/fixture/update".into(),
            check: UpdateCheck::PathEscape,
            subject: "../escape".into(),
        };
        assert_eq!(
            payload(&refusal),
            serde_json::json!({
                "operation": "plugins.update.v1",
                "vendor": "codex",
                "scope": "user",
                "check": "path_escape",
                "subject": "../escape",
                "error": "UNTRUSTED_ADAPTER",
            })
        );
    }
}
