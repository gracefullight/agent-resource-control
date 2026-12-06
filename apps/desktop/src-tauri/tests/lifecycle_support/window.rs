//! R-015 item 2 and NFR-011 item 2 through the supported headless seam: the
//! app registered by `configure_with_ports_in` with the real `TauriShell`
//! over a MockRuntime handle starts with no webview window, creates exactly
//! one on open (create-or-focus), destroys it on close without exiting or
//! shutting down the bridge, has exactly one open window again after the
//! next open, runs no
//! bridge read while no window exists, and keeps its tray labels across the
//! destroy, the reopen and a restart.
//!
//! MockRuntime limit (tauri 2.12.5): its run loop never emits a window's
//! Destroyed event, so Tauri's registry (`App::webview_windows`) keeps a
//! destroyed window. After the close the counts are therefore read from the
//! production window ledger and its diagnostic file, which the installed
//! Destroyed callback updates, and the reopen reuses that stale registration.
//! On Wry, Tauri has removed it and `window::open_main` takes its creating
//! branch, the branch the first open below takes from zero windows.
use crate::{destroyed, invoke_with, menu, RecordingShell};
use arc_desktop::{
    bridge::DesktopBridge,
    configure_with_ports_in,
    lifecycle::{self, DesktopPorts, DesktopState, TauriShell},
    tray_labels::{TrayLabelState, TrayLabels, TRAY_LABELS_FILE},
    window::{read_diagnostic, DesktopDiagnostic, DIAGNOSTIC_FILE},
};
use serde_json::{json, Value};
use std::{
    io::ErrorKind,
    os::unix::net::UnixListener,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};
use tauri::{
    test::{mock_builder, mock_context, noop_assets, MockRuntime},
    Manager,
};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn build(
    socket: &Path,
    data: &Path,
) -> (tauri::App<MockRuntime>, Arc<RecordingShell>, DesktopBridge) {
    let shell = Arc::new(RecordingShell::default());
    let bridge = DesktopBridge::from_socket_path(socket.to_path_buf());
    let app = configure_with_ports_in(
        mock_builder(),
        bridge.clone(),
        DesktopPorts {
            shell: shell.clone(),
            opener: shell.clone(),
        },
        data.to_path_buf(),
    )
    .build(mock_context(noop_assets()))
    .unwrap();
    *shell.native.lock().unwrap() = Some(TauriShell(app.handle().clone()));
    (app, shell, bridge)
}

fn korean() -> TrayLabels {
    TrayLabels {
        open_dashboard: "대시보드 열기".into(),
        quit_desktop: "데스크톱 종료 (데몬은 계속 실행)".into(),
        tooltip: "Agent Resource Control".into(),
    }
}

fn diagnostic(open: usize, created: u64, destroyed: u64) -> DesktopDiagnostic {
    DesktopDiagnostic {
        schema_version: 1,
        pid: std::process::id(),
        ready: true,
        webview_windows: open,
        open_windows: open,
        windows_created: created,
        windows_destroyed: destroyed,
    }
}

#[test]
fn lazy_window_is_created_on_open_destroyed_on_close_and_reopened_as_one() {
    let conf: Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    assert_eq!(conf["app"]["windows"][0]["label"], "main");
    assert_eq!(
        conf["app"]["windows"][0]["create"], false,
        "tray-only start"
    );

    let root = std::env::temp_dir().join(format!("arc-lazy-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let fixture = Fixture(root.clone());
    let socket = root.join("idle.sock");
    let data = root.join("data");
    // An idle daemon socket: any bridge read connects to it.
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let no_bridge_read = || {
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    };
    let (app, shell, bridge) = build(&socket, &data);
    let handle = app.handle();
    let file = data.join(DIAGNOSTIC_FILE);
    let read = || read_diagnostic(&file).unwrap();

    lifecycle::on_run_event(handle, tauri::RunEvent::Ready);
    assert!(app.webview_windows().is_empty());
    assert_eq!(read(), diagnostic(0, 0, 0));
    no_bridge_read();

    // Open from the tray menu creates exactly one window.
    menu(handle, "open_dashboard");
    assert_eq!(app.webview_windows().len(), 1);
    let window = app.get_webview_window("main").unwrap();
    assert_eq!(read(), diagnostic(1, 1, 0));
    // Every further open path focuses the same window.
    lifecycle::on_reopen(handle).unwrap();
    menu(handle, "open_dashboard");
    assert_eq!(
        invoke_with(&window, "open_dashboard", json!({})),
        Ok(Value::Null)
    );
    assert_eq!(app.webview_windows().len(), 1);
    assert_eq!(app.get_webview_window("main").unwrap(), window);
    assert_eq!(read(), diagnostic(1, 1, 0));

    // The window loads and sends the Korean tray labels.
    let labels = json!({ "labels": korean() });
    assert_eq!(
        invoke_with(&window, "tray_set_labels", labels),
        Ok(Value::Null)
    );
    let state = || app.state::<TrayLabelState>();
    assert_eq!(state().applied(), Some(korean()));

    // Close destroys the WebView. The last window's exit request is
    // prevented: nothing quits and the bridge stays open.
    assert_eq!(
        invoke_with(&window, "hide_dashboard", json!({})),
        Ok(Value::Null)
    );
    destroyed(&window);
    let prevented = AtomicUsize::new(0);
    lifecycle::exit_requested(&app.state(), None, || {
        prevented.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(prevented.load(Ordering::Relaxed), 1);
    let after_close = read();
    assert_eq!(
        (after_close.open_windows, after_close.windows_destroyed),
        (0, 1)
    );
    assert_eq!(after_close.windows_created, 1);
    assert!(!app.state::<DesktopState>().is_quitting());
    assert!(!bridge.is_shutdown());
    assert_eq!(shell.observed.lock().unwrap().exits, 0);
    no_bridge_read();
    assert_eq!(state().applied(), Some(korean()));

    // The next open leaves exactly one window again.
    menu(handle, "open_dashboard");
    assert_eq!(app.webview_windows().len(), 1);
    let reopened = read();
    assert_eq!((reopened.open_windows, reopened.windows_destroyed), (1, 1));
    assert_eq!(state().applied(), Some(korean()));
    no_bridge_read();
    let calls = ["show", "unminimize", "focus"];
    let mut expected = calls.repeat(4);
    expected.push("hide");
    expected.extend(calls);
    assert_eq!(shell.observed.lock().unwrap().calls, expected);

    // A restart applies the persisted labels when the tray is installed,
    // before any window exists (`lifecycle::install_tray` path).
    let persisted: TrayLabels =
        serde_json::from_slice(&std::fs::read(data.join(TRAY_LABELS_FILE)).unwrap()).unwrap();
    assert_eq!(persisted, korean());
    drop(app);
    let (restarted, _, _) = build(&socket, &data);
    let installed = Arc::new(Mutex::new(Vec::new()));
    let sink = installed.clone();
    restarted.state::<TrayLabelState>().install(move |labels| {
        sink.lock().unwrap().push(labels.clone());
        Ok(())
    });
    assert_eq!(*installed.lock().unwrap(), [korean()]);
    assert!(restarted.webview_windows().is_empty());
    no_bridge_read();

    drop((restarted, listener));
    drop(fixture);
    assert!(
        !root.exists(),
        "a passing case removes its fixture directory"
    );
}
