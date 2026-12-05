//! Aging and backfilling compose with project and vendor turns.
use super::scheduling::{enqueue_scheduled, last};
use super::*;
use arc_ipc::{jobs::usage::Vendor, traffic::scheduling::ForegroundSignal as Signal};

#[test]
fn an_aged_backlog_does_not_take_a_newer_project_turn() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let unknown = (None, Signal::Unknown);
    let held = enqueue_scheduled(&mut c, 1, "BUILD", 10, unknown, 100, &policy);
    for n in 2..=5 {
        let reply = enqueue_scheduled(&mut c, n, "BUILD", 10, unknown, 100 + u64::from(n), &policy);
        assert!(matches!(reply, Reply::Queued { .. }));
    }
    enqueue_scheduled(&mut c, 6, "BUILD", 11, unknown, 106, &policy);
    enqueue_scheduled(&mut c, 7, "BUILD", 12, unknown, 107, &policy);
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    assert!(matches!(
        poll_job(&mut c, 2, 111, &policy),
        Reply::Queued { .. }
    ));
    let c_turn = poll_job(&mut c, 6, 112, &policy);
    assert_eq!(last(&c, 6), "project_fair_turn");
    complete_job(
        &mut c,
        6,
        generation(&c_turn),
        Outcome::Exited { code: 0 },
        113,
    );
    let d_turn = poll_job(&mut c, 7, 114, &policy);
    assert_eq!(last(&c, 7), "project_fair_turn");
    // Every backlog entry of project 10 has now been passed twice.
    assert!(matches!(
        enqueue_scheduled(&mut c, 8, "BUILD", 13, unknown, 115, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        7,
        generation(&d_turn),
        Outcome::Exited { code: 0 },
        116,
    );
    for n in 2..=5 {
        assert!(matches!(
            poll_job(&mut c, n, 117, &policy),
            Reply::Queued { .. }
        ));
    }
    let newer = poll_job(&mut c, 8, 118, &policy);
    assert!(matches!(newer, Reply::Granted { .. }));
    assert_eq!(last(&c, 8), "project_fair_turn");
    complete_job(
        &mut c,
        8,
        generation(&newer),
        Outcome::Exited { code: 0 },
        119,
    );
    assert!(matches!(
        poll_job(&mut c, 2, 120, &policy),
        Reply::Granted { .. }
    ));
}

#[test]
fn backfill_composes_with_two_waiting_vendors() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let held = add(&mut c, 1, "TEST", 100, &policy);
    let claude = (Some(Vendor::ClaudeCode), Signal::Unknown);
    let cursor = (Some(Vendor::Cursor), Signal::Unknown);
    assert!(matches!(
        enqueue_scheduled(&mut c, 2, "BUILD", 10, claude, 101, &policy),
        Reply::Queued { .. }
    ));
    let fitting = enqueue_scheduled(&mut c, 3, "LINT", 11, cursor, 102, &policy);
    assert!(matches!(fitting, Reply::Granted { .. }));
    assert_eq!(last(&c, 3), "backfill");
    let active = super::super::store::active(&c).unwrap();
    assert!(active.resources.cpu_millis <= policy.budget.cpu_millis);
    assert!(active.resources.memory_bytes <= policy.budget.memory_bytes);
    assert!(matches!(
        enqueue_scheduled(&mut c, 4, "LINT", 11, cursor, 103, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        3,
        generation(&fitting),
        Outcome::Exited { code: 0 },
        104,
    );
    // The second vendor used its turn; the earlier vendor's head now waits
    // for capacity instead of being passed again.
    assert!(matches!(
        poll_job(&mut c, 4, 105, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        poll_job(&mut c, 2, 106, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        107,
    );
    assert!(matches!(
        poll_job(&mut c, 4, 108, &policy),
        Reply::Queued { .. }
    ));
    let head = poll_job(&mut c, 2, 109, &policy);
    assert!(matches!(head, Reply::Granted { .. }));
    complete_job(
        &mut c,
        2,
        generation(&head),
        Outcome::Exited { code: 0 },
        110,
    );
    assert!(matches!(
        poll_job(&mut c, 4, 111, &policy),
        Reply::Granted { .. }
    ));
}

#[test]
fn age_survives_new_project_turns_and_preserves_the_next_project_bound() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let unknown = (None, Signal::Unknown);
    let held = enqueue_scheduled(&mut c, 1, "BUILD", 10, unknown, 100, &policy);
    for (id, project) in [(2, 10), (3, 10), (4, 11), (5, 12)] {
        assert!(matches!(
            enqueue_scheduled(
                &mut c,
                id,
                "BUILD",
                project,
                unknown,
                100 + u64::from(id),
                &policy
            ),
            Reply::Queued { .. }
        ));
    }
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    let first = poll_job(&mut c, 4, 111, &policy);
    assert!(matches!(first, Reply::Granted { .. }));
    complete_job(
        &mut c,
        4,
        generation(&first),
        Outcome::Exited { code: 0 },
        112,
    );
    let second = poll_job(&mut c, 5, 113, &policy);
    assert!(matches!(second, Reply::Granted { .. }));
    for (id, class, project) in [(6, "BUILD", 13), (7, "TEST", 14), (8, "LINT", 15)] {
        assert!(matches!(
            enqueue_scheduled(
                &mut c,
                id,
                class,
                project,
                unknown,
                110 + u64::from(id),
                &policy
            ),
            Reply::Queued { .. }
        ));
    }
    assert!(matches!(
        enqueue_scheduled(&mut c, 9, "BUILD", 16, unknown, 119, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        5,
        generation(&second),
        Outcome::Exited { code: 0 },
        120,
    );
    // Neither a short job nor a backfill may reset the older build's age
    // when a new project receives the current fair turn.
    assert!(matches!(
        poll_job(&mut c, 7, 121, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        poll_job(&mut c, 8, 122, &policy),
        Reply::Queued { .. }
    ));
    let third = poll_job(&mut c, 6, 123, &policy);
    assert!(matches!(third, Reply::Granted { .. }));
    assert_eq!(last(&c, 6), "project_fair_turn");
    complete_job(
        &mut c,
        6,
        generation(&third),
        Outcome::Exited { code: 0 },
        125,
    );
    assert!(matches!(
        poll_job(&mut c, 7, 126, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        poll_job(&mut c, 8, 127, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        poll_job(&mut c, 9, 128, &policy),
        Reply::Queued { .. }
    ));
    // Project 16 saw project 13's grant after it queued, but no project 10
    // grant. That unrelated pass must not starve the older project 10 job.
    let older = poll_job(&mut c, 2, 129, &policy);
    assert!(matches!(older, Reply::Granted { .. }));
    assert_eq!(last(&c, 2), "aged_turn");
    complete_job(
        &mut c,
        2,
        generation(&older),
        Outcome::Exited { code: 0 },
        130,
    );
    // Project 16 has now been passed once, so the rest of project 10's aged
    // backlog cannot take a second grant ahead of it.
    assert!(matches!(
        poll_job(&mut c, 3, 131, &policy),
        Reply::Queued { .. }
    ));
    let next_project = poll_job(&mut c, 9, 132, &policy);
    assert!(matches!(next_project, Reply::Granted { .. }));
    assert_eq!(last(&c, 9), "project_fair_turn");
}

#[test]
fn aged_turn_reason_is_recorded_without_a_remaining_competitor() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let unknown = (None, Signal::Unknown);
    let held = enqueue_scheduled(&mut c, 1, "BUILD", 10, unknown, 100, &policy);
    for (id, class, project) in [(2, "BUILD", 10), (3, "TEST", 11), (4, "TEST", 12)] {
        assert!(matches!(
            enqueue_scheduled(
                &mut c,
                id,
                class,
                project,
                unknown,
                100 + u64::from(id),
                &policy
            ),
            Reply::Queued { .. }
        ));
    }
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    for (id, at) in [(3, 111), (4, 113)] {
        let short = poll_job(&mut c, id, at, &policy);
        assert!(matches!(short, Reply::Granted { .. }));
        assert_eq!(last(&c, id), "short_job_preference");
        complete_job(
            &mut c,
            id,
            generation(&short),
            Outcome::Exited { code: 0 },
            at + 1,
        );
    }
    let older = poll_job(&mut c, 2, 115, &policy);
    assert!(matches!(older, Reply::Granted { .. }));
    assert_eq!(last(&c, 2), "aged_turn");
}

#[test]
fn an_aged_backlog_still_yields_to_a_waiting_vendor() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let unknown = (None, Signal::Unknown);
    let claude = (Some(Vendor::ClaudeCode), Signal::Unknown);
    let cursor = (Some(Vendor::Cursor), Signal::Unknown);
    let held = enqueue_scheduled(&mut c, 1, "BUILD", 10, unknown, 100, &policy);
    for id in [2, 3] {
        assert!(matches!(
            enqueue_scheduled(
                &mut c,
                id,
                "BUILD",
                10,
                claude,
                100 + u64::from(id),
                &policy
            ),
            Reply::Queued { .. }
        ));
    }
    for (id, project) in [(4, 11), (5, 12), (6, 13)] {
        assert!(matches!(
            enqueue_scheduled(
                &mut c,
                id,
                "BUILD",
                project,
                unknown,
                100 + u64::from(id),
                &policy
            ),
            Reply::Queued { .. }
        ));
    }
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    for (id, at) in [(4, 111), (5, 113)] {
        let project = poll_job(&mut c, id, at, &policy);
        assert!(matches!(project, Reply::Granted { .. }));
        complete_job(
            &mut c,
            id,
            generation(&project),
            Outcome::Exited { code: 0 },
            at + 1,
        );
    }
    let third = poll_job(&mut c, 6, 115, &policy);
    assert!(matches!(third, Reply::Granted { .. }));
    assert!(matches!(
        enqueue_scheduled(&mut c, 7, "BUILD", 14, unknown, 116, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        enqueue_scheduled(&mut c, 8, "BUILD", 10, cursor, 117, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        6,
        generation(&third),
        Outcome::Exited { code: 0 },
        118,
    );
    let older = poll_job(&mut c, 2, 119, &policy);
    assert!(matches!(older, Reply::Granted { .. }));
    assert_eq!(last(&c, 2), "aged_turn");
    complete_job(
        &mut c,
        2,
        generation(&older),
        Outcome::Exited { code: 0 },
        120,
    );
    let project = poll_job(&mut c, 7, 121, &policy);
    assert!(matches!(project, Reply::Granted { .. }));
    complete_job(
        &mut c,
        7,
        generation(&project),
        Outcome::Exited { code: 0 },
        122,
    );
    assert!(matches!(
        poll_job(&mut c, 3, 123, &policy),
        Reply::Queued { .. }
    ));
    let other_vendor = poll_job(&mut c, 8, 124, &policy);
    assert!(matches!(other_vendor, Reply::Granted { .. }));
    assert_eq!(last(&c, 8), "vendor_fair_turn");
}

#[test]
fn aged_project_respects_project_turns_when_grant_timestamps_tie() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let unknown = (None, Signal::Unknown);
    let prior = enqueue_scheduled(&mut c, 1, "BUILD", 14, unknown, 100, &policy);
    complete_job(
        &mut c,
        1,
        generation(&prior),
        Outcome::Exited { code: 0 },
        100,
    );
    let held = enqueue_scheduled(&mut c, 2, "BUILD", 10, unknown, 100, &policy);
    for (id, project) in [(3, 10), (4, 10), (5, 11), (6, 12), (7, 13)] {
        assert!(matches!(
            enqueue_scheduled(&mut c, id, "BUILD", project, unknown, 100, &policy),
            Reply::Queued { .. }
        ));
    }
    complete_job(
        &mut c,
        2,
        generation(&held),
        Outcome::Exited { code: 0 },
        100,
    );
    for id in [5, 6] {
        let grant = poll_job(&mut c, id, 100, &policy);
        assert!(matches!(grant, Reply::Granted { .. }));
        complete_job(
            &mut c,
            id,
            generation(&grant),
            Outcome::Exited { code: 0 },
            100,
        );
    }
    let third = poll_job(&mut c, 7, 100, &policy);
    assert!(matches!(third, Reply::Granted { .. }));
    assert!(matches!(
        enqueue_scheduled(&mut c, 8, "BUILD", 14, unknown, 100, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        7,
        generation(&third),
        Outcome::Exited { code: 0 },
        100,
    );
    let older = poll_job(&mut c, 3, 100, &policy);
    assert!(matches!(older, Reply::Granted { .. }));
    complete_job(
        &mut c,
        3,
        generation(&older),
        Outcome::Exited { code: 0 },
        100,
    );
    assert!(matches!(
        poll_job(&mut c, 4, 100, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        poll_job(&mut c, 8, 100, &policy),
        Reply::Granted { .. }
    ));
}
