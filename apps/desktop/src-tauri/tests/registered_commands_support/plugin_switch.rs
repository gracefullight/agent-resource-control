//! Lane A cases (VND-014, ADR-004): the registered `plugins_switch_set`
//! command, the Plugins view's switch-only control.
use super::*;

/// Seam: the registered `plugins_switch_set` command only writes through an
/// advertising daemon. With no `plugins.switch.v1` lock beside the socket
/// it is `unsupported` and never connects, for every switchable vendor; a
/// request naming no catalogue vendor is refused before any socket is
/// consulted.
#[test]
fn plugin_switch_registered_command_does_not_query_an_unadvertised_peer() {
    let directory = std::env::temp_dir().join(format!("arc-ps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir(&directory).unwrap();
    struct Remove(PathBuf);
    impl Drop for Remove {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _remove = Remove(directory.clone());
    let socket = directory.join("s.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let app = App::new(DesktopBridge::from_socket_path(socket));
    for vendor in arc_ipc::plugins::switch::SWITCHABLE {
        let error = app
            .invoke(
                "plugins_switch_set",
                json!({"request": {"vendor": vendor, "enabled": false}}),
            )
            .unwrap_err();
        assert_eq!(
            error,
            json!({"code":"unsupported", "retryable":false}),
            "{vendor:?}"
        );
    }
    assert!(app
        .invoke(
            "plugins_switch_set",
            json!({"request": {"vendor": "not-a-vendor", "enabled": false}}),
        )
        .is_err());
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
