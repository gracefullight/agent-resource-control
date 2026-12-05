//! Real offline SwiftPM, shared class-aware barriers and the registered read callback.
use super::{cargo_peer, pair, Case, Form, Read, ORDERED_PAIRS};
mod cleanup;
mod direct;
mod evidence;
mod forwarding;
mod pool;
mod process;
mod projects;
mod semantics;
mod streams;
mod tools;

/// Prepare independent SwiftPM trees before acquiring the daemon fixture lock.
pub fn prewarm() {
    static READY: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    READY.get_or_init(|| {
        let tools = tools::Tools::installed();
        pool::prewarm(&tools);
    });
}

pub use semantics::Baseline;

/// Daemon-independent semantics preparation: the seeded pool and the four
/// completed direct baselines. It never touches the daemon fixture lock.
pub fn prepared_baselines() -> &'static [Baseline] {
    prewarm();
    semantics::baselines()
}

/// Managed comparisons against completed baselines; run under the daemon lock.
pub fn compare(read: Read, baselines: &'static [Baseline]) {
    semantics::managed(read, baselines);
}

pub fn semantics(read: Read) {
    compare(read, prepared_baselines());
}
pub fn pairs(read: Read) {
    for descriptor in ORDERED_PAIRS.into_iter().filter(|pair| {
        matches!(pair.first, Form::SwiftBuild | Form::SwiftTest)
            || matches!(pair.second, Form::SwiftBuild | Form::SwiftTest)
    }) {
        let tools = tools::Tools::installed();
        let receipt = tools.receipt();
        let observers = tools.observers.clone();
        let case = Case::with_tools(descriptor.id, read, false, tools, receipt, observers);
        let prepare = |name, form| {
            if matches!(form, Form::SwiftBuild | Form::SwiftTest) {
                projects::prepare(&case.artifacts, &case.tools, name, form, true, false)
            } else {
                cargo_peer(&case, name, form, &case.tools.cargo)
            }
        };
        let first = prepare("first", descriptor.first);
        let second = prepare("second", descriptor.second);
        pair(case, descriptor, first, second);
    }
}

pub(super) fn assert_completed(project: &std::path::Path) {
    // Check the complete native body before the case removes its own tree.
    assert_eq!(evidence::body_count(project), 1);
    projects::record(project);
    // The pool tree can be reused by another concurrent case as soon as this
    // pair returns. Observe the native body disappear before returning it.
    evidence::wait_for_retirement(project);
}

/// Separate synthetic byte-forwarding proof; real SwiftPM scenarios remain above.
pub fn stream_forwarding(read: Read) {
    forwarding::check(read);
}

/// Lane readiness is independent of product admission/diagnostic wiring and binaries.
#[cfg_attr(not(arc_desktop_suite_host), test)]
fn swift_offline_native_readiness() {
    semantics::offline();
}
