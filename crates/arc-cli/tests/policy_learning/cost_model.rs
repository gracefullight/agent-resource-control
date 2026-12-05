//! Phase 1 of the Lane A test: POL-002, POL-006 items 1-3, MET-028,
//! POL-010, AT-POL-03 and the `learning.enabled` row item 3, through built
//! `arcctl exec -- cargo` and the daemon. `traffic.adaptive` is OFF so the
//! class windows stay static and every observed difference is the cost
//! model's. The CPU budget is 2200 millicores: a static Build (2000) leaves
//! no room for a Test (1000); a learned Build rate (< 200) does.
use crate::policy_daemon::eventually;
use crate::rig::{Rig, EWMA_ALPHA, GIB, MIB};
use crate::terminal;
use serde_json::Value;

const STATIC_BUILD: (u64, u64) = (2 * GIB, 2000);
/// The learned Build CPU rate this budget relies on, in millicores.
pub const MAX_LEARNED_CPU: f64 = 200.0;

/// The main project's Build and Test signature keys.
pub struct Keys {
    pub build: String,
    pub test: String,
}

fn reservation(permit: &Value) -> (u64, u64) {
    (
        permit["memory"].as_u64().unwrap(),
        permit["cpu"].as_u64().unwrap(),
    )
}

pub fn learned_cpu_millis(stats: &Value) -> f64 {
    let cpu = stats["ewma_cpu_core_seconds"].as_f64().unwrap();
    let seconds = stats["ewma_duration_ms"].as_f64().unwrap() / 1000.0;
    cpu / seconds * 1000.0
}

fn first_key(rig: &Rig, class: &str) -> String {
    eventually(
        &format!("the first {class} statistics row"),
        || {
            rig.daemon.rows(&format!(
                "SELECT 1 FROM policy_learning_stats WHERE job_class='{class}'"
            ))
        },
        |rows| !rows.is_empty(),
    );
    rig.only_key(class)
}

