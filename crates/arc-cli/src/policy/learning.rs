//! Lane A (task-2a): `arcctl policy learning [--json]` over
//! `policy.learning_stats`: the learned cost statistics per workload
//! signature and the per-job `policy.prediction.error` (MET-028). `--json`
//! prints the validated typed reply; the text form shows the same values,
//! with `-` for an unknown value (never 0).
use arc_ipc::learning::{
    decode_learning_stats, LearningStats, PredictionError, SignatureStats, OPERATION_LEARNING_STATS,
};
use serde_json::json;
use std::{fmt::Display, path::Path};

pub(super) fn run(socket: &Path, json: bool) -> Result<(), String> {
    let value = crate::sweep::exchange(
        socket,
        OPERATION_LEARNING_STATS,
        json!({}),
        crate::sweep::READ,
    )?;
    let reply = decode_learning_stats(&value).map_err(|_| crate::IPC_ERROR.to_owned())?;
    if json {
        println!("{}", json!(reply));
    } else {
        print!("{}", render(&reply));
    }
    Ok(())
}

fn or_dash<T: Display>(value: Option<T>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

fn signature_line(s: &SignatureStats) -> String {
    let fallback = s
        .fallback_reason
        .map(|r| json!(r).as_str().unwrap_or("-").to_owned());
    format!(
        "{}  samples {}  confidence {}.{:03}  p95 {} B  ewma rss {} B  cpu {} s  duration {} ms  fallback {}\n",
        s.signature,
        s.sample_count,
        s.confidence_permille / 1000,
        s.confidence_permille % 1000,
        or_dash(s.p95_peak_rss_bytes),
        or_dash(s.ewma_peak_rss_bytes),
        or_dash(s.ewma_cpu_core_seconds.map(|v| format!("{v:.3}"))),
        or_dash(s.ewma_duration_ms),
        or_dash(fallback),
    )
}

fn error_line(e: &PredictionError) -> String {
    format!(
        "{}  {}  predicted {} B  actual {} B  error {} B ({}%)\n",
        e.job_id,
        e.basis,
        or_dash(e.predicted_peak_rss_bytes),
        or_dash(e.actual_peak_rss_bytes),
        or_dash(e.rss_error_bytes),
        or_dash(e.rss_error_percent.map(|v| format!("{v:.1}"))),
    )
}

fn render(reply: &LearningStats) -> String {
    let mut out = format!(
        "Learn Local Workloads: {}\n",
        if reply.learning_enabled { "on" } else { "off" }
    );
    out.push_str("Signatures:\n");
    if reply.signatures.is_empty() {
        out.push_str("  none\n");
    }
    for s in &reply.signatures {
        out.push_str("  ");
        out.push_str(&signature_line(s));
    }
    out.push_str("Prediction errors:\n");
    if reply.prediction_errors.is_empty() {
        out.push_str("  none\n");
    }
    for e in &reply.prediction_errors {
        out.push_str("  ");
        out.push_str(&error_line(e));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_shows_values_and_dashes_for_unknowns() {
        let reply = LearningStats {
            schema_version: 1,
            learning_enabled: false,
            signatures: vec![SignatureStats {
                signature: "BUILD|CARGO|-|macos-aarch64".into(),
                class: "BUILD".into(),
                tool_family: "CARGO".into(),
                project_key: None,
                os_arch: "macos-aarch64".into(),
                sample_count: 2,
                ewma_cpu_core_seconds: None,
                ewma_peak_rss_bytes: Some(10),
                ewma_duration_ms: None,
                p95_peak_rss_bytes: Some(12),
                confidence_permille: 666,
                fallback_reason: serde_json::from_value(json!("under_prediction_critical"))
                    .unwrap(),
                policy_version: "arc-l1-learning-v1".into(),
                updated_at_ms: 1,
            }],
            prediction_errors: vec![PredictionError {
                job_id: "a".repeat(32),
                signature: "BUILD|CARGO|-|macos-aarch64".into(),
                basis: "static".into(),
                predicted_peak_rss_bytes: Some(100),
                actual_peak_rss_bytes: None,
                rss_error_bytes: None,
                rss_error_percent: None,
                predicted_cpu_core_seconds: None,
                actual_cpu_core_seconds: None,
                cpu_error_percent: None,
                policy_version: "arc-l1-learning-v1".into(),
                recorded_at_ms: 2,
            }],
        };
        let text = render(&reply);
        assert!(text.starts_with("Learn Local Workloads: off\n"), "{text}");
        assert!(text.contains("samples 2  confidence 0.666  p95 12 B  ewma rss 10 B  cpu - s"));
        assert!(text.contains("fallback under_prediction_critical"));
        assert!(text.contains("static  predicted 100 B  actual - B  error - B (-%)"));
        let empty = LearningStats {
            signatures: Vec::new(),
            prediction_errors: Vec::new(),
            ..reply
        };
        assert_eq!(
            render(&empty),
            "Learn Local Workloads: off\nSignatures:\n  none\nPrediction errors:\n  none\n"
        );
    }
}
