use super::*;

#[test]
fn seam_savings_registered_bridge_preserves_recorded_job_report() {
    let peer = Peer::new(1, |stream, request| {
        assert_eq!(request.operation, arc_ipc::meter::OPERATION_METER_SUMMARY);
        assert_eq!(request.payload, json!({"job_id": JOB}));
        arc_ipc::write_response(
            stream,
            &Response::ok(request.request_id, job_meter_summary_wire()),
        )
        .unwrap();
    });
    let value = App::new(peer.bridge())
        .invoke("meter_summary", json!({"job_id": JOB}))
        .unwrap();
    let report = &value["data"]["accounting"]["report"];
    assert_eq!(report["run_elapsed"]["clock"], "monotonic");
    assert_eq!(report["outcome"], json!({"kind":"EXITED", "code":0}));
    assert!(arc_ipc::meter::decode_summary(&value["data"], JOB).is_ok());
}

/// A uniquely owned directory short enough for `SUN_LEN`, removed on every
/// exit path including a failed assertion.
struct OldPeerDir(PathBuf);
impl OldPeerDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self::claim(|| {
            std::env::temp_dir().join(format!(
                "arc-sv-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
        })
    }
    fn claim(mut candidate: impl FnMut() -> PathBuf) -> Self {
        loop {
            let path = candidate();
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create {}: {error}", path.display()),
            }
        }
    }
}

#[test]
fn old_peer_directory_collision_preserves_existing_content() {
    let parent = OldPeerDir::new();
    let occupied = parent.0.join("occupied");
    std::fs::create_dir(&occupied).unwrap();
    std::fs::write(occupied.join("sentinel"), b"keep").unwrap();
    let free = parent.0.join("free");
    let mut first = true;
    let selected = OldPeerDir::claim(|| {
        if std::mem::replace(&mut first, false) {
            occupied.clone()
        } else {
            free.clone()
        }
    });
    assert_eq!(selected.0, free);
    assert_eq!(std::fs::read(occupied.join("sentinel")).unwrap(), b"keep");
    drop(selected);
    assert_eq!(std::fs::read(occupied.join("sentinel")).unwrap(), b"keep");
}
impl Drop for OldPeerDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn savings_registered_command_does_not_query_an_old_peer() {
    let isolated = OldPeerDir::new();
    let socket = isolated.0.join("s.sock");
    assert!(
        socket.as_os_str().len() < 100,
        "socket path exceeds SUN_LEN: {}",
        socket.display()
    );
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let bridge = DesktopBridge::from_socket_path(socket.clone());
    let error = App::new(bridge)
        .invoke("meter_savings", json!({}))
        .unwrap_err();
    assert_eq!(error, json!({"code":"unsupported", "retryable":false}));
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
