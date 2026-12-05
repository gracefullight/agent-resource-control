//! TRF-019 long leases on the repository functions the daemon's writer
//! calls: a DEV_SERVER lease beside a BUILD under a window of one, the WATCH
//! start-rate hold through the existing bucket, cancellation and release.
//! Times are supplied, never measured.
use super::*;
use arc_ipc::{JobClass, Reason};

fn record(class: JobClass, reason: Reason) -> Classification {
    Classification::recognized(class, reason)
}

fn add_record(c: &mut Connection, n: u32, record: Classification, now: u64, p: &Policy) -> Reply {
    let request = Request::Enqueue {
        job_id: id(n),
        observer: identity(),
        classification: record,
        lineage_context: None,
        project: None,
        event: None,
        usage: None,
        scheduling: None,
    };
    let evidence = OwnerEvidence::gather(&identity());
    enqueue(c, &request, &evidence, p, &context(n), None, now).unwrap()
}

fn permit(c: &Connection, n: u32) -> Option<(String, String)> {
    c.query_row(
        "SELECT p.state,j.job_class FROM permits p JOIN jobs j ON j.id=p.job_id WHERE p.job_id=?1",
        [id(n).as_str()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .ok()
}

fn granted(reply: &Reply) -> bool {
    matches!(reply, Reply::Granted { .. })
}

/// A WATCH bucket of one start, refilled every two seconds.
fn tight_watch() -> Policy {
    let mut policy = Policy::default();
    policy.start_rate.watch = arc_traffic::start_rate::StartRate {
        tokens_per_minute: Some(30),
        burst: Some(1),
    };
    policy
}

#[test]
fn a_held_dev_server_lease_never_occupies_the_build_window_and_each_permit_is_released_once() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    assert_eq!(policy.build.window, 1);
    let dev = add_record(
        &mut c,
        1,
        record(JobClass::DevServer, Reason::ViteDev),
        100,
        &policy,
    );
    assert!(granted(&dev), "{dev:?}");
    let reservation = match &dev {
        Reply::Granted { reservation, .. } => *reservation,
        _ => unreachable!(),
    };
    assert_eq!(reservation, arc_traffic::long_lease::RESERVATION);
    assert_eq!(permit(&c, 1), Some(("ACTIVE".into(), "DEV_SERVER".into())));
    // The short-job accounting does not see the lease.
    assert_eq!(
        active_reservations(&c).unwrap(),
        arc_traffic::Active::default()
    );

    let build = add(&mut c, 2, "BUILD", 110, &policy);
    assert!(granted(&build), "{build:?}");
    assert_eq!(permit_counts(&c), (2, 2));
    // The BUILD window of one is now full; a second BUILD waits for it, not
    // for the lease.
    assert_eq!(
        add(&mut c, 3, "BUILD", 111, &policy),
        Reply::Queued {
            sequence: 3,
            queued_at_ms: 111,
            reason: WaitReason::ClassWindow
        }
    );
    complete_job(
        &mut c,
        2,
        generation(&build),
        Outcome::Exited { code: 0 },
        120,
    );
    let third = poll_job(&mut c, 3, 121, &policy);
    assert!(granted(&third), "{third:?}");
    complete_job(
        &mut c,
        3,
        generation(&third),
        Outcome::Exited { code: 0 },
        122,
    );
    assert_eq!(permit(&c, 1), Some(("ACTIVE".into(), "DEV_SERVER".into())));
    let done = complete_job(
        &mut c,
        1,
        generation(&dev),
        Outcome::Exited { code: 0 },
        130,
    );
    assert!(matches!(done, Reply::Completed { .. }), "{done:?}");
    // A repeated completion is answered from the record, never a second release.
    let again = complete_job(
        &mut c,
        1,
        generation(&dev),
        Outcome::Exited { code: 0 },
        131,
    );
    assert!(matches!(again, Reply::Completed { .. }), "{again:?}");
    assert_eq!(
        permit(&c, 1),
        Some(("RELEASED".into(), "DEV_SERVER".into()))
    );
    assert_eq!(permit_counts(&c), (3, 0));
    let released: i64 = c
        .query_row(
            "SELECT count(*) FROM permits WHERE released_at IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(released, 3);
}

#[test]
fn a_watch_start_beyond_the_burst_is_queued_with_the_start_rate_reason_then_granted_once() {
    let db = Database::new();
    let mut c = db.open();
    let policy = tight_watch();
    let watch = record(JobClass::Watch, Reason::TscWatch);
    let first = add_record(&mut c, 1, watch, 1_000, &policy);
    assert!(granted(&first), "{first:?}");
    let second = add_record(&mut c, 2, watch, 1_500, &policy);
    assert_eq!(
        second,
        Reply::Queued {
            sequence: 2,
            queued_at_ms: 1_500,
            reason: WaitReason::Fifo
        }
    );
    assert_eq!(permit(&c, 2), None, "a held start writes no permit");
    let key: String = c
        .query_row(
            "SELECT transition_key FROM policy_decisions WHERE job_id=?1 ORDER BY rowid DESC LIMIT 1",
            [id(2).as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert!(key.starts_with("[\"start_rate\""), "{key}");
    assert!(key.contains("\"WATCH\""), "{key}");
    let history = decision_history::read(&mut c, &id(2), &policy, 1_600).unwrap();
    assert_eq!(history.decisions.last().unwrap().reason, "start_rate");
    assert_eq!(history.expected_schedule_ms, Some(3_000));

    // A BUILD queued behind the held watcher is not held by it.
    let build = add(&mut c, 3, "BUILD", 1_700, &policy);
    assert!(granted(&build), "{build:?}");

    // Still before its token: held again, nothing new recorded.
    assert!(matches!(
        poll_job(&mut c, 2, 2_000, &policy),
        Reply::Queued { .. }
    ));
    let later = poll_job(&mut c, 2, 3_000, &policy);
    assert!(granted(&later), "{later:?}");
    assert_eq!(permit(&c, 2), Some(("ACTIVE".into(), "WATCH".into())));
    assert!(
        granted(&poll_job(&mut c, 2, 3_001, &policy)),
        "a grant is stable"
    );
    assert_eq!(permit_counts(&c), (3, 3));
    for (n, reply) in [(1, &first), (2, &later), (3, &build)] {
        complete_job(
            &mut c,
            n,
            generation(reply),
            Outcome::Exited { code: 0 },
            4_000,
        );
    }
    assert_eq!(permit_counts(&c), (3, 0));
}

#[test]
fn a_cancelled_queued_watch_start_writes_no_permit_and_dev_server_starts_are_not_rate_limited() {
    let db = Database::new();
    let mut c = db.open();
    let policy = tight_watch();
    let watch = record(JobClass::Watch, Reason::CargoWatch);
    let first = add_record(&mut c, 1, watch, 1_000, &policy);
    assert!(granted(&first));
    assert!(matches!(
        add_record(&mut c, 2, watch, 1_001, &policy),
        Reply::Queued { .. }
    ));
    assert_eq!(cancel_job(&mut c, 2, None, 1_002), Reply::Cancelled {});
    assert_eq!(permit(&c, 2), None);
    assert_eq!(poll_job(&mut c, 2, 5_000, &policy), Reply::Cancelled {});
    assert_eq!(permit(&c, 2), None, "a cancelled start is never granted");
    // Three dev servers in the same millisecond: no bucket applies.
    for n in 3..=5 {
        let dev = record(JobClass::DevServer, Reason::NextDev);
        assert!(granted(&add_record(&mut c, n, dev, 1_003, &policy)), "{n}");
    }
    assert_eq!(permit_counts(&c), (4, 4));
}

#[test]
fn the_long_lease_window_queues_its_own_class_fifo_only() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let dev = record(JobClass::DevServer, Reason::WebpackServe);
    let window = arc_traffic::long_lease::WINDOW;
    let mut grants = Vec::new();
    for n in 1..=window {
        let reply = add_record(&mut c, n, dev, 100, &policy);
        assert!(granted(&reply), "{n}: {reply:?}");
        grants.push(reply);
    }
    let over = add_record(&mut c, window + 1, dev, 101, &policy);
    assert!(
        matches!(
            over,
            Reply::Queued {
                reason: WaitReason::ClassWindow,
                ..
            }
        ),
        "{over:?}"
    );
    // The WATCH class and the BUILD window are independent of it.
    let watch = record(JobClass::Watch, Reason::WebpackWatch);
    assert!(granted(&add_record(&mut c, 100, watch, 102, &policy)));
    assert!(granted(&add(&mut c, 101, "BUILD", 103, &policy)));
    complete_job(
        &mut c,
        1,
        generation(&grants[0]),
        Outcome::Exited { code: 0 },
        104,
    );
    assert!(granted(&poll_job(&mut c, window + 1, 105, &policy)));
}
