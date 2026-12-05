use super::*;
use arc_ipc::{
    governor::GovernorJobResult,
    jobs::usage::{UsageFields, Vendor},
    traffic::{
        fairness::ProjectKey,
        scheduling::{ForegroundSignal as Signal, SchedulingFields},
    },
};
use arc_policy::evaluator::MissingObservation;

pub(super) fn enqueue_scheduled(
    c: &mut Connection,
    n: u32,
    class: &str,
    project: u32,
    attribution: (Option<Vendor>, Signal),
    now: u64,
    policy: &Policy,
) -> Reply {
    let (vendor, signal) = attribution;
    let request = Request::Enqueue {
        job_id: id(n),
        observer: identity(),
        classification: classification(class),
        lineage_context: None,
        project: Some(ProjectKey::try_from(format!("{project:064x}")).unwrap()),
        event: None,
        usage: Some(UsageFields {
            vendor,
            ..UsageFields::default()
        }),
        scheduling: Some(SchedulingFields { foreground: signal }),
    };
    match super::super::governor::enqueue(
        c,
        &request,
        &OwnerEvidence::gather(&identity()),
        policy,
        &context(n),
        None,
        now,
        &MissingObservation,
    )
    .unwrap()
    {
        GovernorJobResult::Traffic { result } => result,
        other => panic!("unexpected governor reply {other:?}"),
    }
}

pub(super) fn last(c: &Connection, n: u32) -> String {
    c.query_row(
        "SELECT reason_code FROM policy_decisions WHERE job_id=?1 ORDER BY rowid DESC LIMIT 1",
        [id(n).as_str()],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn vendor_turns_preserve_project_turn_and_vendor_fifo() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let held = add(&mut c, 1, "BUILD", 100, &policy);
    for n in 2..=101 {
        assert!(matches!(
            enqueue_scheduled(
                &mut c,
                n,
                "BUILD",
                10,
                (Some(Vendor::ClaudeCode), Signal::Unknown),
                100 + u64::from(n),
                &policy
            ),
            Reply::Queued { .. }
        ));
    }
    assert!(matches!(
        enqueue_scheduled(
            &mut c,
            102,
            "BUILD",
            10,
            (Some(Vendor::Cursor), Signal::Unknown),
            203,
            &policy
        ),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        210,
    );
    assert!(matches!(
        poll_job(&mut c, 102, 211, &policy),
        Reply::Queued { .. }
    ));
    let first = poll_job(&mut c, 2, 212, &policy);
    assert!(matches!(first, Reply::Granted { .. }));
    complete_job(
        &mut c,
        2,
        generation(&first),
        Outcome::Exited { code: 0 },
        213,
    );
    assert!(matches!(
        poll_job(&mut c, 3, 214, &policy),
        Reply::Queued { .. }
    ));
    let other = poll_job(&mut c, 102, 215, &policy);
    assert!(matches!(other, Reply::Granted { .. }));
    assert_eq!(last(&c, 102), "vendor_fair_turn");
}

#[test]
fn vendor_turn_composes_with_multiple_projects_of_the_earlier_vendor() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let held = add(&mut c, 1, "BUILD", 100, &policy);
    for n in 2..=5 {
        enqueue_scheduled(
            &mut c,
            n,
            "BUILD",
            n + 10,
            (Some(Vendor::ClaudeCode), Signal::Unknown),
            100 + u64::from(n),
            &policy,
        );
    }
    enqueue_scheduled(
        &mut c,
        6,
        "BUILD",
        20,
        (Some(Vendor::Cursor), Signal::Unknown),
        107,
        &policy,
    );
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    let first = poll_job(&mut c, 2, 111, &policy);
    assert!(matches!(first, Reply::Granted { .. }));
    complete_job(
        &mut c,
        2,
        generation(&first),
        Outcome::Exited { code: 0 },
        112,
    );
    assert!(matches!(
        poll_job(&mut c, 3, 113, &policy),
        Reply::Queued { .. }
    ));
    let second = poll_job(&mut c, 6, 114, &policy);
    assert!(matches!(second, Reply::Granted { .. }));
    assert_eq!(last(&c, 6), "vendor_fair_turn");
}

#[test]
fn legacy_keyless_entry_blocks_the_negotiated_vendor_turn() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let held = add(&mut c, 1, "BUILD", 100, &policy);
    enqueue_scheduled(
        &mut c,
        2,
        "BUILD",
        10,
        (Some(Vendor::ClaudeCode), Signal::Unknown),
        101,
        &policy,
    );
    assert!(matches!(
        add(&mut c, 3, "BUILD", 102, &policy),
        Reply::Queued { .. }
    ));
    enqueue_scheduled(
        &mut c,
        4,
        "BUILD",
        10,
        (Some(Vendor::Cursor), Signal::Unknown),
        103,
        &policy,
    );
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    assert!(matches!(
        poll_job(&mut c, 4, 111, &policy),
        Reply::Queued { .. }
    ));
    let first = poll_job(&mut c, 2, 112, &policy);
    assert!(matches!(first, Reply::Granted { .. }));
    complete_job(
        &mut c,
        2,
        generation(&first),
        Outcome::Exited { code: 0 },
        113,
    );
    assert!(matches!(
        poll_job(&mut c, 4, 114, &policy),
        Reply::Queued { .. }
    ));
    let legacy = poll_job(&mut c, 3, 115, &policy);
    assert!(matches!(legacy, Reply::Granted { .. }));
    assert_eq!(super::super::fair_head::signal(&c, &id(3)).unwrap(), None);
}

