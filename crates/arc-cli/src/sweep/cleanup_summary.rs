//! `arcctl sweep cleanup-summary [--json]` over `sweep.cleanup_summary`
//! (switch-catalogue contract; `notifications.cleanup`, SRS 15.4 L2120).
//! Prints the validated typed reply: the committed switch and the stored
//! summaries, newest first. Reclaimed bytes are labelled measured or
//! estimate, never presented as measured when estimated.
use arc_ipc::sweep::cleanup_summary::{
    decode_result, BytesBasis, CleanupSummaries, OPERATION_CLEANUP_SUMMARY,
};
use serde_json::json;
use std::path::Path;

pub(super) fn run(socket: &Path, json_output: bool) -> Result<(), String> {
    let value = super::exchange(socket, OPERATION_CLEANUP_SUMMARY, json!({}), super::READ)?;
    let reply = decode_result(&value).map_err(|_| crate::IPC_ERROR.to_owned())?;
    if json_output {
        println!("{}", json!(reply));
    } else {
        print(&reply);
    }
    Ok(())
}

fn print(reply: &CleanupSummaries) {
    println!(
        "notifications.cleanup {}",
        if reply.enabled { "on" } else { "off" }
    );
    if reply.summaries.is_empty() {
        println!("No cleanup summary recorded.");
    }
    for summary in &reply.summaries {
        let counts: Vec<String> = summary
            .counts
            .iter()
            .map(|count| format!("{} {}", count.deleted, count.kind.as_str()))
            .collect();
        let basis = match summary.bytes_basis {
            BytesBasis::Measured => "measured",
            BytesBasis::Estimate => "estimate",
        };
        println!(
            "{} · {} · {} bytes reclaimed ({basis})",
            summary.recorded_at_ms,
            counts.join(", "),
            summary.reclaimed_bytes
        );
    }
}
