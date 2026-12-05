//! Declared client identity `client.identity.v1` and the operations
//! capability (R-016 item 3; SRS §13.3 L1727, §13.4 L1750, §17.1 L2333).
//!
//! Lane C owns this module. A connection may declare its role once with
//! [`OPERATION_DECLARE`]; the role can only narrow the trusted default. The
//! identity is declared, not OS-attested: an undeclared or protocol-1 peer is
//! treated as a trusted CLI, so this does not defend against a same-user
//! process that never declares a role. Constants and decoding alone never
//! advertise or enable a daemon route.
use crate::{plugins::VendorId, Request, PROTOCOL_VERSION, STATUS_OK};
use serde::{Deserialize, Serialize};
use std::{io, os::unix::net::UnixStream, sync::OnceLock, time::Instant};

pub const CAPABILITY: &str = "client.identity.v1";
pub const OPERATION_DECLARE: &str = "client.identity.v1.declare";
/// Held beside the socket for the daemon lifetime once Lane C advertises it.
pub const ADVERTISEMENT: &str = ".client-identity-v1";
/// A declared adapter or hook-exec identity asked for an operation outside
/// its allowed-operations list, or an install trust review failed.
pub const ERROR_UNTRUSTED_ADAPTER: &str = "UNTRUSTED_ADAPTER";
/// A second declaration on one connection.
pub const ERROR_CLIENT_IDENTITY_ALREADY_DECLARED: &str = "CLIENT_IDENTITY_ALREADY_DECLARED";
/// The `audit_events` kind of a refusal (`arc_storage::audit::Class::SecurityDenied`).
pub const AUDIT_SECURITY_DENIED: &str = "security.denied";
/// Largest accepted declaration payload, in bytes.
pub const MAX_DECLARE_BYTES: usize = 256;

/// The finite destructive client-facing operations at this snapshot (SRS
/// §13.3 L1727 `daemon.pause`/`resume` are "trusted GUI/CLI" operations,
/// L1740 `policy.set_switch` and L1744 `plugins` disable are GUI/CLI ones;
/// the `gc` operations of L1741-L1742 do not exist yet). Every job,
/// traffic, `reaper.register.v1`, `adapter.observe.v1` and read operation
/// that hooks and hook-exec send stays allowed. Reaper termination travels
/// over the managed wrapper's private callback socket, never a client op.
pub const DESTRUCTIVE_OPERATIONS: [&str; 4] = [
    // crates/arc-ipc/src/plugins/switch.rs (OPERATION_SET)
    crate::plugins::switch::OPERATION_SET,
    // crates/arc-ipc/src/governor/wire.rs (OPERATION_SET_SWITCH)
    crate::governor::OPERATION_SET_SWITCH,
    // crates/arc-ipc/src/governor/wire.rs (OPERATION_PAUSE)
    crate::governor::OPERATION_PAUSE,
    // crates/arc-ipc/src/governor/wire.rs (OPERATION_RESUME)
    crate::governor::OPERATION_RESUME,
];

pub fn is_destructive(operation: &str) -> bool {
    DESTRUCTIVE_OPERATIONS.contains(&operation)
}

/// A connection's declared role. `cli` and `gui` are trusted; `adapter` and
/// `hook_exec` are narrowed to one vendor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientRole {
    Cli,
    Gui,
    Adapter { vendor: VendorId },
    HookExec { vendor: VendorId },
}

impl ClientRole {
    /// The vendor a narrowed role is bound to.
    pub fn vendor(self) -> Option<VendorId> {
        match self {
            Self::Cli | Self::Gui => None,
            Self::Adapter { vendor } | Self::HookExec { vendor } => Some(vendor),
        }
    }
}

/// `client.identity.v1.declare` payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclareRequest {
    pub role: ClientRole,
}

/// Decode one declaration payload within [`MAX_DECLARE_BYTES`].
pub fn decode_declare(payload: &serde_json::Value) -> Result<DeclareRequest, &'static str> {
    crate::policy::decode(payload, MAX_DECLARE_BYTES)
}

static PROCESS_ROLE: OnceLock<ClientRole> = OnceLock::new();

/// Record this process's role once; later calls are ignored.
pub fn set_process_role(role: ClientRole) {
    let _ = PROCESS_ROLE.set(role);
}

/// This process's role; an unset role is the trusted CLI default.
pub fn process_role() -> ClientRole {
    PROCESS_ROLE.get().copied().unwrap_or(ClientRole::Cli)
}

/// Called by the shared connect path after peer authentication and before
/// any request. A process with no declared role sends nothing. Otherwise the
/// role is declared once on this connection, but only to the daemon that
/// holds [`ADVERTISEMENT`] beside the connected socket and is the
/// authenticated peer; any other daemon, including every protocol-1 peer
/// without the advertisement, sees exactly today's bytes. A refused or
/// unanswered declaration fails this connection attempt, so a narrowed
/// process never continues with the trusted default.
pub(crate) fn on_connect(stream: &UnixStream, deadline: Instant) -> io::Result<()> {
    declare_on(stream, deadline, PROCESS_ROLE.get().copied())
}