#[test]
fn signal_is_owner_bound_and_cannot_be_changed_on_retry() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let mut request = Request::Enqueue {
        job_id: id(1),
        observer: identity(),
        classification: classification("BUILD"),
        lineage_context: None,
        project: Some(ProjectKey::try_from(format!("{:064x}", 10)).unwrap()),
        event: None,
        usage: None,
        scheduling: Some(SchedulingFields {
            foreground: Signal::Unknown,
        }),
    };
    let owner = OwnerEvidence::gather(&identity());
    assert!(matches!(
        super::super::governor::enqueue(
            &mut c,
            &request,
            &owner,
            &policy,
            &context(1),
            None,
            100,
            &MissingObservation
        )
        .unwrap(),
        GovernorJobResult::Traffic {
            result: Reply::Granted { .. }
        }
    ));
    if let Request::Enqueue { scheduling, .. } = &mut request {
        *scheduling = Some(SchedulingFields {
            foreground: Signal::Foreground,
        });
    }
    assert_eq!(
        super::super::governor::enqueue(
            &mut c,
            &request,
            &owner,
            &policy,
            &context(1),
            None,
            101,
            &MissingObservation
        )
        .unwrap_err(),
        JobError::Conflict
    );
    assert_eq!(
        enqueue(&mut c, &request, &owner, &policy, &context(1), None, 102).unwrap_err(),
        JobError::InvalidRequest
    );
    assert_eq!(
        super::super::fair_head::signal(&c, &id(1)).unwrap(),
        Some(Signal::Unknown)
    );
}

#[test]
fn foreground_in_another_project_does_not_take_two_consecutive_turns() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let held = add(&mut c, 1, "BUILD", 100, &policy);
    enqueue_scheduled(
        &mut c,
        2,
        "BUILD",
        10,
        (Some(Vendor::ClaudeCode), Signal::Background),
        101,
        &policy,
    );
    enqueue_scheduled(
        &mut c,
        3,
        "BUILD",
        11,
        (None, Signal::Foreground),
        102,
        &policy,
    );
    enqueue_scheduled(
        &mut c,
        4,
        "BUILD",
        12,
        (None, Signal::Foreground),
        103,
        &policy,
    );
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    let fg = poll_job(&mut c, 3, 111, &policy);
    assert!(matches!(fg, Reply::Granted { .. }));
    complete_job(&mut c, 3, generation(&fg), Outcome::Exited { code: 0 }, 112);
    assert!(matches!(
        poll_job(&mut c, 4, 113, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        poll_job(&mut c, 2, 114, &policy),
        Reply::Granted { .. }
    ));
}

