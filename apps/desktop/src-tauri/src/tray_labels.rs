//! NFR-020: localized tray menu labels and tooltip. The WebView resolves the
//! OS locale (English default, Korean supported) and sends the labels from
//! its message catalog once through the registered `tray_set_labels`
//! command; the native tray starts with the English defaults
//! (`lifecycle::TRAY_MENU`) and is relabelled with `MenuItem::set_text`.
//! No locale is chosen here and no OS plugin is used.
use crate::error::{DesktopError, ErrorCode};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::State;

pub const MAX_LABEL_CHARS: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrayLabels {
    pub open_dashboard: String,
    pub quit_desktop: String,
    pub tooltip: String,
}

impl TrayLabels {
    /// Each label is 1..=128 characters with no control character.
    pub fn is_valid(&self) -> bool {
        [&self.open_dashboard, &self.quit_desktop, &self.tooltip]
            .iter()
            .all(|label| {
                let count = label.chars().count();
                (1..=MAX_LABEL_CHARS).contains(&count)
                    && !label.chars().any(char::is_control)
                    && !label.trim().is_empty()
            })
    }
}

type Applier = Box<dyn Fn(&TrayLabels) -> tauri::Result<()> + Send + Sync>;

/// The installed native tray (absent in headless tests) and the labels it
/// last accepted.
#[derive(Default)]
pub struct TrayLabelState {
    applier: Mutex<Option<Applier>>,
    applied: Mutex<Option<TrayLabels>>,
}

impl TrayLabelState {
    /// Called once by `lifecycle::install_tray` with the native items.
    pub fn install(
        &self,
        applier: impl Fn(&TrayLabels) -> tauri::Result<()> + Send + Sync + 'static,
    ) {
        *self.applier.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(applier));
    }

    /// The labels the tray last accepted, if any.
    pub fn applied(&self) -> Option<TrayLabels> {
        self.applied
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set(&self, labels: TrayLabels) -> Result<(), DesktopError> {
        if !labels.is_valid() {
            return Err(DesktopError::new(ErrorCode::InvalidRequest));
        }
        if let Some(apply) = self
            .applier
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            apply(&labels).map_err(|_| DesktopError::new(ErrorCode::WindowUnavailable))?;
        }
        *self.applied.lock().unwrap_or_else(|e| e.into_inner()) = Some(labels);
        Ok(())
    }
}

#[tauri::command]
pub fn tray_set_labels(
    state: State<'_, TrayLabelState>,
    labels: TrayLabels,
) -> Result<(), DesktopError> {
    state.set(labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(open: &str) -> TrayLabels {
        TrayLabels {
            open_dashboard: open.into(),
            quit_desktop: "데스크톱 종료 (데몬은 계속 실행)".into(),
            tooltip: "Agent Resource Control".into(),
        }
    }

    #[test]
    fn labels_are_bounded_and_applied_to_the_installed_tray() {
        let state = TrayLabelState::default();
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        state.install(move |labels| {
            sink.lock().unwrap().push(labels.open_dashboard.clone());
            Ok(())
        });
        assert!(state.set(labels("대시보드 열기")).is_ok());
        assert_eq!(*seen.lock().unwrap(), ["대시보드 열기"]);
        for bad in ["", "  ", "a\nb", &"x".repeat(MAX_LABEL_CHARS + 1)] {
            assert!(state.set(labels(bad)).is_err(), "{bad:?}");
        }
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(state.applied().unwrap().open_dashboard, "대시보드 열기");
    }
}
