//! Real-daemon regressions for coupled project, vendor and aged turns.
use super::super::*;
use super::common::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vendor {
    Unknown,
    Claude,
    Cursor,
}

type Entry = (usize, Vendor);

pub(super) fn run() {
    use Vendor::{Claude as Y, Cursor as X, Unknown as U};
    scenario(
        2,
        Some(1),
        &[(3, X), (1, Y), (0, Y), (3, X), (1, X), (0, U)],
    );
    scenario(1, None, &[(2, Y), (2, Y), (4, X), (1, U), (1, X), (4, X)]);
    scenario(0, None, &[(2, U), (2, U), (4, X), (0, U), (0, X), (4, Y)]);
}

/// Unknown entries remain FIFO within A, and Cursor's entries remain FIFO
/// within B. Check Claude's vendor bound from enqueue and the project bound
/// from each project's turn with all five jobs queued behind a held permit.
pub(super) fn unattributed_fifo_cycle() {
    use Vendor::{Claude as Y, Cursor as X, Unknown as U};
    scenario(4, None, &[(0, U), (1, X), (0, U), (1, X), (0, Y)]);
}

/// Count every earlier Cursor grant after Claude's enqueue, including grants
/// made before B's earlier unknown entry clears.
pub(super) fn unknown_barrier_preserves_vendor_enqueue_count() {
    use Vendor::{Claude as Y, Cursor as X, Unknown as U};
    let plan = [(0, X), (1, U), (2, X), (1, Y), (0, X)];
    let order = scenario(4, None, &plan);
    let before_claude = order.iter().position(|&index| index == 3).unwrap();
    let cursor = order[..before_claude]
        .iter()
        .filter(|&&index| index < 3 && plan[index].1 == X)
        .count();
    assert!(
        cursor <= 1,
        "{cursor} Cursor grants after Claude queued: {order:?}"
    );
    // All entries were queued before the holder released its permit. Check
    // every known-vendor waiter against each earlier competing vendor from
    // that enqueue point, not from the clearance of a same-project barrier.
    for (waiter, &(_, vendor)) in plan.iter().enumerate() {
        if vendor == U {
            continue;
        }
        let until = order.iter().position(|&index| index == waiter).unwrap();
        for competing in [X, Y] {
            if competing == vendor {
                continue;
            }
            let passes = order[..until]
                .iter()
                .filter(|&&index| index < waiter && plan[index].1 == competing)
                .count();
            assert!(
                passes <= 1,
                "{passes} {competing:?} grants after waiter {waiter} queued: {order:?}"
            );
        }
    }
}

/// Cursor@A, unknown@A, Cursor@B, Claude@A behind one held permit.
/// The operator ruling preserves A's unknown FIFO and B's project turn in
/// this mixed queue. Both Cursor grants precede Claude in this exception.
pub(super) fn unknown_fifo_vendor_and_project_bounds_compose() {
    use Vendor::{Claude as Y, Cursor as X, Unknown as U};
    let plan = [(0, X), (0, U), (1, X), (0, Y)];
    let order = scenario(4, None, &plan);
    assert_eq!(order, [0, 2, 1, 3], "mixed queue order");
    let at = |job| order.iter().position(|&index| index == job).unwrap();
    assert!(at(0) < at(1) && at(1) < at(3), "unknown FIFO: {order:?}");
    assert!(
        at(2) < at(1),
        "B must receive a project turn before A's second grant: {order:?}"
    );
    let cursor_before_claude = order[..at(3)]
        .iter()
        .filter(|&&index| plan[index].1 == X)
        .count();
    assert_eq!(
        cursor_before_claude, 2,
        "mixed-attribution exception: {order:?}"
    );
    println!("MIXED_ATTRIBUTION_ORDER order={order:?} cursor_before_claude={cursor_before_claude}");
}

/// A prior project turn must not strand a resolvable unknown-vendor FIFO.
pub(super) fn unknown_fifo_after_prior_project_turn() {
    use Vendor::{Claude as Y, Cursor as X, Unknown as U};
    scenario(0, None, &[(0, U), (1, X), (0, U), (1, X), (0, Y)]);
}

