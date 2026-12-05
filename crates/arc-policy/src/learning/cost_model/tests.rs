use super::*;

const MIB: u64 = 1024 * 1024;

fn tuning() -> PolicyTuning {
    PolicyTuning {
        min_samples: 2,
        confidence_threshold: 0.6,
        ..PolicyTuning::default()
    }
}

fn job(peak: u64, cpu: f64, duration_ms: u64) -> Observation {
    Observation {
        cpu_core_seconds: Some(cpu),
        peak_rss_bytes: Some(peak),
        duration_ms: Some(duration_ms),
    }
}

#[test]
fn bucket_edges_are_geometric_increasing_and_end_at_the_maximum() {
    let tuning = PolicyTuning::default();
    let last = tuning.histogram_buckets as usize - 1;
    assert_eq!(bucket_edge(last, &tuning), tuning.histogram_max_bytes);
    for index in 1..=last {
        let (low, high) = (bucket_edge(index - 1, &tuning), bucket_edge(index, &tuning));
        assert!(low < high, "{index}");
        let ratio = high as f64 / low as f64;
        assert!((ratio - 2f64.sqrt()).abs() < 0.01, "{index}: {ratio}");
    }
    for bytes in [1, 8 * MIB, 8 * MIB + 1, 3 * 1024 * MIB] {
        let bucket = bucket_of(bytes, &tuning);
        assert!(bytes <= bucket_edge(bucket, &tuning));
        assert!(bucket == 0 || bytes > bucket_edge(bucket - 1, &tuning));
    }
    assert_eq!(bucket_of(u64::MAX, &tuning), last);
}

/// SRS 11.4: the EWMA folds `α·observed + (1-α)·previous`; the memory
/// estimate is the P95 bucket edge, never the mean; an unobserved value
/// leaves its EWMA unchanged and adds no histogram sample.
#[test]
fn the_ewma_follows_alpha_and_the_memory_estimate_is_the_p95_not_the_mean() {
    let tuning = tuning();
    let mut stats = CostStats::empty(&tuning);
    assert_eq!(stats.p95_bytes(&tuning), None);
    assert_eq!(stats.confidence(&tuning), 0.0);
    stats.fold(job(10 * MIB, 1.0, 1000), &tuning);
    stats.fold(job(20 * MIB, 3.0, 2000), &tuning);
    let alpha = tuning.ewma_alpha;
    let expect = |a: f64, b: f64| alpha * b + (1.0 - alpha) * a;
    assert_eq!(stats.sample_count, 2);
    assert_eq!(stats.ewma_cpu_core_seconds, Some(expect(1.0, 3.0)));
    assert_eq!(stats.ewma_duration_ms, Some(expect(1000.0, 2000.0)));
    let mean = expect(10.0 * MIB as f64, 20.0 * MIB as f64);
    assert_eq!(stats.ewma_peak_rss_bytes, Some(mean));
    let p95 = stats.p95_bytes(&tuning).unwrap();
    assert_eq!(p95, bucket_edge(bucket_of(20 * MIB, &tuning), &tuning));
    assert!(p95 >= 20 * MIB && (p95 as f64) < 20.0 * MIB as f64 * 1.42);
    assert_ne!(p95 as f64, mean);
    assert_eq!(stats.memory_estimate_bytes(&tuning), Some(p95));

    let before = stats.clone();
    stats.fold(Observation::default(), &tuning);
    assert_eq!(stats, before);
}

/// SRS 11.4 and 11.6: below `min_samples` the estimate carries the
/// uncertainty penalty and no reservation is proposed; at the minimum and
/// the confidence threshold the P95 replaces the static memory and the EWMA
/// CPU rate the static CPU, both within the budget.
#[test]
fn a_low_confidence_estimate_is_penalized_and_never_replaces_the_static_reservation() {
    let tuning = tuning();
    let fixed = Resources {
        cpu_millis: 2000,
        memory_bytes: 2048 * MIB,
    };
    let budget = Resources {
        cpu_millis: 2000,
        memory_bytes: 4096 * MIB,
    };
    let mut stats = CostStats::empty(&tuning);
    stats.fold(job(30 * MIB, 0.5, 1000), &tuning);
    let p95 = stats.p95_bytes(&tuning).unwrap();
    assert!(!stats.is_confident(&tuning));
    assert_eq!(stats.confidence_permille(&tuning), 500);
    assert_eq!(
        stats.memory_estimate_bytes(&tuning),
        Some((p95 as f64 * tuning.uncertainty_penalty).ceil() as u64)
    );
    assert_eq!(stats.reservation(fixed, budget, &tuning), None);

    stats.fold(job(30 * MIB, 0.5, 1000), &tuning);
    assert!(stats.is_confident(&tuning));
    assert_eq!(stats.confidence_permille(&tuning), 666);
    let cpu = stats.cpu_millis().unwrap();
    assert!((500..=501).contains(&cpu), "{cpu}");
    assert_eq!(
        stats.reservation(fixed, budget, &tuning),
        Some(Resources {
            cpu_millis: cpu,
            memory_bytes: p95
        })
    );
    let strict = PolicyTuning {
        confidence_threshold: 0.9,
        ..tuning
    };
    assert_eq!(stats.reservation(fixed, budget, &strict), None);

    let mut huge = CostStats::empty(&tuning);
    for _ in 0..2 {
        huge.fold(job(u64::MAX, 50.0, 1000), &tuning);
    }
    assert_eq!(
        huge.reservation(fixed, budget, &tuning),
        Some(budget),
        "learned values stay within the budget"
    );
}

#[test]
fn the_histogram_stays_bounded_and_restarts_when_the_tuning_changes() {
    let tuning = tuning();
    let mut stats = CostStats::empty(&tuning);
    for _ in 0..=HISTOGRAM_CAP {
        stats.fold(job(MIB, 0.0, 1), &tuning);
    }
    assert!(stats.histogram.iter().sum::<u64>() <= HISTOGRAM_CAP);
    assert_eq!(stats.sample_count, HISTOGRAM_CAP + 1);
    let unknown_rate = CostStats {
        ewma_duration_ms: Some(0.0),
        ..stats.clone()
    };
    assert_eq!(unknown_rate.cpu_millis(), None);

    let coarse = PolicyTuning {
        histogram_buckets: 4,
        ..tuning
    };
    assert_eq!(stats.p95_bytes(&coarse), None);
    assert_eq!(stats.confidence(&coarse), 0.0);
    stats.fold(job(MIB, 0.0, 1), &coarse);
    assert_eq!(stats.histogram.len(), 4);
    assert_eq!(stats.histogram.iter().sum::<u64>(), 1);
}
