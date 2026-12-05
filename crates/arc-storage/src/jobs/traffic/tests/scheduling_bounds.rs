//! A vendor turn never lets a project pass another project's waiting entry a
//! second time, with or without an aged waiter, and the project and vendor
//! bounds hold together with unknown-vendor FIFO.
use super::scheduling::{enqueue_scheduled, last};
use super::*;
use arc_ipc::{jobs::usage::Vendor, traffic::scheduling::ForegroundSignal as Signal};

type Attribution = (Option<Vendor>, Signal);
const UNKNOWN: Attribution = (None, Signal::Unknown);
const Y: Attribution = (Some(Vendor::ClaudeCode), Signal::Unknown);
const X: Attribution = (Some(Vendor::Cursor), Signal::Unknown);

/// Poll every waiter in queue order and return the single granted one.
fn next_grant(c: &mut Connection, waiting: &mut Vec<u32>, now: u64, policy: &Policy) -> (u32, u64) {
    let mut granted = None;
    for &n in waiting.iter() {
        match poll_job(c, n, now, policy) {
            reply @ Reply::Granted { .. } => {
                assert!(granted.is_none(), "two grants with one BUILD permit");
                granted = Some((n, generation(&reply)));
            }
            Reply::Queued { .. } => {}
            other => panic!("unexpected reply {other:?}"),
        }
    }
    let granted = granted.expect("no waiter was granted");
    waiting.retain(|&n| n != granted.0);
    granted
}

/// Job 1 of `holder` holds the only BUILD permit while `queue` enqueues; then
/// each release grants exactly one waiter. Returns the grant order.
fn drain(c: &mut Connection, holder: u32, queue: &[(u32, u32, Attribution)]) -> Vec<u32> {
    let policy = Policy::default();
    let held = enqueue_scheduled(c, 1, "BUILD", holder, UNKNOWN, 100, &policy);
    assert!(matches!(held, Reply::Granted { .. }));
    for &(n, project, who) in queue {
        let reply = enqueue_scheduled(c, n, "BUILD", project, who, 100 + u64::from(n), &policy);
        assert!(matches!(reply, Reply::Queued { .. }));
    }
    let mut waiting: Vec<u32> = queue.iter().map(|q| q.0).collect();
    let (mut running, mut permit) = (1, generation(&held));
    let mut order = Vec::new();
    let mut now = 110;
    while !waiting.is_empty() {
        complete_job(c, running, permit, Outcome::Exited { code: 0 }, now);
        let (n, granted) = next_grant(c, &mut waiting, now + 1, &policy);
        let active = super::super::store::active(c).unwrap();
        assert!(active.resources.cpu_millis <= policy.budget.cpu_millis);
        assert!(active.resources.memory_bytes <= policy.budget.memory_bytes);
        order.push(n);
        (running, permit) = (n, granted);
        now += 2;
    }
    order
}

/// Project A (10) holds the BUILD permit and queues two vendor-Y jobs; three
/// unattributed projects then age A; vendor-X jobs of projects C (14) and B
/// (15) queue before A's aged grant. B was passed by A once, so A's second
/// job must wait for B even though vendor X used the latest turn with C.
#[test]
fn a_vendor_turn_does_not_let_an_aged_project_pass_a_project_twice() {
    let db = Database::new();
    let mut c = db.open();
    let queue = [
        (2, 10, Y),
        (3, 10, Y),
        (4, 11, UNKNOWN),
        (5, 12, UNKNOWN),
        (6, 13, UNKNOWN),
        (7, 14, X),
        (8, 15, X),
    ];
    // D, E, F, aged A, C, B, then A's backlog. A is granted only once after
    // B queued, and X's B precedes Y's later A job without breaking the
    // vendor bound: that A job is older than every X job.
    assert_eq!(drain(&mut c, 10, &queue), [4, 5, 6, 2, 7, 8, 3]);
    assert_eq!(last(&c, 2), "aged_turn");
    assert_eq!(last(&c, 8), "project_fair_turn");
}