fn declare_on(stream: &UnixStream, deadline: Instant, role: Option<ClientRole>) -> io::Result<()> {
    let Some(role) = role else { return Ok(()) };
    let address = stream.peer_addr()?;
    let Some(socket) = address.as_pathname() else {
        return Ok(());
    };
    let Some(holder) = super::advertisement::holder(socket, ADVERTISEMENT) else {
        return Ok(());
    };
    if super::peer::identity(stream)?.pid != holder {
        return Ok(());
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    let mut request = Request::new(
        format!("arc-client-identity-{}", std::process::id()),
        OPERATION_DECLARE,
    );
    request.payload = serde_json::to_value(DeclareRequest { role }).map_err(io::Error::other)?;
    stream.set_nonblocking(false)?;
    let exchanged = stream
        .set_read_timeout(Some(remaining))
        .and_then(|()| stream.set_write_timeout(Some(remaining)))
        .map_err(crate::IpcError::Io)
        .and_then(|()| crate::exchange(&mut &*stream, &request));
    let restored = stream
        .set_read_timeout(None)
        .and_then(|()| stream.set_write_timeout(None))
        .and_then(|()| stream.set_nonblocking(true));
    let response = exchanged.map_err(|error| io::Error::other(error.to_string()))?;
    restored?;
    if response.protocol_version == PROTOCOL_VERSION
        && response.request_id == request.request_id
        && response.status == STATUS_OK
        && response.error.is_none()
    {
        Ok(())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The R-016 item 3 scope: exactly four destructive operations; every
    /// operation the hook and hook-exec routes send stays outside the list.
    #[test]
    fn destructive_list_is_the_four_switch_and_governor_mutations() {
        assert_eq!(
            DESTRUCTIVE_OPERATIONS,
            [
                "plugins.switch.v1.set",
                "policy.set_switch",
                "daemon.pause",
                "daemon.resume"
            ]
        );
        for allowed in [
            crate::jobs::OPERATION_JOB_START,
            crate::jobs::OPERATION_JOB_COMPLETE,
            crate::reaper::OPERATION_REGISTER,
            crate::audit::OPERATION_ADAPTER_OBSERVATION,
            crate::plugins::switch::OPERATION_GET,
            crate::governor::OPERATION_LAUNCH,
            crate::policy::launch::OPERATION_TRAFFIC_LAUNCH,
            crate::traffic::OPERATION_TRAFFIC_JOB,
        ] {
            assert!(!is_destructive(allowed), "{allowed}");
        }
    }

    /// Without a role, or without the advertisement beside the socket (a
    /// protocol-1 daemon), nothing is sent: the peer's first frame is the
    /// caller's own request.
    #[test]
    fn no_role_or_no_advertisement_sends_no_declaration() {
        let root = std::path::PathBuf::from("/tmp").join(format!(
            "arc-identity-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(root.join("arc.sock")).unwrap();
        let adapter = ClientRole::Adapter {
            vendor: VendorId::Codex,
        };
        for role in [None, Some(adapter)] {
            let mut client = UnixStream::connect(root.join("arc.sock")).unwrap();
            let (mut server, _) = listener.accept().unwrap();
            let deadline = Instant::now() + std::time::Duration::from_secs(60);
            declare_on(&client, deadline, role).unwrap();
            crate::write_message(&mut client, &Request::new("own", "daemon.hello")).unwrap();
            let first: Request = crate::read_message(&mut server).unwrap();
            assert_eq!(first.operation, "daemon.hello", "{role:?}");
        }
        drop(listener);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The declared role's wire shape; unknown roles, a narrowed role without
    /// its vendor and unknown fields of a narrowed role are refused.
    #[test]
    fn roles_round_trip_and_reject_unknown_shapes() {
        for (role, wire) in [
            (ClientRole::Cli, json!({"role":"cli"})),
            (ClientRole::Gui, json!({"role":"gui"})),
            (
                ClientRole::Adapter {
                    vendor: VendorId::Cursor,
                },
                json!({"role":"adapter","vendor":"cursor"}),
            ),
            (
                ClientRole::HookExec {
                    vendor: VendorId::ClaudeCode,
                },
                json!({"role":"hook_exec","vendor":"claude-code"}),
            ),
        ] {
            assert_eq!(serde_json::to_value(role).unwrap(), wire);
            assert_eq!(serde_json::from_value::<ClientRole>(wire).unwrap(), role);
        }
        for invalid in [
            json!({"role":"daemon"}),
            json!({"role":"adapter"}),
            json!({"role":"hook_exec","vendor":"cursor","pid":1}),
        ] {
            assert!(serde_json::from_value::<ClientRole>(invalid).is_err());
        }
        assert_eq!(ClientRole::Cli.vendor(), None);
    }
}
