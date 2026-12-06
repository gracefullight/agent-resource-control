//! The bench report: stable, versioned JSON (`schema_version` 1) or a
//! side-by-side text view with identical fields per arm. Both carry the
//! proxy label and no computed comparison or improvement figure; every
//! value is reported as measured, and an unknown value is `null`/`unknown`.
use super::{arm::ArmOutcome, tuning::Tuning};
use arc_ipc::meter::responsiveness::{
    Arm, RecordBatch, RecordResult, ResponsivenessSummary, METRIC, SCHEMA_VERSION,
};
use serde::Serialize;
use std::io::{self, Write};

pub(super) const KIND: &str = "arcctl.bench.responsiveness";
pub(super) const LABEL: &str = "proxy measurement on this host; not a performance claim";

#[derive(Debug, Serialize)]
pub(super) struct Report {
    schema_version: u32,
    kind: &'static str,
    label: &'static str,
    metric: &'static str,
    run_id: String,
    runs: u32,
    probe: Probe,
    arms: Vec<ArmReport>,
}

#[derive(Debug, Serialize)]
struct Probe {
    interval_ms: u64,
    samples_per_arm: u32,
}

#[derive(Debug, Serialize)]
pub(super) struct ArmReport {
    arm: Arm,
    route: &'static str,
    runs: u32,
    completed: u32,
    exit_codes: Vec<Option<i32>>,
    wall_ms: u64,
    /// wait4 rusage of the direct child and the descendants it reaped.
    cpu_core_seconds: f64,
    peak_rss_bytes: Option<u64>,
    /// The Meter's sampled process-tree reading (cross-check).
    process_tree: ProcessTree,
    latency: Latency,
    recorded_samples: u32,
}

#[derive(Debug, Serialize)]
struct ProcessTree {
    peak_rss_bytes: Option<u64>,
    readings: u32,
}

#[derive(Debug, Serialize)]
struct Latency {
    sample_count: u32,
    p50_ms: Option<f64>,
    p95_ms: Option<f64>,
}

impl ArmReport {
    pub(super) fn new(
        outcome: &ArmOutcome,
        batch: &RecordBatch,
        recorded: RecordResult,
        latency: ResponsivenessSummary,
    ) -> Self {
        let summary = &batch.summary;
        Self {
            arm: batch.arm,
            route: match batch.arm {
                Arm::Off => "direct",
                Arm::On => "arcctl exec",
            },
            runs: summary.runs,
            completed: summary.completed,
            exit_codes: summary.exit_codes.clone(),
            wall_ms: summary.wall_ms,
            cpu_core_seconds: summary.cpu_core_seconds,
            peak_rss_bytes: summary.peak_rss_bytes,
            process_tree: ProcessTree {
                peak_rss_bytes: outcome.tree_peak_rss_bytes,
                readings: outcome.tree_readings,
            },
            latency: Latency {
                sample_count: latency.sample_count,
                p50_ms: latency.p50_ms,
                p95_ms: latency.p95_ms,
            },
            recorded_samples: recorded.recorded,
        }
    }
}

impl Report {
    pub(super) fn new(run_id: &str, runs: u32, tuning: Tuning, arms: Vec<ArmReport>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            kind: KIND,
            label: LABEL,
            metric: METRIC,
            run_id: run_id.to_owned(),
            runs,
            probe: Probe {
                interval_ms: tuning.interval.as_millis() as u64,
                samples_per_arm: tuning.samples,
            },
            arms,
        }
    }
}

fn write_out(text: &str) -> Result<(), String> {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|_| "IPC_ERROR\nCould not write the bench report.".to_owned())
}

pub(super) fn emit(report: &Report, json: bool) -> Result<(), String> {
    if json {
        let text = serde_json::to_string(report).map_err(|_| "IPC_ERROR".to_owned())?;
        return write_out(&format!("{text}\n"));
    }
    write_out(&text(report))
}

fn ms(value: Option<f64>) -> String {
    value.map_or_else(|| "unknown".to_owned(), |v| format!("{v:.3} ms"))
}

fn bytes(value: Option<u64>) -> String {
    value.map_or_else(|| "unknown".to_owned(), |v| format!("{v} B"))
}

fn codes(values: &[Option<i32>]) -> String {
    let text: Vec<String> = values
        .iter()
        .map(|c| c.map_or_else(|| "signal".to_owned(), |c| c.to_string()))
        .collect();
    text.join(" ")
}

