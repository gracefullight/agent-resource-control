//! Lane A: the per-vendor switch gate (VND-007, VND-014).
//!
//! `hooks::run` calls [`gate`] once per vendor event, after reading the
//! event and before both session observation and dispatch. `None` lets the
//! hook proceed exactly as before. `Some(code)` means the vendor's switch is
//! OFF: the hook writes nothing and exits with the vendor's documented
//! pass-through status, the same response as `ARC_HOOKS_<VENDOR>_DISABLED`
//! (`VendorAdapter::switch_off_exit`; Claude Code and Codex: exit 0 with no
//! output, so the original command and tool input run unchanged; Cursor: a
//! nonzero status other than 2, which Cursor documents as fail-open). Nothing is sent to ARC, so no job,
//! permit, queue entry, hook event, session or sample exists for the event.
//!
//! The switch is read through one bounded `plugins.switch.v1.get` request
//! (at most `arc_ipc::plugins::switch::HOOK_READ_BUDGET_MS`, connect
//! included), only from the daemon holding the switch advertisement, whose
//! authenticated peer must be that holder. The advertisement is read first,
//! so a missing or older daemon costs no connect. An unreachable daemon, a
//! peer that did not negotiate the operation or any invalid reply proceeds
//! (today's fail-open behaviour).
//!
//! Switch-catalogue Lane A (SRS 7.3 L625, "minimal plugin forwarding /
//! original command passthrough"): with the vendor's switch ON, the same
//! session then reads the global Governor switch (`governor.enabled`,
//! `policy.get_switch`). Committed OFF gives the adapter's Governor-OFF
//! pass-through response (`VendorAdapter::governor_off_exit`; Claude Code and
//! Codex: exit 0 with no output), so the installed hook forwards no admission
//! request and the vendor runs its original command once, unchanged. An
//! adapter without one (Cursor, whose Guard already answers its documented
//! allow for a paused Governor and starts nothing, ADR-006 D2) is not asked.
//! An unreadable Governor switch proceeds, as above.
use super::Vendor;
use arc_ipc::{
    client::{advertisement, Continuity, Session},
    plugins::{switch as wire, VendorId},
    Request,
};
use std::{
    path::Path,
    process::ExitCode,
    time::{Duration, Instant},
};

pub(super) fn gate(vendor: Vendor, _event: &[u8]) -> Option<ExitCode> {
    let socket = arc_core::socket_path().ok()?;
    let deadline = Instant::now() + Duration::from_millis(wire::HOOK_READ_BUDGET_MS);
    let adapter = vendor.adapter();
    let governor_exit = adapter.governor_off_exit();
    match read(&socket, vendor.id(), governor_exit.is_some(), deadline)? {
        Off::Vendor => Some(pass_through(vendor)),
        Off::Governor => governor_exit,
    }
}

/// The exit status of the vendor's documented "no decision" response, from
/// its registered adapter.
fn pass_through(vendor: Vendor) -> ExitCode {
    vendor.adapter().switch_off_exit()
}

/// Which committed switch withholds the event from ARC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Off {
    /// The vendor's own plugin switch (VND-007).
    Vendor,
    /// The global Governor switch (SRS 7.3 L625).
    Governor,
}

/// The switch committed OFF, the vendor's first; `None` when both are ON or
/// either cannot be read from the advertising daemon before `deadline`. The
/// Governor switch is read only when `governor` is set (the adapter has a
/// Governor-OFF pass-through response).
fn read(socket: &Path, vendor: VendorId, governor: bool, deadline: Instant) -> Option<Off> {
    let holder = advertisement::holder(socket, wire::ADVERTISEMENT)?;
    let continuity = Continuity::default();
    let mut session =
        Session::connect_until(socket, deadline, &|| false, Some(&continuity)).ok()?;
    if continuity.identity()?.pid != holder {
        return None;
    }
    let query = wire::GetPluginSwitchRequest { vendor };
    let mut request = Request::new("arc-plugin-switch", wire::OPERATION_GET);
    request.payload = serde_json::to_value(&query).ok()?;
    let value = session.exchange(&request, &|| false).ok()?;
    if !wire::decode_state(&value, &query).ok()?.enabled {
        return Some(Off::Vendor);
    }
    (governor && !governor_enabled(&mut session)?).then_some(Off::Governor)
}

/// The committed global Governor switch over the same authenticated session.
fn governor_enabled(session: &mut Session) -> Option<bool> {
    use arc_ipc::governor::{
        decode_switch_read_result, GetGovernorSwitchRequest, GovernorSwitchKey,
        OPERATION_GET_SWITCH,
    };
    let query = GetGovernorSwitchRequest {
        key: GovernorSwitchKey::GovernorEnabled,
        mutation_id: None,
    };
    let mut request = Request::new("arc-plugin-governor", OPERATION_GET_SWITCH);
    request.payload = serde_json::to_value(&query).ok()?;
    let value = session.exchange(&request, &|| false).ok()?;
    decode_switch_read_result(&value, &query)
        .ok()
        .map(|result| result.switch.enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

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

    /// A socket without a held switch advertisement is never connected to:
    /// the hook proceeds as today, and the pass-through statuses are the
    /// vendors' documented "no decision" responses.
    #[test]
    fn an_unadvertised_socket_is_never_queried_and_the_hook_proceeds() {
        let directory = Directory::short("arc-gate");
        let socket = directory.0.join("s.sock");
        assert!(
            socket.as_os_str().len() < SUN_PATH_CAPACITY,
            "socket path {} does not fit sun_path",
            socket.display()
        );
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_millis(wire::HOOK_READ_BUDGET_MS);
        for governor in [false, true] {
            assert_eq!(read(&socket, VendorId::Codex, governor, deadline), None);
        }
        // An advertisement file nobody locks advertises nothing.
        std::fs::write(directory.0.join(wire::ADVERTISEMENT), b"").unwrap();
        assert_eq!(read(&socket, VendorId::Codex, true, deadline), None);
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert_eq!(pass_through(Vendor::Cursor), ExitCode::FAILURE);
        for vendor in [Vendor::Claude, Vendor::Codex] {
            assert_eq!(pass_through(vendor), ExitCode::SUCCESS);
            // SRS 7.3 L625: the same pass-through while the Governor is OFF.
            assert_eq!(
                vendor.adapter().governor_off_exit(),
                Some(ExitCode::SUCCESS)
            );
        }
        // Cursor's Guard answers a paused Governor itself (ADR-006 D2 allow).
        assert_eq!(Vendor::Cursor.adapter().governor_off_exit(), None);
        // Every registered vendor has a switch, read under its own id.
        assert_eq!(Vendor::ALL.map(Vendor::id), wire::SWITCHABLE);
    }
}
