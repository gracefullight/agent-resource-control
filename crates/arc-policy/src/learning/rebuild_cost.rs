//! Lane B (task-2b; POL-009): the learned rebuild cost of a Cache GC
//! candidate. Pure rules; storage (`arc_storage::learning::rebuild_cost`)
//! keeps the per-candidate statistics (`policy_rebuild_costs`) and the daemon
//! (`sweep::cache::rank`) orders with them.
//!
//! - **Learning**: each measured ARC-tracked job that produced the candidate
//!   (its managed birth) is one sample: its wall time (registration to exit)
//!   and Meter CPU. The estimate is the running mean of the samples.
//! - **Anomaly**: a producer that did not succeed is not a rebuild; the
//!   candidate returns to its static tier with `fallback_reason`
//!   `producer_not_succeeded` and its samples are cleared.
//! - **Confidence**: below `PolicyTuning::rebuild_cost_min_samples` samples
//!   the static SWP-023 tier applies.
//! - **Ordering** (under Disk Pressure only): each eligible candidate's cost
//!   is its learned rebuild CPU (else wall time) when confident, else the
//!   nominal cost of its static tier ([`nominal_wall_ms`], monotone in the
//!   tier, so with no learned value the static order is unchanged). A higher
//!   cost is removed later. Ordering never adds or removes a candidate.
use super::PolicyTuning;

/// `policy_rebuild_costs.fallback_reason` of a failed producer.
pub const PRODUCER_NOT_SUCCEEDED: &str = "producer_not_succeeded";

/// Nominal rebuild wall time of a static SWP-023 tier (1 light test cache,
/// 2 build output, 3 heavy compiled output, 4 shared dependency cache).
pub fn nominal_wall_ms(tier: u64) -> u64 {
    match tier {
        0 | 1 => 10_000,
        2 => 60_000,
        3 => 300_000,
        _ => 900_000,
    }
}

/// One candidate's learned statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Learned {
    pub sample_count: u64,
    pub wall_ms: Option<u64>,
    pub cpu_millis: Option<u64>,
}

/// One producing job's measured cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub wall_ms: u64,
    pub cpu_millis: Option<u64>,
    pub succeeded: bool,
}

fn mean(previous: Option<u64>, count: u64, value: u64) -> u64 {
    let previous = previous.unwrap_or(value) as u128;
    ((previous * u128::from(count) + u128::from(value)) / u128::from(count + 1)) as u64
}

/// Fold one sample. `Err` is the anomaly: the statistics reset and the
/// candidate falls back to its static tier.
pub fn fold(learned: Learned, sample: Sample) -> Result<Learned, &'static str> {
    if !sample.succeeded {
        return Err(PRODUCER_NOT_SUCCEEDED);
    }
    let count = learned.sample_count;
    Ok(Learned {
        sample_count: count + 1,
        wall_ms: Some(mean(learned.wall_ms, count, sample.wall_ms)),
        cpu_millis: match (learned.cpu_millis, sample.cpu_millis) {
            (previous, Some(cpu)) => Some(mean(previous, count, cpu)),
            (previous, None) => previous,
        },
    })
}

/// Confidence in [0, 1]: 1 at `rebuild_cost_min_samples`.
pub fn confidence(sample_count: u64, tuning: &PolicyTuning) -> f64 {
    let min = tuning.rebuild_cost_min_samples.max(1) as f64;
    (sample_count as f64 / min).min(1.0)
}

/// The learned cost that orders cleanup, when confident: the measured CPU
/// of the rebuild (core-milliseconds), else its wall time.
pub fn applied(learned: &Learned, tuning: &PolicyTuning) -> Option<u64> {
    (learned.sample_count >= u64::from(tuning.rebuild_cost_min_samples.max(1)))
        .then_some(learned.cpu_millis.or(learned.wall_ms))
        .flatten()
}

/// The ordering cost of one candidate: learned when applied, else nominal.
pub fn cost(tier: u64, learned: Option<u64>) -> u64 {
    learned.unwrap_or_else(|| nominal_wall_ms(tier))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(wall_ms: u64, cpu: Option<u64>) -> Sample {
        Sample {
            wall_ms,
            cpu_millis: cpu,
            succeeded: true,
        }
    }

    #[test]
    fn samples_fold_into_a_running_mean_and_a_failed_producer_is_an_anomaly() {
        let one = fold(Learned::default(), ok(100, Some(40))).unwrap();
        assert_eq!(
            one,
            Learned {
                sample_count: 1,
                wall_ms: Some(100),
                cpu_millis: Some(40)
            }
        );
        let two = fold(one, ok(300, None)).unwrap();
        assert_eq!(
            (two.sample_count, two.wall_ms, two.cpu_millis),
            (2, Some(200), Some(40))
        );
        let failed = Sample {
            succeeded: false,
            ..ok(5, None)
        };
        assert_eq!(fold(two, failed), Err(PRODUCER_NOT_SUCCEEDED));
    }

    #[test]
    fn low_confidence_keeps_the_static_tier_and_nominal_costs_keep_the_static_order() {
        let tuning = PolicyTuning {
            rebuild_cost_min_samples: 2,
            ..PolicyTuning::default()
        };
        let one = fold(Learned::default(), ok(100, None)).unwrap();
        assert_eq!(applied(&one, &tuning), None);
        assert_eq!(confidence(1, &tuning), 0.5);
        let two = fold(one, ok(100, None)).unwrap();
        assert_eq!(
            applied(&two, &tuning),
            Some(100),
            "wall when CPU is unknown"
        );
        let measured = fold(two, ok(100, Some(40))).unwrap();
        assert_eq!(applied(&measured, &tuning), Some(40), "CPU when measured");
        assert_eq!(confidence(2, &tuning), 1.0);
        let costs: Vec<u64> = (1..=4).map(|tier| cost(tier, None)).collect();
        assert!(costs.windows(2).all(|pair| pair[0] < pair[1]), "{costs:?}");
        assert_eq!(cost(1, Some(7)), 7);
    }
}
