//! Success/failure baselines and managed comparison; shared recovery remains shared.
//!
//! The four direct SwiftPM baselines are daemon-independent. They run once per
//! test process, outside the daemon fixture lock, in a private fixture
//! directory, and each pool lease is released and reset as soon as its
//! evidence is captured. `swift_offline_native_readiness` and the managed
//! comparisons read the same captured evidence.
use super::{projects::*, tools::Tools, *};
use crate::suite::{entered, permit_history, terminal, write, Run};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Output, Stdio},
    sync::OnceLock,
};

const CASES: [(Form, bool); 4] = [
    (Form::SwiftBuild, false),
    (Form::SwiftBuild, true),
    (Form::SwiftTest, false),
    (Form::SwiftTest, true),
];

/// One completed direct baseline: argv, exit and streams, the normalized
/// native record, the native child identity and its preserved diagnostics.
pub struct Baseline {
    pub form: Form,
    pub fail: bool,
    pub argv: Vec<String>,
    pub output: Output,
    pub record: Value,
    pub native_child: Value,
    diagnostics: Vec<(PathBuf, Vec<u8>)>,
}

impl Baseline {
    fn name(&self) -> String {
        format!("direct-{}-{}", self.form.id(), self.fail)
    }

    /// Keep the baseline diagnostics with the managed case. Its artifacts are
    /// removed only by `case.done()`, so a later comparison failure retains them.
    fn preserve_into(&self, directory: &Path) {
        let destination = directory.join(self.name());
        for (relative, bytes) in &self.diagnostics {
            let path = destination.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        write(&destination.join("direct-stdout"), &self.output.stdout);
        write(&destination.join("direct-stderr"), &self.output.stderr);
        write(
            &destination.join("baseline.json"),
            serde_json::to_vec(
                &json!({"argv":self.argv,"exitCode":self.output.status.code(),
                "record":self.record,"nativeChild":self.native_child}),
            )
            .unwrap(),
        );
    }
}

/// Process-wide direct baselines. A failure is reported to every reader.
pub fn baselines() -> &'static [Baseline] {
    static SHARED: OnceLock<Result<Vec<Baseline>, String>> = OnceLock::new();
    let shared = SHARED.get_or_init(|| {
        std::panic::catch_unwind(run_baselines).map_err(|panic| {
            panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_else(|| "non-string panic".to_owned())
        })
    });
    match shared {
        Ok(baselines) => baselines,
        Err(message) => panic!("Swift direct baselines failed: {message}"),
    }
}

fn run_baselines() -> Vec<Baseline> {
    // Background leases leave one pool tree per form to the scenarios that
    // hold the daemon fixture lock.
    let tools = Tools::background();
    let baselines = collect_baselines(|form, fail| {
        crate::suite::timing::measure(
            &format!("swift-direct-{}-{fail}", form.id()),
            "baseline",
            || one_baseline(&tools, form, fail),
        )
    });
    baselines
        .into_iter()
        .map(|(_, _, baseline)| baseline)
        .collect()
}

fn one_baseline(tools: &Tools, form: Form, fail: bool) -> Baseline {
    let name = format!("direct-{}-{fail}", form.id());
    let prepared = prepare(&tools.directory, tools, &name, form, false, fail);
    let output = direct(tools, &prepared);
    assert_result(&output, form, fail);
    super::streams::validate_form(form, &output.stdout, &output.stderr);
    let record = record(&prepared.project);
    let native_child = super::evidence::observation(&prepared.project);
    // Save the diagnostics, then reset and return the tree at once.
    tools.release_baseline(&prepared.project);
    Baseline {
        form,
        fail,
        argv: prepared.argv.clone(),
        output,
        record,
        native_child,
        diagnostics: read_tree(&tools.directory.join(name)),
    }
}

/// Read the bounded diagnostics that `release_baseline` preserved.
fn read_tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut pending = vec![(root.to_owned(), 0)];
    while let Some((directory, depth)) = pending.pop() {
        assert!(depth <= 12, "Swift baseline diagnostics traversal bound");
        for entry in fs::read_dir(&directory).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                pending.push((entry.path(), depth + 1));
            } else if kind.is_file() {
                let relative = entry.path().strip_prefix(root).unwrap().to_owned();
                files.push((relative, fs::read(entry.path()).unwrap()));
            }
        }
    }
    files
}

