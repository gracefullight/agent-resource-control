//! POL-005 item 1: isolate swap growth and lower throughput in the Normal
//! pressure rounds of AT-POL-01. Test and Typecheck have distinct signatures
//! and share the real Meter's active cadence with the Build and Lint jobs.

use crate::{
    policy_daemon::eventually,
    rig::{sampled, Launch, Rig},
    MIB, TEST, TYPECHECK,
};
use serde_json::Value;
use std::ops::RangeInclusive;

const TEST_COMMAND: &[&str] = &["gradle", "test"];
const TYPECHECK_COMMAND: &[&str] = &["tsc", "--noEmit"];
pub(super) const SWAP_GROWTH: u64 = 64 * MIB;

pub(super) struct QueuedTraining {
    test: Launch,
    typecheck: Launch,
}

pub(super) struct Training {
    tests: [Launch; 2],
    first_solo: Launch,
}

impl Training {
    /// Give the first Test and Typecheck real grants before pausing admission.
    pub(super) fn queue(rig: &Rig, typecheck: Launch, lint: &Launch) -> QueuedTraining {
        let test = rig.launch(TEST_COMMAND);
        rig.together(
            [&test, &typecheck, lint],
            "the first Test, Typecheck and Lint holding permits",
            |_, j| j["state"] == "RUNNING" && j["active_permit"] == 1,
        );
        QueuedTraining { test, typecheck }
    }

    /// Release all seven seeds together. The solo Typecheck can supply its
    /// baseline while the daemon finalizes the clean runs.
    pub(super) fn finish_first_sample(
        self,
        rig: &Rig,
        builds: [&Launch; 2],
        lint_seed: &Launch,
        floor: &Launch,
    ) -> (SampledTraining, Vec<Value>) {
        let [a, b, lint, test_a, test_b, first_solo, _] = rig.together(
            [
                builds[0],
                builds[1],
                lint_seed,
                &self.tests[0],
                &self.tests[1],
                &self.first_solo,
                floor,
            ],
            "the clean Build, Lint, Test and solo Typecheck seed samples",
            |i, job| {
                if i == 6 {
                    return job["state"] == "RUNNING" && job["active_permit"] == 0;
                }
                normal_sample(job, 0, 0)
                    && match i {
                        3 | 4 => job["overlap"] == 2,
                        5 => job["overlap"] == 1,
                        _ => true,
                    }
            },
        );
        let builds_and_lint = vec![a, b, lint];
        let tests = [test_a, test_b];
        for job in builds_and_lint.iter().chain(&tests) {
            rig.release_sample(job, 0, 0);
        }
        let first_solo = release_solo(rig, self.first_solo, &first_solo);
        let second_solo = rig.launch(TYPECHECK_COMMAND);
        wait_pair(self.tests);
        (
            SampledTraining {
                tests: tests.map(|job| job["id"].clone()),
                first_solo,
                second_solo,
            },
            builds_and_lint,
        )
    }
}

impl QueuedTraining {
    /// The caller has paused the Governor. A second seed for each signature
    /// and any queued seed can start unreserved with the Build.
    pub(super) fn start(self, rig: &Rig) -> Training {
        let tests = [self.test, rig.launch(TEST_COMMAND)];
        Training {
            tests,
            first_solo: self.typecheck,
        }
    }
}

pub(super) struct SampledTraining {
    tests: [Value; 2],
    first_solo: Value,
    second_solo: Launch,
}

impl SampledTraining {
    pub(super) fn start_trials(self, rig: &Rig) -> PreparedTrials {
        rig.finalized_all(&self.tests.each_ref());
        assert_grown(rig, TEST);
        PreparedTrials {
            tests: [rig.launch(TEST_COMMAND), rig.launch(TEST_COMMAND)],
            first_solo: self.first_solo,
            second_solo: self.second_solo,
        }
    }
}

pub(super) struct PreparedTrials {
    tests: [Launch; 2],
    first_solo: Value,
    second_solo: Launch,
}

