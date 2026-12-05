//! The cache kind's observation seam (SWP-016, SWP-019, R-020).
//!
//! **Test seam.** With `ARC_SWEEP_CACHE_TRACE_FILE` set to an absolute
//! path, each cadence decision, pass, yield and budget stop appends one JSON
//! line, so a test observes an early pass, the pass's own priority, a recorded
//! yield and the walk counter of an incremental rescan without timing anything:
//!
//! - `{"event":"tick","decision":"idle"|"busy"|"recover"|"schedule"|"low disk"|"unavailable"}`
//! - `{"event":"order","trigger":..,"pressure":bool,"order":[masked paths]}`:
//!   the eligible candidates in removal order, before the first unit.
//! - `{"event":"pass","trigger":"run"|"schedule"|"low disk","background":bool,
//!   "priority":null|1|0|-1,"mode":"sweep"|"scan","walked":n,"reused":n,
//!   "deleted":n,"stopped":null|"budget"|"foreground job queued"}`:
//!   `priority` is the lowest thread background state the kernel reported
//!   on this pass's own blocking jobs (`1` only when every one ran
//!   backgrounded; null when it ran none).
//! - `{"event":"yield","reason":"foreground job queued"|"budget","before":"discovery"|<masked path>}`
//!
//! Unset in production: nothing is read or written. It never changes a
//! decision; it only records the ones taken.
use serde_json::{json, Value};
use std::io::Write;

const ENV: &str = "ARC_SWEEP_CACHE_TRACE_FILE";

fn append(line: &Value) {
    let Some(path) = std::env::var_os(ENV)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
    else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        // One write per line, so a reader never sees half a line.
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

/// One cadence decision.
pub(super) fn tick(decision: &str) {
    append(&json!({"event": "tick", "decision": decision}));
}

/// A pass stopped at a unit boundary, before `before`.
pub(super) fn yielded(reason: &str, before: &str) {
    append(&json!({"event": "yield", "reason": reason, "before": before}));
}

/// The removal order of one pass.
pub(super) fn order(trigger: &str, pressure: bool, order: &[&str]) {
    append(&json!({"event": "order", "trigger": trigger, "pressure": pressure, "order": order}));
}

/// One finished pass.
pub(super) fn pass(summary: Value) {
    let mut line = json!({"event": "pass"});
    if let (Value::Object(target), Value::Object(source)) = (&mut line, summary) {
        target.extend(source);
    }
    append(&line);
}
