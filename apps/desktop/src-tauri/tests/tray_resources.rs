//! Phase 4 closeout Lane B: the native tray with a lazily created WebView
//! window (R-015 item 2) and the closed-window cost (NFR-011 item 2). Lane B
//! adds the measurement that launches the built production desktop binary
//! tray-only as a child (cleared environment, temporary HOME, explicit
//! daemon socket; killed on drop on every exit path), reads its webview
//! window count through a production diagnostic read and records the tray
//! process RSS (`desktop.tray.rss_bytes`) as measured.
//! Contract: `.arc-verify/phase-4-closeout/contract.md`.
//!
//! The measurement is `tray_resources/measure.rs` (macOS: the RSS reader is
//! arc-platform's native process-tree reader).
//!
//! Wave-1 seam: the application built by the supported headless seam
//! (`configure_with_ports`) with the production router answers a registered
//! command from a window and keeps its bridge and lifecycle state.
use arc_desktop::{
    bridge::DesktopBridge,
    configure_with_ports,
    error::DesktopError,
    lifecycle::{CreditLink, CreditOpener, DesktopPorts, DesktopShell, DesktopState},
};
#[cfg(target_os = "macos")]
#[path = "../../../../crates/arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[cfg(target_os = "macos")]
#[path = "tray_resources/measure.rs"]
mod measure;

use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{
    ipc::{CallbackFn, InvokeBody},
    test::{mock_builder, mock_context, noop_assets, MockRuntime},
    webview::InvokeRequest,
    Manager,
};

/// The seam invokes no lifecycle action: every OS port call is a failure.
struct UnusedPorts;
impl DesktopShell for UnusedPorts {
    fn hide_main(&self) -> Result<(), DesktopError> {
        panic!("the seam hides no window")
    }
    fn show_main(&self) -> Result<(), DesktopError> {
        panic!("the seam shows no window")
    }
    fn unminimize_main(&self) -> Result<(), DesktopError> {
        panic!("the seam restores no window")
    }
    fn focus_main(&self) -> Result<(), DesktopError> {
        panic!("the seam focuses no window")
    }
    fn exit_desktop(&self) {
        panic!("the seam never exits")
    }
}
impl CreditOpener for UnusedPorts {
    fn open(&self, _: CreditLink) -> Result<(), DesktopError> {
        panic!("the seam opens no link")
    }
}

fn invoke(window: &tauri::WebviewWindow<MockRuntime>, cmd: &str) -> Result<Value, Value> {
    tauri::test::get_ipc_response(
        window,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(json!({})),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.into(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

#[test]
fn seam_the_headless_app_answers_a_registered_command_and_keeps_its_state() {
    let ports = Arc::new(UnusedPorts);
    let bridge = DesktopBridge::new();
    let app = configure_with_ports(
        mock_builder(),
        bridge.clone(),
        DesktopPorts {
            shell: ports.clone(),
            opener: ports,
        },
    )
    .build(mock_context(noop_assets()))
    .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let metadata = invoke(&window, "desktop_metadata").unwrap();
    assert!(metadata.is_object(), "{metadata}");
    let state = app.state::<DesktopState>();
    assert!(!state.is_quitting());
    assert!(!bridge.is_shutdown());
}