impl PreparedTrials {
    /// Sample the solo Typecheck and both Tests at Normal pressure and
    /// zero swap. Release the solo job on its first sample.
    pub(super) fn observe_zero(self, rig: &Rig) -> SwapTrial {
        let job = rig.until(&self.second_solo, "a sampled solo Typecheck", |j| {
            sampled(j) && j["samples"].is_u64()
        });
        let second_solo = release_solo(rig, self.second_solo, &job);
        rig.together(self.tests.each_ref(), "the Test swap baselines", |_, j| {
            normal_sample(j, 0, 0) && j["overlap"] == 2
        });
        let first_duration = duration(rig, &self.first_solo);
        let second_duration = duration(rig, &second_solo);
        assert!(first_duration > 0 && second_duration > 0);
        rig.finalized_all(&[&self.first_solo, &second_solo]);
        assert_grown(rig, TYPECHECK);
        SwapTrial {
            tests: self.tests,
            serial_duration: 2 * (first_duration + second_duration).div_ceil(2),
        }
    }
}

pub(super) struct SwapTrial {
    tests: [Launch; 2],
    serial_duration: u64,
}

impl SwapTrial {
    pub(super) fn finish<T>(
        self,
        rig: &Rig,
        capped: Launch,
        prepare_warning: impl FnOnce() -> T,
    ) -> (CompletedTrials, Value, T) {
        // The held Tests see swap growth from zero. Both Typechecks start
        // after the increase, so their separate throughput trial has flat
        // swap. Both trials share this Normal-pressure Meter pass.
        let typechecks = [rig.launch(TYPECHECK_COMMAND), rig.launch(TYPECHECK_COMMAND)];
        let [test_a, test_b, a, b, capped_job] = rig.together(
            [
                &self.tests[0],
                &self.tests[1],
                &typechecks[0],
                &typechecks[1],
                &capped,
            ],
            "the swap-only and throughput-only overlapping pairs",
            |i, j| {
                normal_sample(j, if i < 2 { 0 } else { SWAP_GROWTH }, SWAP_GROWTH)
                    && (if i < 4 {
                        j["overlap"] == 2
                    } else {
                        j["overlap"] == 1
                    })
            },
        );
        let tests = [test_a, test_b].map(|job| {
            rig.release_sample(&job, 0, 0);
            job["id"].clone()
        });

        // Size the remaining stub workload from each recorded overlapping
        // sample. The stub can finish between Meter passes, and the real
        // completion durations independently prove the throughput loss.
        let typecheck_ids = [a, b].map(|job| {
            let sampled_duration = timing(rig, &job["id"])["sampled_duration"]
                .as_u64()
                .unwrap();
            let extra_work_ms = (self.serial_duration + 1).saturating_sub(sampled_duration);
            rig.release_sample(&job, 0, extra_work_ms);
            job["id"].clone()
        });
        rig.release_sample(&capped_job, 0, 0);
        assert_eq!(capped.wait().code(), Some(0));
        let warning = prepare_warning();
        wait_pair(typechecks);
        wait_pair(self.tests);
        eventually(
            "both signal pairs recorded as SUCCEEDED before Warning",
            || rig.jobs(),
            |jobs| {
                tests.iter().chain(&typecheck_ids).all(|id| {
                    jobs.iter()
                        .any(|job| job["id"] == *id && job["state"] == "SUCCEEDED")
                })
            },
        );

        (
            CompletedTrials {
                tests,
                typechecks: typecheck_ids,
                serial_duration: self.serial_duration,
            },
            capped_job,
            warning,
        )
    }
}

pub(super) struct CompletedTrials {
    tests: [Value; 2],
    typechecks: [Value; 2],
    serial_duration: u64,
}

impl CompletedTrials {
    pub(super) fn assert_shrinks(self, rig: &Rig) {
        rig.finalized_all(
            &self
                .tests
                .iter()
                .chain(&self.typechecks)
                .collect::<Vec<_>>(),
        );
        let jobs = rig.jobs();
        for (ids, signature, first_swap, sample_count) in [
            (&self.tests, TEST, 0, 3..=4),
            (&self.typechecks, TYPECHECK, SWAP_GROWTH, 3..=4),
        ] {
            for id in ids {
                let job = jobs.iter().find(|j| j["id"] == *id).unwrap();
                assert_eq!(job["state"], "SUCCEEDED", "{job}");
                assert_eq!(job["overlap"], 2, "{job}");
                assert_eq!(job["pressure"], "normal", "{job}");
                assert_eq!(job["first_swap"], first_swap, "{job}");
                assert_eq!(job["swap"], SWAP_GROWTH, "{job}");
            }
            assert_shrunk(rig, signature, sample_count);
        }

        // All four Test observations are from overlapping jobs. There is
        // no successful solo Test run to supply a throughput baseline.
        let (_, tests) = rig.adaptive_state(TEST);
        assert_eq!(tests.len(), 4, "{tests:?}");
        assert!(tests.iter().all(|j| j["max_overlap"] == 2), "{tests:?}");
        let (_, typechecks) = rig.adaptive_state(TYPECHECK);
        assert_eq!(typechecks.len(), 4, "{typechecks:?}");
        assert_eq!(
            typechecks
                .iter()
                .filter(|job| job["max_overlap"] == 1)
                .count(),
            2,
            "{typechecks:?}"
        );
        for id in &self.typechecks {
            assert!(duration(rig, id) > self.serial_duration, "Typecheck {id}");
        }
    }
}

