//! Clock-driven admission deadlines: no scheduler or socket timing assumptions.
use super::*;
use std::cell::{Cell, RefCell};

#[test]
fn native_busy_deadline_is_fixed_until_a_healthy_queue_renews_it() {
    let id = JobId::try_from("a".repeat(32)).unwrap();
    let observer = ProcessIdentity::capture(std::process::id()).unwrap();
    let classification = arc_detector::classify_argv(&["go".into(), "test".into()]);
    let initial = JobRequest::Enqueue {
        job_id: id.clone(),
        observer: observer.clone(),
        classification,
        lineage_context: None,
        project: None,
        event: None,
        usage: None,
        scheduling: None,
    };
    let continuity = Continuity::default();
    let peer = AdmissionPeer {
        socket: Path::new("unused"),
        id: &id,
        observer: &observer,
        continuity: &continuity,
        route: Route::NativeTools,
    };
    for (queued, healthy) in [(false, false), (true, false), (true, true)] {
        let origin = Instant::now();
        let original = origin + Duration::from_millis(500);
        let clock = Cell::new(origin);
        let deadlines = RefCell::new(Vec::new());
        let calls = Cell::new(0usize);
        let transport = |request: &GovernorJobRequest, deadline: Instant, committed: &mut bool| {
            let now = clock.get();
            let GovernorJobRequest::Traffic { request } = request else {
                panic!("unexpected governor request");
            };
            let number = calls.get();
            assert!(number < 200, "admission failed to advance its clock");
            calls.set(number + 1);
            if queued && number > 0 {
                assert!(matches!(request, JobRequest::Poll { job_id, .. } if job_id == &id));
            } else {
                assert!(matches!(request, JobRequest::Enqueue { job_id, .. } if job_id == &id));
            }
            deadlines.borrow_mut().push((now, deadline));
            if now >= deadline {
                assert!(!healthy, "healthy queue unexpectedly expired");
                assert!(*committed, "a sent busy request remains possibly committed");
                // Exercise the admission loop's own Busy-at-deadline branch;
                // the transport must not supply the outcome under test.
                return Err(Failure::Busy);
            }
            if queued && (number == 0 || healthy && now < origin + Duration::from_secs(3)) {
                *committed = true;
                return Ok(arc_ipc::governor::decode_job_result(&json!({
                    "state":"TRAFFIC", "result": {
                        "state":"QUEUED", "sequence":1, "queued_at_ms":1,
                        "reason":"CLASS_WINDOW"
                    }
                }))
                .unwrap());
            }
            if healthy {
                return Ok(arc_ipc::governor::decode_job_result(&json!({
                    "state":"TRAFFIC", "result": {
                        "state":"GRANTED", "sequence":1, "queued_at_ms":1,
                        "granted_at_ms":2, "permit_generation":1,
                        "reservation":{"cpu_millis":1000,"memory_bytes":1024},
                        "lineage_context":"b".repeat(64)
                    }
                }))
                .unwrap());
            }
            *committed = true;
            Err(Failure::Busy)
        };
        let now = || clock.get();
        let sleep = |duration| clock.set(clock.get() + duration);
        let result = await_admission_with(
            peer,
            &initial,
            false,
            None,
            original,
            &|| false,
            Runtime {
                timing: Timing {
                    now: &now,
                    sleep: &sleep,
                },
                transport,
            },
        );
        let observed = deadlines.into_inner();
        assert_eq!(observed[0], (origin, original));
        if healthy {
            assert!(matches!(
                result,
                Ok(Admission::Reserved { waited: true, .. })
            ));
            assert!(clock.get() > original + Duration::from_millis(1800));
            for ((previous, _), (next, deadline)) in observed.iter().zip(observed.iter().skip(1)) {
                assert_eq!(*next, *previous + Duration::from_millis(40));
                assert_eq!(*deadline, *next + Duration::from_millis(1800));
            }
        } else {
            assert!(matches!(result, Err(Failure::Uncertain)));
            let expected = if queued {
                origin + Duration::from_millis(1840)
            } else {
                original
            };
            let start = usize::from(queued);
            assert!(observed.len() > start + 2);
            assert!(observed[start..]
                .iter()
                .all(|(_, deadline)| *deadline == expected));
            assert_eq!(observed.last(), Some(&(expected, expected)));
            for pair in observed[start..].windows(2) {
                assert_eq!(pair[1].0, pair[0].0 + Duration::from_millis(20));
            }
            assert_eq!(clock.get(), expected);
        }
    }
}