#[test]
fn foreground_requires_verified_evidence_and_aging_limits_preference() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let held = add(&mut c, 1, "BUILD", 100, &policy);
    enqueue_scheduled(
        &mut c,
        2,
        "BUILD",
        10,
        (Some(Vendor::ClaudeCode), Signal::Background),
        101,
        &policy,
    );
    for n in 3..=5 {
        enqueue_scheduled(
            &mut c,
            n,
            "BUILD",
            10,
            (None, Signal::Foreground),
            100 + u64::from(n),
            &policy,
        );
    }
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    let fg = poll_job(&mut c, 3, 111, &policy);
    assert!(matches!(fg, Reply::Granted { .. }));
    assert_eq!(last(&c, 3), "foreground_preference");
    complete_job(&mut c, 3, generation(&fg), Outcome::Exited { code: 0 }, 112);
    let fg2 = poll_job(&mut c, 4, 113, &policy);
    assert!(matches!(fg2, Reply::Granted { .. }));
    complete_job(
        &mut c,
        4,
        generation(&fg2),
        Outcome::Exited { code: 0 },
        114,
    );
    assert!(matches!(
        poll_job(&mut c, 5, 115, &policy),
        Reply::Queued { .. }
    ));
    let bg = poll_job(&mut c, 2, 116, &policy);
    assert!(matches!(bg, Reply::Granted { .. }));
    assert_eq!(last(&c, 2), "aged_turn");

    // A missing signal does not create a foreground priority.
    let db = Database::new();
    let mut c = db.open();
    let held = add(&mut c, 1, "BUILD", 100, &policy);
    enqueue_scheduled(
        &mut c,
        2,
        "BUILD",
        10,
        (Some(Vendor::ClaudeCode), Signal::Unknown),
        101,
        &policy,
    );
    enqueue_scheduled(
        &mut c,
        3,
        "BUILD",
        10,
        (None, Signal::Foreground),
        102,
        &policy,
    );
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        110,
    );
    assert!(matches!(
        poll_job(&mut c, 3, 111, &policy),
        Reply::Queued { .. }
    ));
    assert!(matches!(
        poll_job(&mut c, 2, 112, &policy),
        Reply::Granted { .. }
    ));
}

#[test]
fn backfill_is_bounded_and_never_exceeds_budget() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let held = add(&mut c, 1, "TEST", 100, &policy);
    enqueue_scheduled(
        &mut c,
        2,
        "BUILD",
        10,
        (None, Signal::Unknown),
        101,
        &policy,
    );
    let first = enqueue_scheduled(&mut c, 3, "LINT", 11, (None, Signal::Unknown), 102, &policy);
    assert!(matches!(first, Reply::Granted { .. }));
    assert_eq!(last(&c, 3), "backfill");
    enqueue_scheduled(&mut c, 4, "LINT", 12, (None, Signal::Unknown), 103, &policy);
    enqueue_scheduled(&mut c, 5, "LINT", 13, (None, Signal::Unknown), 104, &policy);
    let active = super::super::store::active(&c).unwrap();
    assert!(active.resources.cpu_millis <= policy.budget.cpu_millis);
    assert!(active.resources.memory_bytes <= policy.budget.memory_bytes);
    complete_job(
        &mut c,
        3,
        generation(&first),
        Outcome::Exited { code: 0 },
        110,
    );
    let second = poll_job(&mut c, 4, 111, &policy);
    assert!(matches!(second, Reply::Granted { .. }));
    complete_job(
        &mut c,
        4,
        generation(&second),
        Outcome::Exited { code: 0 },
        112,
    );
    assert!(matches!(
        poll_job(&mut c, 5, 113, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        1,
        generation(&held),
        Outcome::Exited { code: 0 },
        114,
    );
    let head = poll_job(&mut c, 2, 115, &policy);
    assert!(matches!(head, Reply::Granted { .. }));
    assert_eq!(last(&c, 2), "aged_turn");
}