fn normal_sample(job: &Value, first_swap: u64, last_swap: u64) -> bool {
    sampled(job)
        && job["pressure"] == "normal"
        && job["first_swap"] == first_swap
        && job["swap"] == last_swap
}

fn wait_pair(pair: [Launch; 2]) {
    for launch in pair {
        assert_eq!(launch.wait().code(), Some(0));
    }
}

fn release_solo(rig: &Rig, launch: Launch, job: &Value) -> Value {
    let id = job["id"].clone();
    rig.release_sample(job, 0, 0);
    assert_eq!(launch.wait().code(), Some(0));
    assert_solo(&completed_solo(rig, &id));
    id
}

fn completed_solo(rig: &Rig, id: &Value) -> Value {
    eventually(
        "the solo Typecheck recorded as SUCCEEDED",
        || rig.jobs().into_iter().find(|j| &j["id"] == id).unwrap(),
        |row| row["state"] == "SUCCEEDED",
    )
}

fn assert_solo(row: &Value) {
    assert_eq!(row["overlap"], 1, "{row}");
    assert_eq!(row["pressure"], "normal", "{row}");
    assert_eq!(row["first_swap"], 0, "{row}");
    assert_eq!(row["swap"], 0, "{row}");
}

fn timing(rig: &Rig, id: &Value) -> Value {
    rig.rows(&format!(
        "SELECT j.finished_at-j.started_at AS completed_duration,
                    (SELECT MAX(CAST(timestamp_ns AS INTEGER)) / 1000000
                     FROM resource_samples WHERE job_id=j.id) - j.started_at AS sampled_duration
             FROM jobs j WHERE j.id='{}'",
        id.as_str().unwrap()
    ))
    .pop()
    .unwrap()
}

fn duration(rig: &Rig, id: &Value) -> u64 {
    timing(rig, id)["completed_duration"].as_u64().unwrap()
}

fn assert_grown(rig: &Rig, signature: &str) {
    let w = rig.window(signature).unwrap();
    assert_eq!(w["window"], 2, "{w}");
    assert_eq!(w["version"], 2, "{w}");
    assert_eq!(w["last_reason"], "window_grown", "{w}");
}

fn assert_shrunk(rig: &Rig, signature: &str, sample_count: RangeInclusive<u64>) {
    let window = rig.window(signature).unwrap();
    assert_eq!(window["previous_window"], 2, "{window}");
    assert_eq!(window["window"], 1, "{window}");
    assert_eq!(window["version"], 3, "{window}");
    assert_eq!(window["last_reason"], "window_shrunk", "{window}");
    assert!(window["fallback_reason"].is_null(), "{window}");

    let audits = rig.audits(signature);
    assert_eq!(audits.len(), 2, "{audits:?}");
    assert_eq!(audits[0]["reason"], "window_grown");
    assert_eq!(audits[1]["reason"], "window_shrunk");
    let evidence = &audits[1]["evidence"];
    assert_eq!(evidence["signature"], window["signature"]);
    assert_eq!(evidence["window_before"], 2);
    assert_eq!(evidence["window_after"], 1);
    assert_eq!(evidence["pressure"], "normal");
    assert_eq!(evidence["confidence_permille"], 1000);
    assert!(
        sample_count.contains(&evidence["sample_count"].as_u64().unwrap()),
        "{evidence}"
    );
    assert_eq!(evidence["policy_version"], "arc-l1-learning-v1");
    assert!(evidence["fallback_reason"].is_null(), "{evidence}");
}