pub fn offline() {
    let tools = Tools::installed();
    let facts: Vec<_> = baselines()
        .iter()
        .map(|baseline| {
            json!({"form":baseline.form.id(),"fail":baseline.fail,
                "exitCode":baseline.output.status.code(),"record":baseline.record,
                "argv":baseline.argv,"offline":true,"executions":1,
                "nativeChild":baseline.native_child,"stdinSupplied":INPUT,
                "privateCacheWritesVerified":true})
        })
        .collect();
    assert_eq!(facts.len(), CASES.len());
    println!(
        "SWIFT_OFFLINE_READINESS {}",
        json!({"tools":tools.receipt(),"cases":facts})
    );
}

/// Managed comparisons of already completed baselines, under the daemon lock.
pub fn managed(read: Read, baselines: &[Baseline]) {
    let tools = Tools::installed();
    let receipt = tools.receipt();
    let observers = tools.observers.clone();
    let case = crate::suite::settled(Case::with_tools(
        "swift-semantics",
        read,
        false,
        tools,
        receipt,
        observers,
    ));
    compare_each(
        baselines.iter().map(|b| (b.form, b.fail, b)).collect(),
        |form, fail, baseline| {
            crate::suite::timing::measure(
                &format!("swift-managed-{}-{fail}", form.id()),
                "comparison",
                || managed_one(&case, baseline),
            );
        },
    );
    let permits = permit_history(&case, "BUILD", 4, 1);
    case.save("swift-semantics-permits", permits);
    crate::suite::timing::measure("swift-semantics", "cleanup", || case.done());
}

