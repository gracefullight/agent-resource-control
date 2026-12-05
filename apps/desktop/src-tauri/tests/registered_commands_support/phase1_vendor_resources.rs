use super::*;

#[test]
fn seam_vendor_registered_bridge_preserves_existing_meter_read() {
    let peer = Peer::new(1, |stream, request| {
        assert_eq!(request.operation, arc_ipc::meter::OPERATION_METER_SNAPSHOT);
        assert!(request.payload.is_null());
        let value: Value = serde_json::from_str(include_str!(
            "../../../../../crates/arc-core/tests/fixtures/meter-snapshot.json"
        ))
        .unwrap();
        arc_ipc::write_response(stream, &Response::ok(request.request_id, value)).unwrap();
    });
    let value = App::new(peer.bridge())
        .invoke("meter_snapshot", json!({}))
        .unwrap();
    assert!(arc_ipc::meter::decode_snapshot(&value["data"]).is_ok());
}

#[test]
fn registered_vendor_read_keeps_old_peer_compatible_and_does_not_probe_unknown_operation() {
    let root = std::path::Path::new("/tmp").join(format!(
        "arc-vendor-old-peer-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    std::fs::create_dir(&root).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let socket = root.join("peer.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let app = App::new(DesktopBridge::with_socket_and_clock(socket, || RECEIVED));
    assert_eq!(
        app.invoke("meter_vendor_resources", json!({})),
        Err(error("unsupported", false))
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
