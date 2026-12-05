use super::*;

/// The registered `plugins_list` command reads only an advertising daemon:
/// with no `plugins.catalogue.v1` lock beside the socket it is unsupported
/// and never connects.
#[test]
fn plugins_registered_command_does_not_query_an_unadvertised_peer() {
    let directory = std::env::temp_dir().join(format!("arc-pl-{}", std::process::id()));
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
    let error = App::new(DesktopBridge::from_socket_path(socket))
        .invoke("plugins_list", json!({}))
        .unwrap_err();
    assert_eq!(error, json!({"code":"unsupported", "retryable":false}));
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
