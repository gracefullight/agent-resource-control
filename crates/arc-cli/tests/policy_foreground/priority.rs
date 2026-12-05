//! TRF-010 item 2 and `traffic.foreground_priority` items 2-3 on the
//! user's path: a verified foreground `arcctl exec` in a real terminal, an
//! agent's background job through the installed hook's route in a
//! background process group of its own terminal, and an unverified job with
//! no terminal.
use super::{
    rig::{Rig, Spawn},
    terminal::Terminal,
};
use crate::policy_daemon::Mode;
use serde_json::json;

const KEY: &str = "traffic.foreground_priority";

/// A Build holder (no terminal, another project) keeps the Build window
/// while an agent background Build and then a verified foreground Build
/// queue in the work project.
fn queue_background_then_foreground(rig: &mut Rig) -> (super::rig::Run, super::rig::Run) {
    let holder = rig.spawn(Spawn::new("build", "holder"));
    rig.wait_permit(&holder.job);
    let background = rig.spawn(
        Spawn::new("build", "work")
            .terminal(Terminal::Background)
            .agent("claude-code"),
    );
    rig.wait_queued(&background.job);
    assert_eq!(rig.signal(&background.job), "background");
    let foreground = rig.spawn(Spawn::new("build", "work").terminal(Terminal::Foreground));
    rig.wait_queued(&foreground.job);
    assert_eq!(rig.signal(&foreground.job), "foreground");
    holder.release();
    holder.finish();
    (background, foreground)
}

/// TRF-010 item 2, switch items 2-3: with the switch OFF the verified
/// foreground job takes its normal fair turn behind the queued agent
/// background job; switched back ON, the preference returns and the
/// foreground job is admitted first with `foreground_preference`.
#[test]
fn foreground_priority_off_gives_the_foreground_job_its_fair_turn_and_on_restores_the_preference() {
    let _serial = crate::coordination::serial();
    let mut rig = Rig::start(Mode::Production, &json!({}), &[]);

    rig.switch(KEY, false);
    let (background, foreground) = queue_background_then_foreground(&mut rig);
    rig.wait_permit(&background.job);
    assert_eq!(rig.entry_state(&foreground.job), "QUEUED");
    assert!(rig.permit(&foreground.job).is_null());
    assert!(!rig
        .admits(&background.job)
        .iter()
        .any(|r| r == "foreground_preference"));
    background.release();
    background.finish();
    rig.wait_permit(&foreground.job);
    assert!(!rig
        .admits(&foreground.job)
        .iter()
        .any(|r| r == "foreground_preference"));
    foreground.release();
    foreground.finish();

    rig.switch(KEY, true);
    let (background, foreground) = queue_background_then_foreground(&mut rig);
    rig.wait_decision(&foreground.job, "admit", "foreground_preference");
    assert_eq!(rig.entry_state(&background.job), "QUEUED");
    assert!(rig.permit(&background.job).is_null());
    foreground.release();
    foreground.finish();
    rig.wait_permit(&background.job);
    background.release();
    background.finish();
    // One policy.changed row per change.
    assert_eq!(
        rig.daemon.policy_changes(KEY),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1})
        ]
    );
}

/// TRF-010 item 1 under both switch states: a job whose foreground signal
/// is unverified (no controlling terminal) never jumps the queue, and it
/// stays a FIFO barrier the verified foreground job behind it cannot pass.
#[test]
fn an_unverified_signal_never_jumps_the_queue_with_the_switch_on_or_off() {
    let _serial = crate::coordination::serial();
    let mut rig = Rig::start(Mode::Production, &json!({}), &[]);
    for on in [true, false] {
        rig.switch(KEY, on);
        let holder = rig.spawn(Spawn::new("build", "holder"));
        rig.wait_permit(&holder.job);
        let background = rig.spawn(
            Spawn::new("build", "work")
                .terminal(Terminal::Background)
                .agent("claude-code"),
        );
        rig.wait_queued(&background.job);
        let unverified = rig.spawn(Spawn::new("build", "work"));
        rig.wait_queued(&unverified.job);
        assert_eq!(rig.signal(&unverified.job), "unknown");
        let foreground = rig.spawn(Spawn::new("build", "work").terminal(Terminal::Foreground));
        rig.wait_queued(&foreground.job);
        assert_eq!(
            (rig.signal(&background.job), rig.signal(&foreground.job)),
            ("background".to_owned(), "foreground".to_owned())
        );
        holder.release();
        holder.finish();

        // FIFO: the background job first; neither later job jumps it.
        rig.wait_permit(&background.job);
        for later in [&unverified.job, &foreground.job] {
            assert_eq!(rig.entry_state(later), "QUEUED", "switch on={on}");
            assert!(rig.permit(later).is_null());
        }
        background.release();
        background.finish();
        // The unverified job is a barrier the foreground job cannot pass.
        rig.wait_permit(&unverified.job);
        assert!(rig.permit(&foreground.job).is_null(), "switch on={on}");
        unverified.release();
        unverified.finish();
        rig.wait_permit(&foreground.job);
        assert!(!rig
            .admits(&foreground.job)
            .iter()
            .any(|r| r == "foreground_preference"));
        foreground.release();
        foreground.finish();
    }
}