// Separate direct baselines can compile concurrently, limited only by their
// pool leases. Managed comparisons use the same daemon and wait for each
// preceding terminal reconciliation before starting the next, so different
// class releases cannot race for its launch fence. The ordered-pair scenarios
// separately exercise actual queuing.
fn collect_baselines<T: Send>(baseline: impl Fn(Form, bool) -> T + Sync) -> Vec<(Form, bool, T)> {
    std::thread::scope(|scope| {
        let jobs: Vec<_> = CASES
            .into_iter()
            .map(|(form, fail)| {
                let baseline = &baseline;
                scope.spawn(move || (form, fail, baseline(form, fail)))
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    })
}

fn compare_each<T>(baselines: Vec<(Form, bool, T)>, mut managed: impl FnMut(Form, bool, T)) {
    assert_eq!(
        baselines
            .iter()
            .map(|(form, fail, _)| (*form, *fail))
            .collect::<Vec<_>>(),
        CASES
    );
    for (form, fail, baseline) in baselines {
        managed(form, fail, baseline);
    }
}

fn managed_one(case: &Case<Tools>, baseline: &Baseline) {
    let (form, fail) = (baseline.form, baseline.fail);
    baseline.preserve_into(&case.artifacts);
    let prepared = prepare(
        &case.artifacts,
        &case.tools,
        &format!("managed-{}-{fail}", form.id()),
        form,
        true,
        fail,
    );
    assert_eq!(baseline.argv[..5], prepared.argv[..5]);
    let argv: Vec<_> = prepared.argv.iter().map(String::as_str).collect();
    let mut run = Run::start_with(case, &prepared.project, &argv, |command| {
        configure(&prepared.project, command);
        command.stdin(Stdio::piped());
    });
    run.wrapper
        .child
        .stdin
        .take()
        .unwrap()
        .write_all(INPUT)
        .unwrap();
    let entry = entered(case, &mut run, &prepared);
    let code = i32::from(fail);
    assert_eq!(baseline.output.status.code(), Some(code));
    crate::suite::finish_swift(&mut run, code);
    let actual = record(&prepared.project);
    assert_eq!(actual, baseline.record);
    assert_streams(form, &baseline.output, &prepared.project);
    assert_eq!(super::evidence::body_count(&prepared.project), 1);
    let native_child = super::evidence::observation(&prepared.project);
    // The managed body is its own native process, never the baseline's.
    assert_ne!(native_child["identity"], baseline.native_child["identity"]);
    let terminal = terminal(case, &run, form, code);
    case.save(
        &format!("{}-{}", form.id(), if fail { "failure" } else { "success" }),
        json!({"originalArgv":prepared.argv,"baseline":actual,"outcome":terminal,
                    "entry":entry,"nativeChild":native_child,
                    "baselineNativeChild":baseline.native_child,
                    "offline":true,"eachExecutedOnce":true,"originalExecutionSemantics":true}),
    );
    // Preserve this completed comparison for a later failure, but do not hold
    // its build tree while the remaining comparisons wait for their leases.
    case.tools.release_baseline(&prepared.project);
}

fn assert_streams(form: Form, expected: &Output, project: &Path) {
    super::streams::compare(
        form,
        [&expected.stdout, &expected.stderr],
        [
            &fs::read(project.join("stdout")).unwrap(),
            &fs::read(project.join("stderr")).unwrap(),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    };
    use std::time::Duration;

    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn baselines_finish_before_managed_comparisons_and_each_launch_is_reconciled() {
        const WATCHDOG: Duration = Duration::from_secs(60);
        let (baseline_started, starts) = mpsc::channel();
        let (baseline_release, release_baseline) = mpsc::channel();
        let release_baseline = Mutex::new(release_baseline);
        let (baseline_finished, finishes) = mpsc::channel();
        let (managed_started, managed_starts) = mpsc::channel();
        let (managed_release, release_managed) = mpsc::channel();
        let (managed_finished, managed_finishes) = mpsc::channel();
        let (done, completed) = mpsc::channel();
        let finished = Arc::new(AtomicUsize::new(0));
        let running = Arc::new(AtomicUsize::new(0));
        let worker = std::thread::spawn(move || {
            // The production order: every baseline is collected (outside the
            // daemon lock), then the comparisons run one at a time.
            let collected = collect_baselines(|form, fail| {
                baseline_started.send((form, fail)).unwrap();
                release_baseline
                    .lock()
                    .unwrap()
                    .recv_timeout(WATCHDOG)
                    .expect("baseline was never released");
                finished.fetch_add(1, Ordering::SeqCst);
                baseline_finished.send((form, fail)).unwrap();
                (form, fail)
            });
            compare_each(collected, |form, fail, baseline| {
                assert_eq!(baseline, (form, fail));
                assert_eq!(finished.load(Ordering::SeqCst), 4);
                assert_eq!(running.fetch_add(1, Ordering::SeqCst), 0);
                managed_started.send((form, fail)).unwrap();
                release_managed
                    .recv_timeout(WATCHDOG)
                    .expect("managed comparison was never reconciled");
                assert_eq!(running.fetch_sub(1, Ordering::SeqCst), 1);
                managed_finished.send((form, fail)).unwrap();
            });
            done.send(()).unwrap();
        });

        let cases = CASES;
        let mut observed = Vec::new();
        for _ in cases {
            observed.push(
                starts
                    .recv_timeout(WATCHDOG)
                    .expect("baseline never started"),
            );
        }
        for case in cases {
            assert!(observed.contains(&case));
        }
        for _ in 0..3 {
            baseline_release.send(()).unwrap();
            finishes
                .recv_timeout(WATCHDOG)
                .expect("baseline never finished");
        }
        assert!(matches!(
            managed_starts.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        baseline_release.send(()).unwrap();
        finishes
            .recv_timeout(WATCHDOG)
            .expect("last baseline never finished");
        for case in cases {
            assert_eq!(
                managed_starts
                    .recv_timeout(WATCHDOG)
                    .expect("managed comparison never started"),
                case
            );
            managed_release.send(()).unwrap();
            assert_eq!(
                managed_finishes
                    .recv_timeout(WATCHDOG)
                    .expect("managed comparison never finished"),
                case
            );
        }
        completed
            .recv_timeout(WATCHDOG)
            .expect("comparison worker never exited");
        worker.join().unwrap();
    }
}