/// The same composition without aging: after A's first job and vendor X's C,
/// the vendor turn may not choose A's next job ahead of B.
#[test]
fn a_vendor_turn_does_not_pass_a_project_twice_before_aging() {
    let db = Database::new();
    let mut c = db.open();
    let queue = [(2, 10, Y), (3, 10, Y), (4, 14, X), (5, 15, X)];
    assert_eq!(drain(&mut c, 9, &queue), [2, 4, 5, 3]);
    assert_eq!(last(&c, 5), "project_fair_turn");
}

/// Every waiter was enqueued before the holder releases. Project protection
/// begins at its project turn. Known-vendor protection begins when the waiter
/// is admissible under per-(project, vendor) FIFO, after every earlier entry
/// of its project with its own or an unknown vendor; `from_enqueue` instead
/// starts it at enqueue, the definition shown infeasible below. Count earlier
/// jobs of each competing project/vendor during those windows.
fn violation(
    queue: &[(u32, u32, Attribution)],
    order: &[u32],
    from_enqueue: bool,
) -> Option<String> {
    let at = |job: u32| order.iter().position(|id| *id == job).unwrap();
    let passes =
        |waiter: u32, from: usize, until: usize, competes: &dyn Fn(&Attribution, u32) -> bool| {
            // A vendor turn may grant it before it heads its project: unprotected.
            order[from.min(until)..until]
                .iter()
                .filter(|&&id| {
                    id < waiter
                        && queue
                            .iter()
                            .any(|(job, p, who)| *job == id && competes(who, *p))
                })
                .count()
        };
    for &(waiter, project, (vendor, _)) in queue {
        let until = at(waiter);
        let since = |same: &dyn Fn(&Attribution) -> bool| {
            queue
                .iter()
                .filter(|(job, p, who)| *job < waiter && *p == project && same(who))
                .map(|(job, _, _)| at(*job) + 1)
                .max()
                .unwrap_or(0)
        };
        let from = since(&|_| true);
        for &(_, other_project, _) in queue {
            if other_project != project {
                let count = passes(waiter, from, until, &|_, p| p == other_project);
                if count > 1 {
                    return Some(format!(
                        "project {other_project} passed {waiter} {count} times: {order:?}"
                    ));
                }
            }
        }
        let Some(vendor) = vendor else { continue };
        let from = if from_enqueue {
            0
        } else {
            since(&|(v, _)| v.is_none() || *v == Some(vendor))
        };
        for &(_, _, (other_vendor, _)) in queue {
            if let Some(other_vendor) = other_vendor.filter(|other| *other != vendor) {
                let count = passes(waiter, from, until, &|(v, _), _| *v == Some(other_vendor));
                if count > 1 {
                    return Some(format!(
                        "vendor {other_vendor:?} passed {waiter} {count} times: {order:?}"
                    ));
                }
            }
        }
    }
    None
}

fn assert_bounds(queue: &[(u32, u32, Attribution)], order: &[u32]) {
    if let Some(violation) = violation(queue, order, false) {
        panic!("{violation}");
    }
}

/// Every complete grant order that keeps FIFO within each project/vendor pair
/// and keeps an unknown-vendor entry FIFO within its whole project.
fn fifo_orders(queue: &[(u32, u32, Attribution)]) -> Vec<Vec<u32>> {
    fn extend(queue: &[(u32, u32, Attribution)], order: &mut Vec<u32>, all: &mut Vec<Vec<u32>>) {
        if order.len() == queue.len() {
            all.push(order.clone());
            return;
        }
        for &(job, project, (vendor, _)) in queue {
            let ready = !order.contains(&job)
                && queue.iter().all(|&(earlier, p, (v, _))| {
                    earlier >= job
                        || p != project
                        || (v != vendor && v.is_some() && vendor.is_some())
                        || order.contains(&earlier)
                });
            if ready {
                order.push(job);
                extend(queue, order, all);
                order.pop();
            }
        }
    }
    let mut all = Vec::new();
    extend(queue, &mut Vec::new(), &mut all);
    all
}

