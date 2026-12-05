//! Lane A: `arcctl plugins enable|disable <vendor>` (VND-014; ADR-004).
//!
//! Sends the one mutation `plugins.switch.v1.set` to the daemon holding the
//! switch advertisement and prints the vendor's display name with the
//! before and after values. A daemon without the advertisement is never
//! sent the operation; the command then exits non-zero and changes nothing.
use arc_ipc::{
    client::advertisement,
    plugins::{
        switch::{self as wire, PluginSwitchMutation, SetPluginSwitchRequest},
        VendorId,
    },
    Request, PROTOCOL_VERSION, STATUS_OK,
};
use std::{os::unix::net::UnixStream, path::Path, process::ExitCode, time::Duration};

const UNSUPPORTED: &str = "PLUGINS_SWITCH_UNSUPPORTED";
/// The daemon answers within its database response budget.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Why a set did not produce a committed mutation.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    /// The daemon does not hold the switch advertisement.
    Unsupported,
    /// No daemon could be reached before sending.
    Unavailable,
    /// The vendor has no ARC adapter, so it has no switch.
    NoAdapter,
    /// Sent, but whether it committed is unknown.
    Uncertain,
    /// The daemon refused or answered invalidly; nothing was applied.
    Rejected(String),
}

pub(super) fn run(vendor: VendorId, enabled: bool) -> ExitCode {
    let name = vendor.display_name();
    let result = arc_core::socket_path()
        .map_err(|_| Refusal::Unavailable)
        .and_then(|socket| set(&socket, &SetPluginSwitchRequest { vendor, enabled }));
    match result {
        Ok(mutation) => {
            println!("{}", outcome(vendor, &mutation));
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("{}", refused(name, &refusal));
            ExitCode::FAILURE
        }
    }
}

fn state(enabled: bool) -> &'static str {
    if enabled {
        "ON"
    } else {
        "OFF"
    }
}

fn outcome(vendor: VendorId, mutation: &PluginSwitchMutation) -> String {
    let name = vendor.display_name();
    let head = if mutation.changed {
        format!(
            "{name}: ARC handling is now {} (was {}).",
            state(mutation.after),
            state(mutation.before)
        )
    } else {
        format!(
            "{name}: ARC handling was already {}; nothing changed.",
            state(mutation.after)
        )
    };
    if mutation.after {
        format!("{head} ARC handles {name}'s hook events again.")
    } else {
        format!(
            "{head} Commands pass through unchanged; the hook stays installed. Undo: arcctl plugins enable {}",
            vendor.as_str()
        )
    }
}

fn refused(name: &str, refusal: &Refusal) -> String {
    match refusal {
        Refusal::Unsupported => format!(
            "{UNSUPPORTED}: the running daemon does not offer the per-vendor switch; {name} is unchanged."
        ),
        Refusal::Unavailable => format!(
            "{}: the ARC daemon is not reachable; {name} is unchanged.",
            super::super::DAEMON_UNAVAILABLE
        ),
        Refusal::NoAdapter => format!(
            "{}: {name} has no ARC adapter, so it has no switch.",
            wire::ERROR_NO_ADAPTER
        ),
        Refusal::Uncertain => format!(
            "{}: the change for {name} may or may not have been applied; check with arcctl plugins list before retrying.",
            wire::ERROR_WRITE_UNCERTAIN
        ),
        Refusal::Rejected(code) => format!("{code}: the daemon refused the change; {name} is unchanged."),
    }
}