/// Learning ON folds each completed Build into its signature's EWMA and P95
/// histogram and records its prediction error; a low-confidence estimate
/// keeps the static reservation (a Test still waits on the CPU budget);
/// learning OFF adds no row, changes no estimate and admits statically;
/// ON again, a confident estimate reserves the P95 (never the mean), a Test
/// runs beside the Build, and the next completed job updates the model.
pub fn learns_p95_only_while_on_and_applies_it_only_when_confident(rig: &mut Rig) -> Pending {
    let rss = 24 * MIB;

    // B1: no statistics yet, so admission is static; its completion folds.
    let b1 = rig.run_sampled("build", rss);
    assert_eq!(rig.decisions(&b1)[0].1, "admitted");
    assert_eq!(reservation(&rig.permit(&b1)), STATIC_BUILD);
    let key = first_key(rig, "BUILD");
    let one = rig.wait_samples(&key, 1);
    let digest = one["project_key"].as_str().unwrap();
    assert_eq!(digest.len(), 64);
    assert!(digest
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')));
    let os_arch = one["os_arch"].as_str().unwrap();
    assert_eq!(
        os_arch,
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    );
    assert_eq!(key, format!("BUILD|CARGO|{digest}|{os_arch}"));
    assert!(!key.contains('/') && !key.contains("project"), "{key}");
    assert_eq!(one["confidence"].as_f64(), Some(0.5));
    let peak_b1 = rig.peak(&b1).unwrap();
    assert!(one["p95_peak_rss_bytes"].as_u64().unwrap() >= peak_b1);

    // B2: one sample is below min_samples, so the estimate keeps the static
    // reservation and never raises concurrency: a Test that would fit beside
    // the learned CPU rate waits on the CPU budget.
    assert!(learned_cpu_millis(&one) < MAX_LEARNED_CPU, "{one}");
    let b2 = rig.spawn("build", rss, true);
    rig.wait_decision(&b2.job, "admit", "admitted");
    assert_eq!(rig.decisions(&b2.job)[0].1, "admitted");
    assert_eq!(reservation(&rig.permit(&b2.job)), STATIC_BUILD);
    let x = rig.spawn("test", MIB, true);
    rig.wait_decision(&x.job, "wait", "cpu_budget");
    assert!(rig.permit(&x.job).is_null());
    rig.wait_sampled(&b2, rss);
    b2.release();
    let b2 = b2.finish();
    rig.wait_sampled(&x, MIB);
    x.release();
    x.finish();
    let first = rig.wait_terminal_error(&b1);
    let second = rig.wait_terminal_error(&b2);
    let two = rig.wait_samples(&key, 2);
    let ewma = |before, next| (1.0 - EWMA_ALPHA) * before + EWMA_ALPHA * next;
    let expected_cpu = ewma(
        first["actual_cpu_core_seconds"].as_f64().unwrap(),
        second["actual_cpu_core_seconds"].as_f64().unwrap(),
    );
    assert!((two["ewma_cpu_core_seconds"].as_f64().unwrap() - expected_cpu).abs() < 1e-9);
    let expected_rss = ewma(peak_b1 as f64, rig.peak(&b2).unwrap() as f64);
    assert!((two["ewma_peak_rss_bytes"].as_f64().unwrap() - expected_rss).abs() < 1e-6);
    assert!(two["confidence"].as_f64().unwrap() >= 0.6, "{two}");
    // The Test's fold too: a job completing while OFF is never folded.
    let test = first_key(rig, "TEST");
    assert_eq!(test, key.replacen("BUILD|", "TEST|", 1));
    rig.wait_samples(&test, 1);

    // Learning OFF (AT-POL-03, POL-010): the Build is admitted statically
    // and, below, adds no statistics row or prediction error.
    rig.switch("learning.enabled", false);
    let b0 = rig.spawn("build", rss, true);
    rig.wait_sampled(&b0, rss);
    assert_eq!(reservation(&rig.permit(&b0.job)), STATIC_BUILD);
    let disabled = rig.wait_decision(&b0.job, "admit", "learning_disabled");
    assert_eq!(disabled["signature"], key.as_str());
    assert_eq!(
        rig.daemon.json(&["policy", "learning"])["learning_enabled"],
        false
    );
    b0.release();
    let b0 = b0.finish();
    assert_eq!(rig.stats(&key), two);
    assert!(rig.error(&b0).is_null());

    // ON again: the confident estimate replaces the static reservation;
    // memory is the P95, never the mean.
    rig.switch("learning.enabled", true);
    let b3 = rig.spawn("build", rss, true);
    let y = rig.spawn("test", MIB, true);
    let learned = rig.wait_decision(&b3.job, "admit", "learned_estimate");
    let p95 = two["p95_peak_rss_bytes"].as_u64().unwrap();
    let mean = two["ewma_peak_rss_bytes"].as_f64().unwrap();
    let (memory, cpu) = reservation(&rig.permit(&b3.job));
    assert_eq!(memory, p95);
    assert_ne!(memory as f64, mean);
    assert!(memory >= peak_b1.max(rig.peak(&b2).unwrap()));
    assert!((cpu as f64) < MAX_LEARNED_CPU, "learned CPU rate {cpu}");
    assert_eq!(
        learned["sample_count"], 2,
        "the OFF Build changed no estimate"
    );
    assert_eq!(learned["confidence_permille"], 666);
    assert_eq!(learned["p95_memory_bytes"], p95);
    assert_eq!(learned["reservation_memory_before_bytes"], 2 * GIB);
    assert_eq!(learned["reservation_memory_after_bytes"], p95);
    assert_eq!(learned["reservation_cpu_before_millis"], 2000);
    assert_eq!(learned["reservation_cpu_after_millis"], cpu);
    assert_eq!(learned["policy_version"], "arc-l1-learning-v1");
    // The learned reservation lets a Test run beside the Build.
    rig.wait_decision(&y.job, "admit", "admitted");
    assert_eq!(rig.permit(&b3.job)["state"], "ACTIVE");
    rig.wait_sampled(&b3, rss);
    rig.wait_sampled(&y, MIB);
    y.release();
    let grant_cpu = terminal::overlapping_native_build(rig, &b3, &key);
    b3.release();
    y.finish();
    let b3 = b3.finish();
    Pending {
        key,
        test,
        b0,
        b1,
        b3,
        p95,
        peak_b1,
        grant_cpu,
    }
}

/// Phase 1's jobs whose folds [`verify`] checks once they are recorded.
pub struct Pending {
    key: String,
    test: String,
    b0: String,
    b1: String,
    b3: String,
    p95: u64,
    peak_b1: u64,
    grant_cpu: f64,
}

/// The rest of phase 1, once the last completions are folded: learning
/// resumed, the OFF Build was never folded, MET-028 and the audit rows.
pub fn verify(rig: &Rig, pending: Pending) -> Keys {
    let Pending {
        key,
        test,
        b0,
        b1,
        b3,
        p95,
        peak_b1,
        grant_cpu,
    } = pending;
    // ON resumes updates on the next completed job; the OFF Build was
    // never folded (three samples: B1, B2, B3), and has no error row.
    let three = rig.wait_samples(&key, 3);
    assert!(rig.error(&b0).is_null());
    assert_eq!(
        rig.daemon.rows(&format!(
            "SELECT json_extract(process_tree_json,'$.terminal') AS t
             FROM job_meter_summaries WHERE job_id='{b0}'"
        ))[0]["t"],
        1,
        "the OFF Build's completion was observed"
    );
    rig.wait_samples(&test, 2);

    // MET-028: actual minus predicted per job, in bytes and percent.
    let static_error = rig.error(&b1);
    assert_eq!(static_error["basis"], "static");
    assert_eq!(static_error["predicted_peak_rss_bytes"], 2 * GIB);
    assert_eq!(static_error["actual_peak_rss_bytes"], peak_b1);
    let delta = peak_b1 as i64 - (2 * GIB) as i64;
    assert_eq!(static_error["rss_error_bytes"], delta);
    let percent = static_error["rss_error_percent"].as_f64().unwrap();
    assert!((percent - delta as f64 / (2 * GIB) as f64 * 100.0).abs() < 1e-9);
    assert!(static_error["predicted_cpu_core_seconds"].is_null());
    assert!(static_error["cpu_error_percent"].is_null());
    let learned_error = rig.wait_terminal_error(&b3);
    assert_eq!(learned_error["basis"], "learned");
    assert_eq!(learned_error["predicted_peak_rss_bytes"], p95);
    assert!(learned_error["actual_cpu_core_seconds"].as_f64().unwrap() > 0.0);
    let learned_peak = rig.peak(&b3).unwrap();
    assert_eq!(learned_error["actual_peak_rss_bytes"], learned_peak);
    assert_eq!(
        learned_error["rss_error_bytes"],
        learned_peak as i64 - p95 as i64
    );
    let learned_percent = (learned_peak as f64 - p95 as f64) / p95 as f64 * 100.0;
    assert!((learned_error["rss_error_percent"].as_f64().unwrap() - learned_percent).abs() < 1e-9);
    let read = rig.daemon.json(&["policy", "learning"]);
    assert_eq!(read["learning_enabled"], true);
    let row = |list: &str, field: &str, value: &str| {
        read[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e[field] == value)
            .unwrap()
            .clone()
    };
    let served = row("prediction_errors", "job_id", &b3);
    assert_eq!(served["basis"], "learned");
    assert_eq!(served["predicted_peak_rss_bytes"], p95);
    terminal::assert_grant_prediction(&learned_error, &served, grant_cpu);
    assert!((served["rss_error_percent"].as_f64().unwrap() - learned_percent).abs() < 1e-9);
    assert_eq!(served["rss_error_bytes"], learned_error["rss_error_bytes"]);
    let served = row("prediction_errors", "job_id", &b1);
    assert_eq!(served["basis"], "static");
    assert_eq!(served["predicted_peak_rss_bytes"], 2 * GIB);
    assert_eq!(served["actual_peak_rss_bytes"], peak_b1);
    assert_eq!(served["rss_error_bytes"], delta);
    assert!((served["rss_error_percent"].as_f64().unwrap() - percent).abs() < 1e-9);
    assert!(served["predicted_cpu_core_seconds"].is_null());
    assert!(served["cpu_error_percent"].is_null());
    let build = row("signatures", "signature", &key);
    assert_eq!(build["sample_count"], 3);
    assert!(build["ewma_duration_ms"].as_u64().unwrap() > 0);
    assert_eq!(build["p95_peak_rss_bytes"], three["p95_peak_rss_bytes"]);

    // POL-004: each learned value of the Build signature is audited with
    // before and after values, evidence and the policy version.
    let folds: Vec<Value> = rig
        .audits()
        .into_iter()
        .filter(|a| a["reason"] == "learned_estimate" && a["evidence"]["signature"] == key.as_str())
        .collect();
    assert!(folds.len() >= 3, "{folds:?}");
    let first = &folds[0]["evidence"];
    assert!(first["reservation_memory_before_bytes"].is_null());
    let first_p95 = first["p95_memory_bytes"].as_f64().unwrap();
    assert_eq!(
        first["reservation_memory_after_bytes"],
        (first_p95 * 1.5).ceil() as u64
    );
    let mut count = 0;
    for (n, fold) in folds.iter().enumerate() {
        let evidence = &fold["evidence"];
        let samples = evidence["sample_count"].as_u64().unwrap();
        if samples != count {
            assert_eq!(samples, count + 1);
            count = samples;
        }
        if n > 0 {
            assert_eq!(
                evidence["reservation_memory_before_bytes"],
                folds[n - 1]["evidence"]["reservation_memory_after_bytes"]
            );
            assert_eq!(
                evidence["reservation_cpu_before_millis"],
                folds[n - 1]["evidence"]["reservation_cpu_after_millis"]
            );
        }
        assert_eq!(evidence["policy_version"], "arc-l1-learning-v1");
        assert!(evidence["reservation_memory_after_bytes"]
            .as_u64()
            .is_some());
        assert!(evidence["confidence_permille"].as_u64().is_some());
    }
    assert_eq!(count, 3);
    Keys { build: key, test }
}
