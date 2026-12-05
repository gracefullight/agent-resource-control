//! Lane C: the role this `arcctl` process declares on each daemon
//! connection (`client.identity.v1`, R-016 item 3).
//!
//! `hooks run <vendor>` is that vendor's adapter and `hook-exec` with
//! `--arc-vendor` is its hook-exec route; every other command is the trusted
//! CLI. A `hook-exec` run without `--arc-vendor` (an older install) stays
//! undeclared, which the daemon treats as the trusted CLI. Only a narrowed
//! role is declared: the trusted CLI sends no declaration, so its bytes are
//! today's. The shared connect path (`arc_ipc::client::identity`) sends a
//! narrowed role only to a daemon advertising `client.identity.v1`.
use crate::{hooks, Command};
use arc_ipc::{client::identity::ClientRole, plugins::VendorId};

/// The role of one parsed command.
pub(crate) fn of(command: &Command) -> ClientRole {
    match command {
        Command::Hooks {
            command: hooks::HooksCommand::Run { vendor, .. },
        } => ClientRole::Adapter {
            vendor: vendor.id(),
        },
        Command::HookExec {
            vendor: Some(vendor),
            ..
        } => serde_json::from_value::<VendorId>(serde_json::Value::String(vendor.clone()))
            .map_or(ClientRole::Cli, |vendor| ClientRole::HookExec { vendor }),
        _ => ClientRole::Cli,
    }
}

/// Make a narrowed `role` this process's declared role for every later
/// authenticated connection; the trusted CLI declares nothing.
pub(crate) fn declare(role: ClientRole) {
    if role.vendor().is_some() {
        arc_ipc::client::identity::set_process_role(role);
    }
}
