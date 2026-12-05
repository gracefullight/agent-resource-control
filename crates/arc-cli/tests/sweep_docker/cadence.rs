//! SWP-032 item 1 through the real daemon: the check at start and every 24 h
//! runs on the retention schedule with no `arcctl sweep run`, and a failing
//! `docker system df` keeps the sweep from running (ADR-016). Test seams:
//! `ARC_RETENTION_INTERVAL_MS` shortens the tick, `ARC_SWEEP_TICK_FILE`
//! reports each finished tick and `ARC_SWEEP_CLOCK_SHIFT_FILE` moves only the
//! sweep cadence's clock, so fixture time passes without waiting.
use crate::{
    coordination,
    stub::{Engine, PRUNE_CALL},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::sweep::docker::{UnavailableReason, CHECK_PERIOD_MS};
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

const CONTEXT: &str = "context inspect --format {{json .Endpoints.docker.Host}}";
const VERSION: &str = "version --format {{json .}}";
const DF: &str = "system df --format {{json .}}";
const TICK_MS: &str = "100";
const WATCHDOG: Duration = Duration::from_secs(60);

struct Seam {
    ticks: PathBuf,
    shift: PathBuf,
}
impl Seam {
    fn ticks(&self) -> usize {
        fs::read_to_string(&self.ticks).map_or(0, |text| text.lines().count())
    }
    fn shift_ms(&self, ms: u64) {
        fs::write(&self.shift, ms.to_string()).unwrap();
    }
}

/// A daemon on the stub whose retention ticks every 100 ms.
fn start(setup: impl FnOnce(&Engine)) -> (SweepDaemon, Engine, Seam) {
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    setup(&engine);
    let seam = Seam {
        ticks: prepared.fixture.root.join("sweep-ticks"),
        shift: prepared.fixture.root.join("sweep-clock-shift"),
    };
    seam.shift_ms(0);
    let daemon = prepared
        .with_env("ARC_DOCKER_PATH", engine.executable.clone())
        .with_env("ARC_RETENTION_INTERVAL_MS", TICK_MS)
        .with_env("ARC_SWEEP_TICK_FILE", seam.ticks.clone())
        .with_env("ARC_SWEEP_CLOCK_SHIFT_FILE", seam.shift.clone())
        .start();
    (daemon, engine, seam)
}

/// Poll an observed state (60 s diagnostic watchdog; never a fixed sleep).
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + WATCHDOG;
    while !done() {
        assert!(Instant::now() < end, "watchdog: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Wait for `more` ticks to finish after now.
fn wait_ticks(seam: &Seam, more: usize) {
    let seen = seam.ticks();
    wait_until("retention ticks", || seam.ticks() >= seen + more);
}

fn count(engine: &Engine, call: &str) -> usize {
    engine.calls().iter().filter(|c| c.as_str() == call).count()
}

fn status(daemon: &SweepDaemon) -> Value {
    daemon.json(&["sweep", "docker", "status"])
}

#[test]
fn swp_032_item_1_the_daemon_checks_at_start_and_again_after_24_hours_without_a_sweep_run() {
    let _serial = coordination::serial();
    let (daemon, engine, seam) = start(|_| {});
    // The first tick checks, then runs the pass whose last step is the prune.
    wait_until("startup check and pass", || {
        engine.calls().iter().any(|call| call == PRUNE_CALL)
    });
    let calls = engine.calls();
    assert_eq!(calls[..3], [CONTEXT, VERSION, DF].map(str::to_owned));
    assert_eq!(
        [CONTEXT, VERSION, DF].map(|call| count(&engine, call)),
        [1, 1, 1]
    );
    let first = status(&daemon)["last_checked_at_ms"].as_u64().unwrap();

    // One minute before the check is due, ticks run and nothing is checked.
    seam.shift_ms(CHECK_PERIOD_MS - 60_000);
    wait_ticks(&seam, 3);
    assert_eq!([VERSION, DF].map(|call| count(&engine, call)), [1, 1]);

    // At 24 h the next due tick rechecks: version and df, no `sweep run`.
    seam.shift_ms(CHECK_PERIOD_MS + 60_000);
    wait_until("the 24 h recheck and its pass", || {
        engine.destructive_calls().len() == 2
    });
    assert_eq!([VERSION, DF].map(|call| count(&engine, call)), [2, 2]);
    // The new check is due 24 h after the shifted time: later ticks add none.
    wait_ticks(&seam, 3);
    assert_eq!([VERSION, DF].map(|call| count(&engine, call)), [2, 2]);
    assert_eq!(engine.destructive_calls(), [PRUNE_CALL, PRUNE_CALL]);
    engine.assert_no_unexpected_calls();

    // The recorded check time is the cadence clock's, so it moved by 24 h.
    let read = status(&daemon);
    let second = read["last_checked_at_ms"].as_u64().unwrap();
    assert!(second >= first + CHECK_PERIOD_MS, "{first} {second}");
    assert_eq!(
        read["next_check_at_ms"].as_u64(),
        Some(second + CHECK_PERIOD_MS)
    );
}

#[test]
fn swp_032_a_failing_system_df_makes_docker_unavailable_and_nothing_is_swept() {
    let _serial = coordination::serial();
    let broken =
        "error during connect: Cannot connect to the Docker daemon. Is the docker daemon running?";
    let (daemon, engine, seam) = start(|engine| engine.df_error(Some(broken)));
    // The first tick checks a valid local context and a compatible
    // `docker version`, then `docker system df` fails.
    wait_until("startup check", || count(&engine, DF) == 1);
    wait_ticks(&seam, 3);
    let reason = UnavailableReason::Incompatible;
    let read = status(&daemon);
    assert_eq!(read["available"], false, "{read}");
    assert_eq!(read["reason"], "incompatible", "{read}");
    assert_eq!(read["message"], reason.message(), "{read}");
    let human = SweepDaemon::stdout(&daemon.arcctl(&["sweep", "docker", "status"]));
    assert!(human.contains(reason.message()), "{human}");
    assert!(SweepDaemon::stdout(&daemon.arcctl(&["status"])).ends_with("Sweeper off.\n"));

    // A requested run repeats the check and stops at the same failure.
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "docker"]);
    assert_eq!(run["result"]["gate"], "docker unavailable", "{run}");
    assert_eq!(run["result"]["deleted"], 0, "{run}");
    // The complete call log: the compatibility reads of the start and of the
    // run, nothing else and no deletion of any kind.
    assert_eq!(
        engine.calls(),
        [CONTEXT, VERSION, DF, CONTEXT, VERSION, DF].map(str::to_owned)
    );
    assert!(engine.destructive_calls().is_empty());
    engine.assert_no_unexpected_calls();

    // Once `docker system df` works again the same run sweeps.
    engine.df_error(None);
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "docker"]);
    assert!(run["result"].get("gate").is_none(), "{run}");
    assert_eq!(engine.destructive_calls(), [PRUNE_CALL]);
    assert_eq!(status(&daemon)["available"], true);
    engine.assert_no_unexpected_calls();
}
