//! Native-report and grant-attribution assertions for the sampled scenario.
//! A pause in the existing swap input lets a same-signature Build finish
//! between process-tree samples, while the original grant is still active.
use crate::{
    policy_daemon::eventually,
    rig::{Rig, Run, Spawn, EWMA_ALPHA, MIB},
};
use serde_json::Value;
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
};

struct SwapPublication {
    control: PathBuf,
    original: PathBuf,
    writer: Option<File>,
}

impl SwapPublication {
    fn pause(root: &Path) -> Self {
        let mut pause = Self {
            control: root.join("swap"),
            original: root.join("swap.original"),
            writer: None,
        };
        fs::hard_link(&pause.control, &pause.original).unwrap();
        let fifo = root.join("swap.fifo");
        let path = CString::new(fifo.as_os_str().as_bytes()).unwrap();
        // SAFETY: `path` is a live NUL-terminated name inside the test fixture.
        let created = unsafe { libc::mkfifo(path.as_ptr(), 0o600) };
        assert_eq!(created, 0, "{}", io::Error::last_os_error());
        fs::rename(fifo, &pause.control).unwrap();
        let mut writer = eventually(
            "the Meter opened the swap fixture input",
            || match OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&pause.control)
            {
                Ok(writer) => Some(writer),
                Err(error) if error.raw_os_error() == Some(libc::ENXIO) => None,
                Err(error) => panic!("open swap fixture FIFO: {error}"),
            },
            Option::is_some,
        )
        .unwrap();
        // The source parses this valid decimal sample on EOF. Keep the write
        // endpoint owned here until the short job has completed.
        writer.write_all(b"0").unwrap();
        pause.writer = Some(writer);
        pause
    }
}

impl Drop for SwapPublication {
    fn drop(&mut self) {
        let restored = fs::rename(&self.original, &self.control);
        drop(self.writer.take());
        if !std::thread::panicking() {
            restored.unwrap();
        }
    }
}

pub fn overlapping_native_build(rig: &mut Rig, held: &Run, key: &str) -> f64 {
    assert_eq!(rig.state(&held.job), "RUNNING");
    assert_eq!(rig.permit(&held.job)["state"], "ACTIVE");
    let before = rig.stats(key);
    let grant_cpu = before["ewma_cpu_core_seconds"].as_f64().unwrap();
    assert!(grant_cpu > 0.0);
    let admission = rig.wait_decision(&held.job, "admit", "learned_estimate");
    assert_close(&admission["admission_cpu_core_seconds"], grant_cpu);

    let pause = SwapPublication::pause(&rig.daemon.fixture.root);
    // The existing pause switch allows this separate, unreserved Build to
    // overlap the granted Build even with the class window fixed at one.
    governor(rig, "pause");
    let run = rig.spawn_with(Spawn {
        cpu_millis: 100,
        ..Spawn::new("build", MIB, true)
    });
    eventually(
        "the overlapping Build attached its native child",
        || rig.state(&run.job),
        |state| state == "RUNNING",
    );
    assert!(rig.permit(&run.job).is_null());
    governor(rig, "resume");
    run.release();
    let job = run.finish();
    let rows = rig.daemon.rows(&format!(
        "SELECT process_tree_json, json_extract(report_json,'$.cpu_core_seconds.total') AS cpu,
                round(json_extract(report_json,'$.run_elapsed.seconds') * 1000.0) AS elapsed_ms
         FROM job_meter_summaries WHERE job_id='{job}'"
    ));
    let report = &rows[0];
    assert!(report["process_tree_json"].is_null(), "{report}");
    let waited_cpu = report["cpu"].as_f64().unwrap();
    assert!(waited_cpu > 0.0);
    let duration_ms = report["elapsed_ms"].as_f64().unwrap();
    drop(pause);

    let error = rig.error(&job);
    assert_eq!(error["basis"], "static", "{error}");
    assert_eq!(error["signature_key"], key);
    assert_close(&error["actual_cpu_core_seconds"], waited_cpu);
    assert!(error["actual_peak_rss_bytes"].is_null());
    assert!(error["rss_error_bytes"].is_null());
    let read = rig.daemon.json(&["policy", "learning"]);
    let served = prediction_error(&read, &job);
    assert_eq!(served["basis"], "static");
    assert_eq!(served["signature"], key);
    assert_close(&served["actual_cpu_core_seconds"], waited_cpu);
    assert!(served["actual_peak_rss_bytes"].is_null());
    assert!(served["rss_error_bytes"].is_null());
    let signature = read["signatures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|signature| signature["signature"] == key)
        .unwrap();
    assert_eq!(signature["sample_count"], before["sample_count"]);
    assert_eq!(
        signature["p95_peak_rss_bytes"],
        before["p95_peak_rss_bytes"]
    );
    let after_cpu = EWMA_ALPHA * waited_cpu + (1.0 - EWMA_ALPHA) * grant_cpu;
    assert!((after_cpu - grant_cpu).abs() > 1e-6);
    assert_close(&signature["ewma_cpu_core_seconds"], after_cpu);
    assert_close(&rig.stats(key)["ewma_cpu_core_seconds"], after_cpu);
    let before_duration = before["ewma_duration_ms"].as_f64().unwrap();
    assert_close(
        &signature["ewma_duration_ms"],
        (EWMA_ALPHA * duration_ms + (1.0 - EWMA_ALPHA) * before_duration).round(),
    );
    assert_eq!(rig.state(&held.job), "RUNNING");
    assert_eq!(rig.permit(&held.job)["state"], "ACTIVE");
    grant_cpu
}

pub fn assert_grant_prediction(stored: &Value, served: &Value, grant_cpu: f64) {
    let actual = stored["actual_cpu_core_seconds"].as_f64().unwrap();
    let percent = (actual - grant_cpu) / grant_cpu * 100.0;
    for row in [stored, served] {
        assert_eq!(row["basis"], "learned");
        assert_close(&row["predicted_cpu_core_seconds"], grant_cpu);
        assert_close(&row["actual_cpu_core_seconds"], actual);
        assert_close(&row["cpu_error_percent"], percent);
    }
}

fn governor(rig: &Rig, action: &str) {
    let reply = rig.daemon.json(&["daemon", action]);
    assert_eq!(reply["status"], "COMMITTED", "{reply}");
    assert_eq!(reply["switch"]["enabled"], action == "resume", "{reply}");
}

fn prediction_error<'a>(read: &'a Value, job: &str) -> &'a Value {
    read["prediction_errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|error| error["job_id"] == job)
        .unwrap_or_else(|| panic!("no prediction error for {job}: {read}"))
}

fn assert_close(observed: &Value, expected: f64) {
    let actual = observed
        .as_f64()
        .unwrap_or_else(|| panic!("expected {expected}, got {observed}"));
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}
