//! Existing admission-policy seam for the Traffic lane.
#[path = "phase1_fairness/common.rs"]
mod common;
#[path = "phase1_fairness/composition.rs"]
mod composition;
#[path = "phase1_fairness/foreground.rs"]
mod foreground;
#[allow(dead_code)]
#[path = "../hook_event_identity/hook.rs"]
mod hook;
#[path = "phase1_fairness/priority.rs"]
mod priority;
#[path = "phase1_fairness/priority_regression.rs"]
mod priority_regression;
#[path = "phase1_fairness/vendor.rs"]
mod vendor;

#[test]
fn seam_traffic_policy_rejects_an_impossible_reservation() {
    use arc_traffic::{Policy, PolicyError};

    let mut policy = Policy::default();
    assert_eq!(policy.validate(), Ok(()));
    policy.build.reservation.memory_bytes = policy.budget.memory_bytes + 1;
    assert_eq!(
        policy.validate(),
        Err(PolicyError::ReservationExceedsBudget)
    );
}

/// A checkpoint accepted before its writer finishes the line still reads the
/// whole line; an inherited `O_NONBLOCK` would return `WouldBlock` instead.
#[test]
fn checkpoint_accept_reads_a_line_finished_after_accept() {
    use std::{io::BufRead, time::Duration};

    let f = super::Fixture::new();
    let (path, listener) = common::listener(&f, "checkpoint-race");
    let writer = std::thread::spawn(move || {
        let mut stream = super::UnixStream::connect(&path).unwrap();
        super::Write::write_all(&mut stream, b"{\"request\":").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        super::Write::write_all(&mut stream, b"1}\n").unwrap();
        stream
    });
    let control = common::accept_checkpoint(&listener, "checkpoint race");
    let mut line = String::new();
    std::io::BufReader::new(&control)
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line, "{\"request\":1}\n");
    drop(writer.join().unwrap());
}

#[test]
fn trf_013_item_2_vendor_bound() {
    vendor::run();
}

#[test]
fn trf_013_item_3_verified_foreground() {
    foreground::run();
}

#[test]
fn trf_013_unknown_signal_barrier_before_foreground_other_project_turn() {
    foreground::unknown_barrier_with_other_project_background();
}

#[test]
fn trf_013_item_4_aging() {
    priority::aging();
}

#[test]
fn trf_013_aging_across_changing_project_turns() {
    priority_regression::changing_project_turns_keep_age();
}

#[test]
fn trf_013_vendor_turn_keeps_project_bound() {
    priority_regression::vendor_turn_keeps_project_bound();
}

#[test]
fn trf_013_chained_project_vendor_turns_preserve_bounds() {
    composition::run();
}

#[test]
fn trf_013_project_vendor_bounds_with_unattributed_fifo() {
    composition::unattributed_fifo_cycle();
}

#[test]
fn trf_013_vendor_bound_counts_grants_before_unknown_barrier_clears() {
    composition::unknown_barrier_preserves_vendor_enqueue_count();
}

#[test]
fn trf_013_unknown_fifo_vendor_and_project_bounds_compose() {
    composition::unknown_fifo_vendor_and_project_bounds_compose();
}

#[test]
fn trf_013_runnable_test_is_not_held_behind_an_unfittable_build() {
    priority_regression::runnable_test_is_not_held_behind_an_unfittable_build();
}

#[test]
fn trf_013_unknown_fifo_after_prior_project_turn() {
    composition::unknown_fifo_after_prior_project_turn();
}

#[test]
fn trf_013_item_5_backfill() {
    priority::backfill();
}
