//! A refused update: the `UNTRUSTED_ADAPTER` message and the one
//! `plugins.update.v1.refusal` record the daemon stores as a
//! `security.denied` audit row. A dry run records nothing, as the install
//! trust review does; an unreachable daemon never turns a refusal into an
//! install.
use super::{Refused, UpdateRequest};
use crate::hooks::Scope;
use arc_ipc::{
    client::{Failure, Session},
    plugins::{
        install_record::InstallScope,
        package_update::{self as wire, RefusalResult, UpdateRefusal},
    },
    Request,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// One record exchange, connect included, never takes longer than this.
const BUDGET: Duration = Duration::from_secs(3);

/// The refusal record of `refused`.
pub(super) fn record(request: &UpdateRequest<'_>, refused: &Refused) -> UpdateRefusal {
    UpdateRefusal {
        vendor: request.vendor,
        scope: match request.scope {
            Scope::User => InstallScope::User,
            Scope::Workspace => InstallScope::Workspace,
        },
        package_path: request.package.display().to_string(),
        check: refused.check,
        subject: refused.subject.clone(),
    }
}

fn send(refusal: &UpdateRefusal) -> Result<(), Failure> {
    let socket = arc_core::socket_path().map_err(|_| Failure::Local)?;
    let deadline = Instant::now() + BUDGET;
    let mut session = Session::connect_until(&socket, deadline, &|| false, None)?;
    let mut request = Request::new(
        format!("arcctl-update-refusal-{}", std::process::id()),
        wire::OPERATION_REFUSAL,
    );
    request.payload = serde_json::to_value(refusal).map_err(|_| Failure::Local)?;
    let value = session.exchange(&request, &|| false)?;
    match serde_json::from_value::<RefusalResult>(value) {
        Ok(RefusalResult { recorded: true }) => Ok(()),
        _ => Err(Failure::InvalidReply),
    }
}

/// The line that says whether the refusal reached the audit log.
fn recorded_line(result: Result<(), Failure>) -> String {
    match result {
        Ok(()) => "The refusal was recorded by the ARC daemon as security.denied.".into(),
        Err(Failure::Unsupported | Failure::Protocol) => format!(
            "The refusal was not recorded: the running daemon does not offer {}.",
            wire::CAPABILITY
        ),
        Err(Failure::Unavailable | Failure::Local) => {
            "The refusal was not recorded: daemon unreachable.".into()
        }
        Err(failure) => format!("The refusal was not recorded ({failure:?})."),
    }
}

/// The message for `refused`, after recording it unless this is a dry run.
pub(super) fn refuse(request: &UpdateRequest<'_>, root: &Path, refused: &Refused) -> String {
    let recorded = if request.dry_run {
        "Dry run: the refusal was not recorded.".to_owned()
    } else {
        recorded_line(send(&record(request, refused)))
    };
    message(request, root, refused, &recorded)
}

pub(super) fn message(
    request: &UpdateRequest<'_>,
    root: &Path,
    refused: &Refused,
    recorded: &str,
) -> String {
    format!(
        "UNTRUSTED_ADAPTER: the package update review failed ({check}).\n{detail}\n{recorded}\n\
Installed version unchanged: the {name} package at {root} keeps its current bytes.\nNothing was written.",
        check = refused.check.as_str(),
        detail = refused.detail,
        name = request.vendor.display_name(),
        root = root.display(),
    )
}
