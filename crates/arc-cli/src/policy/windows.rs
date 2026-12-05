//! Lane B (task-2b): `arcctl policy windows [--json]` over
//! `policy.adaptive_windows`: the validated reply as JSON, or one line per
//! signature. Values that are not known print as `-`, never 0.
use arc_ipc::learning::{decode_adaptive_windows, AdaptiveWindows, OPERATION_ADAPTIVE_WINDOWS};
use serde_json::json;
use std::path::Path;

pub(super) fn run(socket: &Path, json: bool) -> Result<(), String> {
    let value = crate::sweep::exchange(
        socket,
        OPERATION_ADAPTIVE_WINDOWS,
        json!({}),
        crate::sweep::READ,
    )?;
    let reply = decode_adaptive_windows(&value).map_err(|_| crate::IPC_ERROR.to_owned())?;
    if json {
        println!("{}", json!(reply));
    } else {
        print!("{}", text(&reply));
    }
    Ok(())
}

fn on(enabled: bool) -> &'static str {
    if enabled {
        "on"
    } else {
        "off"
    }
}

fn tag<T: serde::Serialize>(value: Option<T>) -> String {
    value
        .and_then(|v| json!(v).as_str().map(str::to_owned))
        .unwrap_or_else(|| "-".into())
}

fn text(reply: &AdaptiveWindows) -> String {
    let mut out = format!(
        "learning {} · adaptive windows {}\n",
        on(reply.learning_enabled),
        on(reply.adaptive_enabled)
    );
    if reply.windows.is_empty() {
        out.push_str("no adaptive window yet\n");
    }
    for w in &reply.windows {
        let failure = w
            .recent_failure_rate
            .map_or_else(|| "-".into(), |rate| format!("{:.0}%", rate * 100.0));
        out.push_str(&format!(
            "{} window {} (static {}, safe bound {}) v{} reason {} fallback {} failures {}\n",
            w.signature,
            w.window,
            w.static_window,
            w.l0_bound,
            w.version,
            tag(w.last_reason),
            tag(w.fallback_reason),
            failure
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_shows_each_window_its_bounds_and_unknowns_as_dashes() {
        let mut reply = AdaptiveWindows {
            schema_version: 1,
            learning_enabled: true,
            adaptive_enabled: false,
            windows: Vec::new(),
        };
        assert_eq!(
            text(&reply),
            "learning on · adaptive windows off\nno adaptive window yet\n"
        );
        let window = json!({"signature": "BUILD|GRADLE|-|macos-aarch64", "class": "BUILD",
            "window": 1, "l0_bound": 2, "static_window": 1, "version": 3,
            "last_change_at_ms": 1, "last_reason": "fallback_l0",
            "fallback_reason": "failure_rate_regression", "recent_failure_rate": 1.0,
            "recent_swap_growth_bytes": null, "policy_version": "arc-l1-learning-v1",
            "updated_at_ms": 1});
        reply.windows.push(serde_json::from_value(window).unwrap());
        let shown = text(&reply);
        assert!(shown.contains(
            "BUILD|GRADLE|-|macos-aarch64 window 1 (static 1, safe bound 2) v3 reason fallback_l0 fallback failure_rate_regression failures 100%"
        ), "{shown}");
        reply.windows[0].last_reason = None;
        reply.windows[0].fallback_reason = None;
        reply.windows[0].recent_failure_rate = None;
        assert!(text(&reply).contains("reason - fallback - failures -"));
    }
}