fn set(socket: &Path, request: &SetPluginSwitchRequest) -> Result<PluginSwitchMutation, Refusal> {
    if !wire::is_switchable(request.vendor) {
        return Err(Refusal::NoAdapter);
    }
    let advertised = advertisement::holder(socket, wire::ADVERTISEMENT).is_some();
    // Connecting sends nothing; it only tells "no daemon" from "older daemon".
    let mut stream = UnixStream::connect(socket).map_err(|_| Refusal::Unavailable)?;
    if !advertised {
        return Err(Refusal::Unsupported);
    }
    for timeout in [
        stream.set_read_timeout(Some(TIMEOUT)),
        stream.set_write_timeout(Some(TIMEOUT)),
    ] {
        timeout.map_err(|_| Refusal::Unavailable)?;
    }
    let mut message = Request::new(super::super::request_id(), wire::OPERATION_SET);
    message.payload = serde_json::json!(request);
    let response = arc_ipc::exchange(&mut stream, &message).map_err(|_| Refusal::Uncertain)?;
    if response.protocol_version != PROTOCOL_VERSION || response.request_id != message.request_id {
        return Err(Refusal::Uncertain);
    }
    if let Some(error) = &response.error {
        return Err(match error.code.as_str() {
            wire::ERROR_NO_ADAPTER => Refusal::NoAdapter,
            wire::ERROR_WRITE_UNCERTAIN => Refusal::Uncertain,
            arc_ipc::ERROR_UNSUPPORTED_CAPABILITY => Refusal::Unsupported,
            code => Refusal::Rejected(code.to_owned()),
        });
    }
    let value = response
        .result
        .filter(|_| response.status == STATUS_OK)
        .ok_or(Refusal::Uncertain)?;
    wire::decode_mutation(&value, request).map_err(|_| Refusal::Uncertain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::plugins::switch::PluginSwitchState;

    /// `sockaddr_un.sun_path` on macOS: 104 bytes including the NUL.
    const SUN_PATH_CAPACITY: usize = 104;

    /// A fixture directory short enough for a Unix socket path, removed on
    /// every exit path. The host temp root is used when it fits; a long one
    /// (macOS `/var/folders/...`) falls back to `/tmp`.
    struct Directory(std::path::PathBuf);
    impl Directory {
        fn short(prefix: &str) -> Self {
            let random = arc_core::process_identity::random_job_id().unwrap();
            let name = format!("{prefix}-{}-{}", std::process::id(), &random[..12]);
            let preferred = std::env::temp_dir().join(&name);
            // Leave room for the "/s.sock" leaf and the NUL terminator.
            let path = if preferred.as_os_str().len() + 8 < SUN_PATH_CAPACITY {
                preferred
            } else {
                std::path::Path::new("/tmp").join(&name)
            };
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn mutation(before: bool, after: bool) -> PluginSwitchMutation {
        PluginSwitchMutation {
            vendor: VendorId::Cursor,
            before,
            after,
            changed: before != after,
            switch: PluginSwitchState {
                vendor: VendorId::Cursor,
                enabled: after,
                revision: 1,
                updated_at_ms: Some(1),
            },
        }
    }

    #[test]
    fn outcomes_name_the_vendor_and_the_before_and_after_values() {
        assert_eq!(
            outcome(VendorId::Cursor, &mutation(true, false)),
            "Cursor: ARC handling is now OFF (was ON). Commands pass through unchanged; the hook stays installed. Undo: arcctl plugins enable cursor"
        );
        assert_eq!(
            outcome(VendorId::Cursor, &mutation(false, true)),
            "Cursor: ARC handling is now ON (was OFF). ARC handles Cursor's hook events again."
        );
        assert!(outcome(VendorId::Cursor, &mutation(true, true))
            .contains("already ON; nothing changed"));
        assert!(refused("Kiro", &Refusal::NoAdapter).contains("no ARC adapter"));
    }

    /// A missing daemon or a daemon without the switch advertisement is
    /// refused before anything is sent, for every registered vendor.
    #[test]
    fn nothing_is_sent_without_an_adapter_or_an_advertising_daemon() {
        let missing = Path::new("/nonexistent-arc-switch/s.sock");
        for vendor in wire::SWITCHABLE {
            let request = SetPluginSwitchRequest {
                vendor,
                enabled: false,
            };
            assert_eq!(
                set(missing, &request),
                Err(Refusal::Unavailable),
                "{vendor:?}"
            );
        }
        let cursor = SetPluginSwitchRequest {
            vendor: VendorId::Cursor,
            enabled: false,
        };
        assert_eq!(set(missing, &cursor), Err(Refusal::Unavailable));
        // A listening daemon without the advertisement is never sent the set.
        let directory = Directory::short("arc-sw");
        let socket = directory.0.join("s.sock");
        assert!(
            socket.as_os_str().len() < SUN_PATH_CAPACITY,
            "socket path {} does not fit sun_path",
            socket.display()
        );
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert_eq!(set(&socket, &cursor), Err(Refusal::Unsupported));
        let (mut accepted, _) = listener.accept().unwrap();
        accepted.set_nonblocking(false).unwrap();
        let mut received = Vec::new();
        std::io::Read::read_to_end(&mut accepted, &mut received).unwrap();
        assert!(received.is_empty(), "nothing is sent to an older daemon");
    }
}