#[test]
fn chained_project_and_vendor_turns_preserve_both_bounds() {
    let cases = [
        (
            12,
            Some(11),
            &[
                (2, 13, X),
                (3, 11, Y),
                (4, 10, Y),
                (5, 13, X),
                (6, 11, X),
                (7, 10, UNKNOWN),
            ],
        ),
        (
            11,
            None,
            &[
                (2, 12, Y),
                (3, 12, Y),
                (4, 14, X),
                (5, 11, UNKNOWN),
                (6, 11, X),
                (7, 14, X),
            ],
        ),
        (
            10,
            None,
            &[
                (2, 12, UNKNOWN),
                (3, 12, UNKNOWN),
                (4, 14, X),
                (5, 10, UNKNOWN),
                (6, 10, X),
                (7, 14, Y),
            ],
        ),
    ];
    for (holder, prior, queue) in cases {
        let db = Database::new();
        let mut c = db.open();
        if let Some(project) = prior {
            let policy = Policy::default();
            let grant = enqueue_scheduled(&mut c, 99, "BUILD", project, UNKNOWN, 90, &policy);
            complete_job(
                &mut c,
                99,
                generation(&grant),
                Outcome::Exited { code: 0 },
                91,
            );
        }
        let order = drain(&mut c, holder, queue);
        assert_bounds(queue, &order);
    }
}

#[test]
fn both_bounds_with_unattributed_fifo() {
    let db = Database::new();
    let mut c = db.open();
    let queue = [
        (2, 10, UNKNOWN),
        (3, 11, X),
        (4, 10, UNKNOWN),
        (5, 11, X),
        (6, 10, Y),
    ];
    let order = drain(&mut c, 9, &queue);
    assert_bounds(&queue, &order);
}

#[test]
fn a_project_turn_cannot_trap_a_vendor_behind_unknown_fifo() {
    let db = Database::new();
    let mut c = db.open();
    let queue = [
        (2, 10, UNKNOWN),
        (3, 11, X),
        (4, 10, UNKNOWN),
        (5, 11, X),
        (6, 10, Y),
    ];
    // Project 10 was most recently granted by the holder. Taking the first X
    // turn before its unknown predecessors can trap Y behind the two bounds.
    let order = drain(&mut c, 10, &queue);
    assert_bounds(&queue, &order);
}

/// Counting the vendor bound from every waiter's enqueue is infeasible even
/// without unknown entries: with Cursor and Claude alternating in one project,
/// Claude's third job allows one earlier Cursor grant, so Cursor's second and
/// third jobs follow it, yet Cursor's third job allows only one earlier Claude
/// grant. Starting the bound when the waiter is admissible, as the project
/// bound does, always leaves a valid order, and the scheduler keeps it.
#[test]
fn enqueue_vendor_windows_are_infeasible_and_admissible_windows_hold() {
    let alternating = [
        (2, 10, X),
        (3, 10, Y),
        (4, 10, X),
        (5, 10, Y),
        (6, 10, X),
        (7, 10, Y),
    ];
    // X@A, unknown@A, X@B, Y@A: unknown FIFO, the project bound and an
    // enqueue-based vendor bound cannot all hold.
    let mixed = [(2, 10, X), (3, 10, UNKNOWN), (4, 11, X), (5, 10, Y)];
    for queue in [&alternating[..], &mixed[..]] {
        let orders = fifo_orders(queue);
        assert!(!orders.is_empty());
        assert!(
            orders.iter().all(|o| violation(queue, o, true).is_some()),
            "an enqueue-based order exists for {queue:?}"
        );
        assert!(orders.iter().any(|o| violation(queue, o, false).is_none()));
        let db = Database::new();
        let mut c = db.open();
        let order = drain(&mut c, 9, queue);
        assert!(fifo_orders(queue).contains(&order), "{order:?}");
        assert_bounds(queue, &order);
    }
}

#[test]
fn incompatible_enqueue_bounds_keep_unknown_fifo_and_project_progress() {
    let db = Database::new();
    let mut c = db.open();
    let queue = [(2, 10, X), (3, 10, UNKNOWN), (4, 11, X), (5, 10, Y)];
    let order = drain(&mut c, 9, &queue);
    let at = |job| order.iter().position(|&id| id == job).unwrap();
    assert!(at(2) < at(3) && at(3) < at(5), "{order:?}");
    assert!(
        [2, 3].iter().filter(|&&job| at(job) < at(4)).count() <= 1,
        "{order:?}"
    );
    assert_bounds(&queue, &order);
}