fn scenario(holder_project: usize, prior_project: Option<usize>, plan: &[Entry]) -> Vec<usize> {
    let _serial = support::serial();
    let f = Fixture::new();
    let sandbox = Sandbox::provisioned(&f);
    sandbox.stub("cargo");
    let projects: Vec<_> = (0..5)
        .map(|n| sandbox.project(&format!("coupled-{n}")))
        .collect();
    let mut daemon = f.spawn_isolated("");
    let claude = super::hook::Vendor::Claude.install(&f, &sandbox, &projects[0]);
    let cursor = super::hook::Vendor::Cursor.install(&f, &sandbox, &projects[0]);
    let db = journey::database(&f);
    let start = |project: usize, name: &str, hook: Option<&str>| {
        let (path, listener) = listener(&f, name);
        let child = spawn(
            &f,
            &sandbox,
            &projects[project],
            name,
            "build",
            hook,
            Some(&path),
        );
        (child, listener)
    };
    if let Some(project) = prior_project {
        let (mut child, listener) = start(project, "coupled-prior", None);
        let mut control = running(&db, &mut child, &listener, &f, "coupled-prior");
        finish(&mut child, &mut control, &f, "coupled-prior");
        released(&db, &[child.child.id()]);
    }
    let (mut holder, holder_listener) = start(holder_project, "coupled-holder", None);
    let mut hold = running(&db, &mut holder, &holder_listener, &f, "coupled-holder");
    let mut jobs = Vec::new();
    for (index, &(project, vendor)) in plan.iter().enumerate() {
        let name = format!("coupled-{index}");
        let hook = match vendor {
            Vendor::Unknown => None,
            Vendor::Claude => Some(claude_command(
                &f,
                &sandbox,
                &projects[project],
                &claude,
                "build",
                &name,
            )),
            Vendor::Cursor => Some(cursor_command(
                &f,
                &sandbox,
                &projects[project],
                &cursor,
                "build",
                &name,
            )),
        };
        let (mut child, listener) = start(project, &name, hook.as_deref());
        queued(&db, &mut child, &f, &name);
        assert_eq!(
            vendor_of(&db, child.child.id()).as_deref(),
            match vendor {
                Vendor::Unknown => None,
                Vendor::Claude => Some("claude-code"),
                Vendor::Cursor => Some("cursor"),
            }
        );
        assert_eq!(last_decision(&db, &job_of(&db, child.child.id())).0, "wait");
        jobs.push((index, name, child, listener));
    }
    assert_eq!(
        counts(&db),
        (plan.len() as i64, 1, 1 + i64::from(prior_project.is_some()))
    );
    resources(&db);
    finish(&mut holder, &mut hold, &f, "coupled-holder");
    let mut order = Vec::new();
    let mut ids = vec![holder.child.id()];
    while !jobs.is_empty() {
        eventually("a coupled fairness grant", || {
            jobs.iter()
                .any(|(_, _, child, _)| granted(&db, child.child.id()))
        });
        let selected = jobs
            .iter()
            .position(|(_, _, child, _)| granted(&db, child.child.id()))
            .unwrap();
        let (index, name, mut child, listener) = jobs.remove(selected);
        for (_, other, waiter, _) in &mut jobs {
            assert_queued(&db, waiter, &marker(&f, other), other);
            assert_eq!(starts(&marker(&f, other)), 0);
        }
        let mut control = running(&db, &mut child, &listener, &f, &name);
        let decision = last_decision(&db, &job_of(&db, child.child.id()));
        assert_eq!(decision.0, "admit", "{name}: {decision:?}");
        assert!(
            matches!(
                decision.1.as_str(),
                "admitted" | "project_fair_turn" | "vendor_fair_turn" | "aged_turn"
            ),
            "{name}: {decision:?}"
        );
        resources(&db);
        order.push(index);
        ids.push(child.child.id());
        finish(&mut child, &mut control, &f, &name);
    }
    assert_bounds(plan, &order);
    released(&db, &ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
    order
}

/// A project waiter is protected once it heads its project. A known vendor's
/// bound starts when it is admissible under per-(project, vendor) FIFO, after
/// every earlier entry of its project with its own or an unknown vendor. The
/// fixture queues all entries before making any of these grants, and checks
/// that FIFO within each pair and around unknown entries holds.
fn assert_bounds(plan: &[Entry], order: &[usize]) {
    let at = |job: usize| order.iter().position(|&id| id == job).unwrap();
    for (waiter, &(project, vendor)) in plan.iter().enumerate() {
        let until = at(waiter);
        let since = |same: &dyn Fn(Vendor) -> bool| {
            (0..waiter)
                .filter(|&job| plan[job].0 == project && same(plan[job].1))
                .map(|job| at(job) + 1)
                .max()
                .unwrap_or(0)
                // A vendor turn may grant it before it heads its project.
                .min(until)
        };
        let passes = |from: usize, competes: &dyn Fn(Entry) -> bool| {
            order[from..until]
                .iter()
                .filter(|&&job| job < waiter && competes(plan[job]))
                .count()
        };
        let from = since(&|_| true);
        for &(other_project, _) in plan {
            if other_project != project {
                let count = passes(from, &|(p, _)| p == other_project);
                assert!(
                    count <= 1,
                    "project {other_project} passed waiter {waiter} {count} times: {order:?}"
                );
            }
        }
        for (earlier, &(p, v)) in plan.iter().enumerate().take(waiter) {
            if p == project && (v == vendor || v == Vendor::Unknown || vendor == Vendor::Unknown) {
                assert!(
                    at(earlier) < until,
                    "FIFO {earlier} before {waiter}: {order:?}"
                );
            }
        }
        if vendor == Vendor::Unknown {
            continue;
        }
        let from = since(&|v| v == vendor || v == Vendor::Unknown);
        for &(_, other_vendor) in plan {
            if other_vendor != Vendor::Unknown && other_vendor != vendor {
                let count = passes(from, &|(_, v)| v == other_vendor);
                assert!(
                    count <= 1,
                    "vendor {other_vendor:?} passed waiter {waiter} {count} times: {order:?}"
                );
            }
        }
    }
}
