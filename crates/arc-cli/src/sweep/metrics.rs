//! `arcctl sweep metrics` text rendering (metrics lane; the contract ships
//! this minimal form). The owned-resources metrics are printed only when
//! non-zero, like their zero-omitted wire fields.
use arc_ipc::sweep::metrics::{
    MetricsResult, METRIC_BROWSER_FOOTPRINT, METRIC_BROWSER_REMOVED, METRIC_CONVERSATION_REMOVED,
    METRIC_PROCESS_TERMINATED, METRIC_RECLAIMED_ALLOCATED, METRIC_SKIPPED_PROTECTED,
    METRIC_WORKTREE_FOOTPRINT, METRIC_WORKTREE_REMOVED,
};

pub(super) fn print(result: &MetricsResult) {
    println!(
        "{METRIC_PROCESS_TERMINATED}: {} confirmed orphan terminations",
        result.process_terminated
    );
    for (name, value, unit) in [
        (
            METRIC_WORKTREE_FOOTPRINT,
            result.worktree_footprint_bytes,
            "allocated bytes",
        ),
        (
            METRIC_WORKTREE_REMOVED,
            result.worktree_removed,
            "Worktrees removed",
        ),
        (
            METRIC_BROWSER_FOOTPRINT,
            result.browser_footprint_bytes,
            "allocated bytes",
        ),
        (
            METRIC_BROWSER_REMOVED,
            result.browser_removed,
            "browser profiles removed",
        ),
        (
            METRIC_CONVERSATION_REMOVED,
            result.conversation_removed,
            "local chat records deleted",
        ),
        (
            METRIC_SKIPPED_PROTECTED,
            result.skipped_protected,
            "protected skips",
        ),
        (
            METRIC_RECLAIMED_ALLOCATED,
            result.reclaimed_allocated_bytes,
            "allocated bytes reclaimed (measured)",
        ),
    ] {
        if value != 0 {
            println!("{name}: {value} {unit}");
        }
    }
}
