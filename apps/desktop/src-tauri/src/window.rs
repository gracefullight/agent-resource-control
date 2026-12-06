//! R-015 item 2 and NFR-011 item 2: the native tray is separate from a lazily
//! created dashboard window. The desktop starts tray-only (`"create": false`
//! in tauri.conf.json); the shell creates the `main` WebView window on demand
//! from the existing configuration, and closing it destroys the WebView, so
//! no WebView or rendering work remains while the window is closed.
//!
//! Production diagnostic read: while the desktop runs it keeps one small file,
//! `desktop-state.json`, in its data directory (under HOME). It records this
//! process's pid and live webview window count and is rewritten on Ready, on
//! each window creation and on each destroy. It is only written locally and
//! is never sent anywhere.
use crate::{
    error::{DesktopError, ErrorCode},
    lifecycle::MAIN_WINDOW,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{utils::config::WindowConfig, AppHandle, Manager, Runtime, WebviewWindow};

pub const DIAGNOSTIC_FILE: &str = "desktop-state.json";
pub const DIAGNOSTIC_SCHEMA_VERSION: u32 = 1;
/// The diagnostic is a few hundred bytes; a larger file is not ours.
const MAX_DIAGNOSTIC_BYTES: u64 = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopDiagnostic {
    pub schema_version: u32,
    pub pid: u32,
    /// The native event loop has reported Ready.
    pub ready: bool,
    /// Tauri's own registry of live webview windows when this was written.
    pub webview_windows: usize,
    /// Dashboard windows the shell opened that have not been destroyed.
    pub open_windows: usize,
    pub windows_created: u64,
    pub windows_destroyed: u64,
}

#[derive(Default)]
struct Counts {
    ready: bool,
    open: bool,
    created: u64,
    destroyed: u64,
}

/// Records the dashboard window lifecycle and writes the diagnostic file.
/// Headless seams without a data directory keep the counts only.
pub struct WindowLedger {
    counts: Mutex<Counts>,
    file: Option<PathBuf>,
}

impl WindowLedger {
    pub fn new(data_dir: Option<&Path>) -> Self {
        Self {
            counts: Mutex::new(Counts::default()),
            file: data_dir.map(|dir| dir.join(DIAGNOSTIC_FILE)),
        }
    }

    pub fn diagnostic_path(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub fn snapshot<R: Runtime>(&self, app: &AppHandle<R>) -> DesktopDiagnostic {
        let counts = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        diagnostic(app, &counts)
    }

    pub fn ready<R: Runtime>(&self, app: &AppHandle<R>) {
        self.update(app, |counts| counts.ready = true);
    }

    fn opened<R: Runtime>(&self, app: &AppHandle<R>, created: bool) {
        self.update(app, |counts| {
            counts.open = true;
            counts.created += u64::from(created);
        });
    }

    /// Called from the window's Destroyed event. Tauri removes the window
    /// from its registry before window handlers run, so the written
    /// `webview_windows` already excludes it.
    pub fn destroyed<R: Runtime>(&self, app: &AppHandle<R>, label: &str) {
        if label == MAIN_WINDOW {
            self.update(app, |counts| {
                counts.open = false;
                counts.destroyed += 1;
            });
        }
    }

    // The lock is held across the write so files land in event order. A
    // failed write leaves the desktop running; the reader then sees no file
    // or the previous state, never a fabricated one.
    fn update<R: Runtime>(&self, app: &AppHandle<R>, change: impl FnOnce(&mut Counts)) {
        let mut counts = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        change(&mut counts);
        if let Some(path) = &self.file {
            let _ = write_diagnostic(path, &diagnostic(app, &counts));
        }
    }
}

fn diagnostic<R: Runtime>(app: &AppHandle<R>, counts: &Counts) -> DesktopDiagnostic {
    DesktopDiagnostic {
        schema_version: DIAGNOSTIC_SCHEMA_VERSION,
        pid: std::process::id(),
        ready: counts.ready,
        webview_windows: app.webview_windows().len(),
        open_windows: usize::from(counts.open),
        windows_created: counts.created,
        windows_destroyed: counts.destroyed,
    }
}

fn write_diagnostic(path: &Path, value: &DesktopDiagnostic) -> io::Result<()> {
    write_atomically(path, &serde_json::to_vec(value)?)
}

/// Writes through a sibling temporary file and a rename, so a reader never
/// sees a partial file.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, path)
}

/// Reads a small local file, refusing anything larger than `limit`.
pub(crate) fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

/// The external diagnostic read: the file a running desktop keeps.
pub fn read_diagnostic(path: &Path) -> io::Result<DesktopDiagnostic> {
    let bytes = read_bounded(path, MAX_DIAGNOSTIC_BYTES)?;
    serde_json::from_slice(&bytes).map_err(io::Error::from)
}

/// Create-or-focus target: the existing `main` window, or a new one built
/// from the `main` entry of the app configuration (startup creation is off).
pub fn open_main<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, DesktopError> {
    let (window, created) = match app.get_webview_window(MAIN_WINDOW) {
        Some(window) => (window, false),
        None => (build_main(app)?, true),
    };
    if let Some(ledger) = app.try_state::<WindowLedger>() {
        ledger.opened(app, created);
    }
    Ok(window)
}

fn build_main<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, DesktopError> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW)
        .cloned()
        .unwrap_or_else(|| WindowConfig {
            label: MAIN_WINDOW.into(),
            ..WindowConfig::default()
        });
    tauri::WebviewWindowBuilder::from_config(app, &config)
        .and_then(|builder| builder.build())
        .map_err(|_| DesktopError::new(ErrorCode::WindowUnavailable))
}