#[test]
fn governed_queue_notice_retries_only_a_confirmed_non_write() {
    use crate::exec::preparation::{with_notice_writer, NoticeWrite};
    use std::collections::VecDeque;

    thread_local! {
        static WRITES: RefCell<(usize, VecDeque<NoticeWrite>)> = const {
            RefCell::new((0, VecDeque::new()))
        };
    }
    fn write(message: &str) -> NoticeWrite {
        assert!(message.starts_with("QUEUED\nWaiting to start.\nReference: "));
        WRITES.with(|writes| {
            let mut writes = writes.borrow_mut();
            writes.0 += 1;
            writes.1.pop_front().expect("unexpected duplicate notice")
        })
    }

    for (outcomes, expected_calls) in [
        (vec![NoticeWrite::NotWritten, NoticeWrite::Complete], 2),
        (vec![NoticeWrite::NotWritten, NoticeWrite::NotWritten], 2),
        (vec![NoticeWrite::Complete], 1),
        (vec![NoticeWrite::Uncertain], 1),
    ] {
        WRITES.with(|writes| *writes.borrow_mut() = (0, outcomes.into()));
        let id = JobId::try_from("a".repeat(32)).unwrap();
        let observer = ProcessIdentity::capture(std::process::id()).unwrap();
        let initial = JobRequest::Enqueue {
            job_id: id.clone(),
            observer: observer.clone(),
            classification: arc_detector::classify_argv(&["ctest".into()]),
            lineage_context: None,
            project: None,
            event: None,
            usage: None,
            scheduling: None,
        };
        let continuity = Continuity::default();
        let peer = AdmissionPeer {
            socket: Path::new("unused"),
            id: &id,
            observer: &observer,
            continuity: &continuity,
            route: Route::NativeTools,
        };
        let origin = Instant::now();
        let clock = Cell::new(origin);
        let calls = Cell::new(0);
        let transport = |_: &GovernorJobRequest, _: Instant, _: &mut bool| {
            let count = calls.get();
            calls.set(count + 1);
            let result = if count < 3 {
                json!({"state":"QUEUED", "sequence":1, "queued_at_ms":1, "reason":"CLASS_WINDOW"})
            } else {
                json!({"state":"GRANTED", "sequence":1, "queued_at_ms":1,
                    "granted_at_ms":2, "permit_generation":1,
                    "reservation":{"cpu_millis":1000,"memory_bytes":1024},
                    "lineage_context":"b".repeat(64)})
            };
            Ok(
                arc_ipc::governor::decode_job_result(&json!({"state":"TRAFFIC", "result":result}))
                    .unwrap(),
            )
        };
        let now = || clock.get();
        let sleep = |duration| clock.set(clock.get() + duration);
        let result = with_notice_writer(write, || {
            await_admission_with(
                peer,
                &initial,
                false,
                None,
                origin + Duration::from_secs(1),
                &|| false,
                Runtime {
                    timing: Timing {
                        now: &now,
                        sleep: &sleep,
                    },
                    transport,
                },
            )
        });
        assert!(matches!(
            result,
            Ok(Admission::Reserved { waited: true, .. })
        ));
        WRITES.with(|writes| assert_eq!(writes.borrow().0, expected_calls));
    }
}

/// Switch catalogue (SRS 15.5 L2129-L2131): only the first reply to a new
/// enqueue, BYPASSED with reason UNKNOWN and nothing possibly committed, is
/// the daemon's `traffic.detect_*` OFF answer; any other bypass stays an
/// invalid reply.
#[test]
fn only_an_uncommitted_unknown_bypass_of_a_new_enqueue_is_detection_disabled() {
    let id = JobId::try_from("c".repeat(32)).unwrap();
    let observer = ProcessIdentity::capture(std::process::id()).unwrap();
    let initial = JobRequest::Enqueue {
        job_id: id.clone(),
        observer: observer.clone(),
        classification: arc_detector::classify_argv(&["cargo".into(), "build".into()]),
        lineage_context: None,
        project: None,
        event: None,
        usage: None,
        scheduling: None,
    };
    let continuity = Continuity::default();
    let peer = AdmissionPeer {
        socket: Path::new("unused"),
        id: &id,
        observer: &observer,
        continuity: &continuity,
        route: Route::Governor,
    };
    for (reason, committed, expected) in [
        ("UNKNOWN", false, true),
        ("REMOTE", false, false),
        ("UNSUPPORTED", false, false),
        ("UNKNOWN", true, false),
    ] {
        let calls = Cell::new(0usize);
        let transport = |_: &GovernorJobRequest, _: Instant, possibly: &mut bool| {
            calls.set(calls.get() + 1);
            *possibly = committed;
            Ok(arc_ipc::governor::decode_job_result(&json!({
                "state":"TRAFFIC", "result": {"state":"BYPASSED", "reason": reason}
            }))
            .unwrap())
        };
        let now = Instant::now;
        let sleep = |_| panic!("a bypass is never waited on");
        let result = await_admission_with(
            peer,
            &initial,
            false,
            None,
            Instant::now() + Duration::from_millis(500),
            &|| false,
            Runtime {
                timing: Timing {
                    now: &now,
                    sleep: &sleep,
                },
                transport,
            },
        );
        assert_eq!(calls.get(), 1, "{reason}");
        if expected {
            assert!(
                matches!(result, Ok(Admission::DetectionDisabled)),
                "{reason}"
            );
        } else {
            assert!(
                matches!(result, Err(Failure::InvalidReply)),
                "{reason} {committed}"
            );
        }
    }
}
