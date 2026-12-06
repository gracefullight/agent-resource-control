//! R-015 item 2 and NFR-011 item 2 against the built production desktop
//! binary: launched tray-only (cleared environment, temporary HOME, explicit
//! PATH and daemon socket, forwarded coverage profile) and never opened, it
//! reports zero webview windows through its production diagnostic file, and
//! its resident memory is read through arc-platform and reported as measured
//! (`desktop.tray.rss_bytes`). No bound is asserted on the measured values.
//! The child is killed on drop on every exit path; a passing case removes its
//! fixture directory. Readiness is observed state; the 60 s deadline is a
//! diagnostic watchdog, never a result.
use arc_core::process_identity::ProcessIdentity;
use arc_desktop::window::{read_diagnostic, DesktopDiagnostic, DIAGNOSTIC_FILE};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const WATCHDOG: Duration = Duration::from_secs(60);

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The launched desktop, killed and reaped on drop.
struct TrayChild(Child);
impl Drop for TrayChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn stderr(root: &Path) -> String {
    fs::read_to_string(root.join("desktop.stderr")).unwrap_or_default()
}

#[test]
fn built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss() {
    let root = std::env::temp_dir().join(format!("arc-tray-only-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    let fixture = Fixture(root.clone());
    // Explicit and unused: nothing listens, and the tray-only desktop makes
    // no bridge read, so the path must stay absent.
    let socket = root.join("arc.sock");
    let mut command = Command::new(env!("CARGO_BIN_EXE_arc-desktop"));
    command
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env(arc_core::ARC_SOCKET_PATH, &socket)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(root.join("desktop.stderr")).unwrap());
    crate::instrumentation::forward(&mut command);
    let mut child = TrayChild(command.spawn().expect("launch the built arc-desktop"));
    let pid = child.0.id();
    let file = home
        .join("Library/Application Support/dev.arc.desktop")
        .join(DIAGNOSTIC_FILE);

    let end = Instant::now() + WATCHDOG;
    let ready = loop {
        if let Ok(diagnostic) = read_diagnostic(&file) {
            if diagnostic.pid == pid && diagnostic.ready {
                break diagnostic;
            }
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            panic!(
                "arc-desktop exited before Ready: {status}; {}",
                stderr(&root)
            );
        }
        assert!(
            Instant::now() < end,
            "no Ready diagnostic at {}; {}",
            file.display(),
            stderr(&root)
        );
        thread::sleep(Duration::from_millis(20));
    };
    let tray_only = DesktopDiagnostic {
        schema_version: 1,
        pid,
        ready: true,
        webview_windows: 0,
        open_windows: 0,
        windows_created: 0,
        windows_destroyed: 0,
    };
    assert_eq!(ready, tray_only);

    let identity = ProcessIdentity::capture(pid).unwrap();
    let tray = arc_platform::process_tree::read_tree(&identity)
        .into_iter()
        .find(|process| process.identity == identity)
        .expect("a native reading of the tray process");
    assert!(tray.rss_bytes > 0, "{tray:?}");
    println!(
        "desktop.tray.rss_bytes={} desktop.tray.cpu_time_ns={} (measured; tray-only, 0 webview windows)",
        tray.rss_bytes, tray.cpu_time_ns
    );

    // Still tray-only and alive after the measurement; no daemon socket was
    // created or touched.
    assert_eq!(read_diagnostic(&file).unwrap(), tray_only);
    assert!(child.0.try_wait().unwrap().is_none(), "{}", stderr(&root));
    assert!(!socket.exists());

    drop(child);
    drop(fixture);
    assert!(
        !root.exists(),
        "a passing case removes its fixture directory"
    );
}