/// A deterministic sweep of mixed project/vendor/unknown queues behind one
/// BUILD permit: every drained order keeps FIFO and both bounds.
#[test]
fn mixed_attribution_queues_always_keep_fifo_and_both_bounds() {
    let mut seed: u64 = 0x5eed_0013;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for _ in 0..48 {
        let len = 4 + next(4) as u32;
        let queue: Vec<_> = (0..len)
            .map(|i| {
                let who = [UNKNOWN, X, Y][next(3) as usize];
                (i + 2, 10 + next(3) as u32, who)
            })
            .collect();
        let db = Database::new();
        let mut c = db.open();
        let order = drain(&mut c, 9 + next(2) as u32, &queue);
        assert!(fifo_orders(&queue).contains(&order), "{queue:?}: {order:?}");
        assert_bounds(&queue, &order);
    }
}

/// TEST and LINT hold the whole default CPU budget; B's Cursor TEST, then A's
/// unknown BUILD and Claude BUILD queue. When the TEST holder releases, the
/// queued TEST fits beside LINT and starts before LINT releases; the BUILD
/// entries that cannot fit do not hold it back, and unknown FIFO is kept.
#[test]
fn a_runnable_head_is_not_replaced_by_an_unfittable_fifo_entry() {
    let db = Database::new();
    let mut c = db.open();
    let policy = Policy::default();
    let test = add(&mut c, 1, "TEST", 100, &policy);
    let lint = add(&mut c, 2, "LINT", 101, &policy);
    assert!(matches!(lint, Reply::Granted { .. }));
    for (n, class, project, who) in [
        (3, "TEST", 11, X),
        (4, "BUILD", 10, UNKNOWN),
        (5, "BUILD", 10, Y),
    ] {
        let reply = enqueue_scheduled(&mut c, n, class, project, who, 100 + u64::from(n), &policy);
        assert!(matches!(reply, Reply::Queued { .. }), "{n}: {reply:?}");
    }
    complete_job(
        &mut c,
        1,
        generation(&test),
        Outcome::Exited { code: 0 },
        110,
    );
    let mut granted = Vec::new();
    for n in [3, 4, 5] {
        if let reply @ Reply::Granted { .. } = poll_job(&mut c, n, 111, &policy) {
            granted.push((n, generation(&reply)));
        }
    }
    assert_eq!(granted.iter().map(|g| g.0).collect::<Vec<_>>(), [3]);
    let active = super::super::store::active(&c).unwrap();
    assert_eq!((active.test, active.lint, active.build), (1, 1, 0));
    assert!(active.resources.cpu_millis <= policy.budget.cpu_millis);
    assert!(active.resources.memory_bytes <= policy.budget.memory_bytes);
    complete_job(&mut c, 3, granted[0].1, Outcome::Exited { code: 0 }, 112);
    complete_job(
        &mut c,
        2,
        generation(&lint),
        Outcome::Exited { code: 0 },
        113,
    );
    let build = poll_job(&mut c, 4, 114, &policy);
    assert!(matches!(build, Reply::Granted { .. }), "{build:?}");
    assert!(matches!(
        poll_job(&mut c, 5, 114, &policy),
        Reply::Queued { .. }
    ));
    complete_job(
        &mut c,
        4,
        generation(&build),
        Outcome::Exited { code: 0 },
        115,
    );
    assert!(matches!(
        poll_job(&mut c, 5, 116, &policy),
        Reply::Granted { .. }
    ));
}

/// The scoped check still rejects a second pass of a protected representative.
#[test]
#[should_panic(expected = "project 10 passed 4 2 times")]
fn the_bound_check_rejects_a_second_project_pass() {
    assert_bounds(
        &[(2, 10, UNKNOWN), (3, 10, UNKNOWN), (4, 11, UNKNOWN)],
        &[2, 3, 4],
    );
}

#[test]
#[should_panic(expected = "vendor ClaudeCode passed 4 2 times")]
fn the_bound_check_rejects_a_second_vendor_pass() {
    assert_bounds(&[(2, 10, Y), (3, 11, Y), (4, 12, X)], &[2, 3, 4]);
}