fn text(report: &Report) -> String {
    let column =
        |f: &dyn Fn(&ArmReport) -> String| -> Vec<String> { report.arms.iter().map(f).collect() };
    let rows: [(&str, Vec<String>); 10] = [
        ("route", column(&|a| a.route.to_owned())),
        (
            "completed",
            column(&|a| format!("{} of {}", a.completed, a.runs)),
        ),
        ("exit codes", column(&|a| codes(&a.exit_codes))),
        ("wall time", column(&|a| format!("{} ms", a.wall_ms))),
        (
            "CPU core-seconds",
            column(&|a| format!("{:.3}", a.cpu_core_seconds)),
        ),
        ("peak RSS (rusage)", column(&|a| bytes(a.peak_rss_bytes))),
        (
            "peak tree RSS (Meter)",
            column(&|a| bytes(a.process_tree.peak_rss_bytes)),
        ),
        ("latency P50", column(&|a| ms(a.latency.p50_ms))),
        ("latency P95", column(&|a| ms(a.latency.p95_ms))),
        (
            "latency samples",
            column(&|a| a.latency.sample_count.to_string()),
        ),
    ];
    let mut out = format!(
        "Responsiveness bench ({LABEL}).\nRun {}: runs per arm {}; probe wakes every {} ms, {} samples per arm ({METRIC}).\n",
        report.run_id, report.runs, report.probe.interval_ms, report.probe.samples_per_arm
    );
    out.push_str(&format!("{:<24}{:<24}{}\n", "", "OFF", "ON"));
    for (name, values) in rows {
        let off = values.first().map_or("", String::as_str);
        let on = values.get(1).map_or("", String::as_str);
        out.push_str(&format!("{name:<24}{off:<24}{on}\n"));
    }
    out
}

pub(super) fn emit_summary(summary: &ResponsivenessSummary, json: bool) -> Result<(), String> {
    if json {
        let text = serde_json::to_string(summary).map_err(|_| "IPC_ERROR".to_owned())?;
        return write_out(&format!("{text}\n"));
    }
    write_out(&format!(
        "{} ({LABEL}), run {} arm {}: {} samples, P50 {}, P95 {}.\n",
        summary.metric,
        summary.run_id,
        summary.arm.as_str(),
        summary.sample_count,
        ms(summary.p50_ms),
        ms(summary.p95_ms)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn arm(arm: Arm, p50: Option<f64>, rss: Option<u64>) -> ArmReport {
        ArmReport {
            arm,
            route: if arm == Arm::Off {
                "direct"
            } else {
                "arcctl exec"
            },
            runs: 2,
            completed: 1,
            exit_codes: vec![Some(0), None],
            wall_ms: 12,
            cpu_core_seconds: 0.25,
            peak_rss_bytes: rss,
            process_tree: ProcessTree {
                peak_rss_bytes: None,
                readings: 0,
            },
            latency: Latency {
                sample_count: 3,
                p50_ms: p50,
                p95_ms: None,
            },
            recorded_samples: 3,
        }
    }

    #[test]
    fn the_text_view_shows_both_arms_side_by_side_with_unknowns_and_no_comparison() {
        let tuning = Tuning {
            interval: Duration::from_millis(2),
            samples: 3,
        };
        let report = Report::new(
            "run-1",
            2,
            tuning,
            vec![
                arm(Arm::Off, Some(1.5), Some(4096)),
                arm(Arm::On, None, None),
            ],
        );
        let view = text(&report);
        assert!(view.contains(LABEL), "{view}");
        assert!(view.contains("probe wakes every 2 ms, 3 samples per arm"));
        let line = |name: &str| {
            view.lines()
                .find(|line| line.starts_with(name))
                .unwrap_or_else(|| panic!("{name}: {view}"))
                .to_owned()
        };
        assert_eq!(
            line("completed"),
            format!("{:<24}{:<24}{}", "completed", "1 of 2", "1 of 2")
        );
        assert!(line("exit codes").ends_with("0 signal"));
        assert!(line("latency P50").contains("1.500 ms"));
        assert!(line("latency P50").ends_with("unknown"));
        assert!(line("peak RSS (rusage)").contains("4096 B"));
        assert!(!view.to_lowercase().contains("improve"));
        assert!(!view.contains('%'));

        let json: serde_json::Value = serde_json::to_value(&report).unwrap();
        assert_eq!(json["schema_version"], SCHEMA_VERSION);
        assert_eq!(json["kind"], KIND);
        assert_eq!(
            json["arms"][1]["latency"]["p50_ms"],
            serde_json::Value::Null
        );
        assert_eq!(json["arms"][0]["exit_codes"], serde_json::json!([0, null]));
    }
}
