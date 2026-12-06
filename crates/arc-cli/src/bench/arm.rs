//! One bench arm: the probe starts, the workload runs N times in order, and
//! the arm ends when both have finished. OFF runs the workload directly;
//! ON runs built `arcctl exec -- <workload>` (this executable), so the run
//! goes through the user's path and the real daemon. Every run is counted:
//! a non-zero or signalled run stays in `exit_codes` and out of `completed`.
use super::{probe, tuning::Tuning, workload};
use arc_ipc::meter::responsiveness::{Arm, ArmSummary, LatencySample, RecordBatch};
use std::{ffi::OsString, time::Instant};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ArmOutcome {
    pub(super) summary: ArmSummary,
    pub(super) samples: Vec<LatencySample>,
    pub(super) tree_peak_rss_bytes: Option<u64>,
    pub(super) tree_readings: u32,
}

impl ArmOutcome {
    /// The one `meter.responsiveness.record` batch of this arm.
    pub(super) fn batch(&self, run_id: &str, arm: Arm) -> RecordBatch {
        RecordBatch {
            run_id: run_id.to_owned(),
            arm,
            samples: self.samples.clone(),
            summary: self.summary.clone(),
        }
    }
}

/// The argv of one run in `arm`.
fn command(arm: Arm, program: &OsString, rest: &[OsString]) -> Result<Vec<OsString>, String> {
    Ok(match arm {
        Arm::Off => std::iter::once(program.clone())
            .chain(rest.iter().cloned())
            .collect(),
        Arm::On => {
            let arcctl = std::env::current_exe().map_err(|_| {
                "BENCH_FAILED\nCould not locate this arcctl for the ON arm. Run the bench from an installed arcctl.".to_owned()
            })?;
            [arcctl.into_os_string(), "exec".into(), "--".into()]
                .into_iter()
                .chain(std::iter::once(program.clone()))
                .chain(rest.iter().cloned())
                .collect()
        }
    })
}

pub(super) fn run(
    arm: Arm,
    runs: u32,
    program: &OsString,
    rest: &[OsString],
    tuning: Tuning,
) -> Result<ArmOutcome, String> {
    let argv = command(arm, program, rest)?;
    let probe = probe::start(tuning)
        .map_err(|_| "BENCH_FAILED\nCould not start the responsiveness probe.".to_owned())?;
    let started = Instant::now();
    let mut outcomes = Vec::with_capacity(runs as usize);
    for _ in 0..runs {
        match workload::run_once(&argv[0], &argv[1..]) {
            Ok(outcome) => outcomes.push(outcome),
            Err(message) => {
                let _ = probe.join();
                return Err(message);
            }
        }
    }
    let wall_ms = started.elapsed().as_millis() as u64;
    let samples = probe
        .join()
        .map_err(|_| "BENCH_FAILED\nThe responsiveness probe stopped unexpectedly.".to_owned())?;
    let max = |values: &mut dyn Iterator<Item = Option<u64>>| values.flatten().max();
    Ok(ArmOutcome {
        summary: ArmSummary {
            runs,
            completed: outcomes.iter().filter(|o| o.exit_code == Some(0)).count() as u32,
            exit_codes: outcomes.iter().map(|o| o.exit_code).collect(),
            wall_ms,
            cpu_core_seconds: outcomes.iter().map(|o| o.cpu_core_seconds).sum(),
            peak_rss_bytes: max(&mut outcomes.iter().map(|o| o.rusage_peak_rss_bytes)),
        },
        samples,
        tree_peak_rss_bytes: max(&mut outcomes.iter().map(|o| o.tree_peak_rss_bytes)),
        tree_readings: outcomes.iter().map(|o| o.tree_readings).sum(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn every_run_is_counted_and_the_probe_takes_its_samples() {
        let tuning = Tuning {
            interval: Duration::from_millis(1),
            samples: 4,
        };
        let rest = ["-c".into(), "exit 5".into()];
        let outcome = run(Arm::Off, 3, &"/bin/sh".into(), &rest, tuning).unwrap();
        assert_eq!(outcome.summary.runs, 3);
        assert_eq!(outcome.summary.completed, 0);
        assert_eq!(outcome.summary.exit_codes, [Some(5); 3]);
        assert_eq!(outcome.samples.len(), 4);
        assert!(outcome.batch("r-1", Arm::Off).is_valid());
        let on = command(Arm::On, &"cargo".into(), &["test".into()]).unwrap();
        assert_eq!(&on[1..], ["exec", "--", "cargo", "test"]);
    }
}
