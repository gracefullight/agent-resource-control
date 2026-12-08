//! One `arcctl exec` preparation at a time: the rig starts the next CLI only
//! once the previous one has observably left its fixed-budget windows.
use crate::{policy_daemon::eventually, rig::Rig};

/// Nondeterminism cause (`r013_one_step_per_interval_and_pol_007_regressions_
/// return_to_l0`, `at_pol_01_...`: a slot left `REGISTERED`/`LAUNCHING` with
/// no permit; captured arcctl stderr `TRACKING_UNCERTAIN`, Traffic row
/// `ABANDONED`). Several tests spawn three to five `arcctl exec` at once
/// (`rate::train_windows`, `guard`, `signals`). Each CLI then runs its whole
/// preparation (capabilities, REGISTER, ENQUEUE, CLAIM round trips) inside the
/// product's fixed 1.8 s fail-open budget (`exec::preparation::deadline`),
/// and the siblings' preparations compete with it for the same CPU and the
/// same daemon. The failure-only timeline of a provoked failing run
/// (`diagnostics.rs`; 4 CLIs spawned within 13 ms, load 280 on 8 cores) shows
/// REGISTER commits at +757, +786, +1747 and +1836 ms after the spawns, the
/// last two stubs started untracked at +1960/+1983 ms, and the daemon's
/// writer idle in between: the Meter hook's job-tree sample commits fell at
/// +500..+542 and +1904..+2221 ms, the attribution scans began at +596 and
/// +2256 ms, and nothing else was committed. So the slot was driven by the
/// siblings' concurrent preparations under host CPU starvation, not by a hook
/// backlog in the writer. The CLI's later launch fence (READY, its 2 s gate
/// and the spawn ACK) is a second fixed window after CLAIM: a second provoked
/// run showed a CLI admitted and claimed at +405 ms that then stopped with
/// `NOT_STARTED` while the next launch prepared. The product budgets stay
/// fixed. The rig serializes what it controls: each launch returns only once
/// its CLI is observed through both windows, i.e. its job is past `LAUNCHING`
/// (`RUNNING` with its attached child, or terminal), or it has written its
/// first stderr notice (`QUEUED` for a recorded wait or a held launch, or the
/// fail-open/failure notice that the test then reports). The order in which
/// the tests start their commands is unchanged; only the overlap of their
/// preparations goes. No elapsed time decides; the 60 s watchdog only keeps
/// a real hang diagnosable.
pub fn settle(rig: &Rig, observer: u32, label: &str, noticed: impl Fn() -> bool) {
    let started = format!(
        "SELECT 1 AS started FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id
           WHERE l.observer_pid={observer} AND j.state NOT IN ('REGISTERED','LAUNCHING')"
    );
    eventually(
        &format!("{label} past its preparation"),
        || !rig.rows(&started).is_empty() || noticed(),
        |done| *done,
    );
}
