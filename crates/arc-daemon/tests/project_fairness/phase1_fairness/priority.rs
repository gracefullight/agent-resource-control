use super::super::*;
use super::common::*;

pub(super) fn aging() {
    short_job_aging();
    aged_backlog_keeps_project_turns();
}

fn short_job_aging() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let projects: Vec<_> = (0..5).map(|n| s.project(&format!("aging-{n}"))).collect();
    let mut daemon = f.spawn_isolated("");
    let installed = super::hook::Vendor::Claude.install(&f, &s, &projects[0]);
    let db = journey::database(&f);
    let (hold_path, hold_listener) = listener(&f, "aging-hold");
    let mut holder = spawn(
        &f,
        &s,
        &projects[0],
        "aging-hold",
        "test",
        None,
        Some(&hold_path),
    );
    let mut hold = running(&db, &mut holder, &hold_listener, &f, "aging-hold");

    let (long_path, long_listener) = listener(&f, "aging-long");
    let mut long = spawn(
        &f,
        &s,
        &projects[1],
        "aging-long",
        "build",
        None,
        Some(&long_path),
    );
    queued(&db, &mut long, &f, "aging-long");
    assert_eq!(
        last_decision(&db, &job_of(&db, long.child.id())).1,
        "cpu_budget"
    );
    let mut shorts = Vec::new();
    for n in 0..3 {
        let name = format!("aging-short-{n}");
        let (path, listener) = listener(&f, &name);
        let hook = claude_command(&f, &s, &projects[n + 2], &installed, "test", &name);
        let mut child = spawn(
            &f,
            &s,
            &projects[n + 2],
            &name,
            "test",
            Some(&hook),
            Some(&path),
        );
        queued(&db, &mut child, &f, &name);
        shorts.push((child, listener, name));
    }
    finish(&mut holder, &mut hold, &f, "aging-hold");
    for (child, listener, name) in shorts.iter_mut().take(2) {
        let mut control = running(&db, child, listener, &f, name);
        assert_eq!(
            last_decision(&db, &job_of(&db, child.child.id())).1,
            "short_job_preference"
        );
        assert_queued(&db, &mut long, &marker(&f, "aging-long"), "aging-long");
        resources(&db);
        finish(child, &mut control, &f, name);
    }
    let mut long_control = running(&db, &mut long, &long_listener, &f, "aging-long");
    assert_eq!(
        last_decision(&db, &job_of(&db, long.child.id())).1,
        "aged_turn"
    );
    assert_queued(
        &db,
        &mut shorts[2].0,
        &marker(&f, "aging-short-2"),
        "aging-short-2",
    );
    resources(&db);
    finish(&mut long, &mut long_control, &f, "aging-long");
    let (child, listener, name) = &mut shorts[2];
    let mut last = running(&db, child, listener, &f, name);
    finish(child, &mut last, &f, name);
    let mut ids = vec![holder.child.id(), long.child.id()];
    ids.extend(shorts.iter().map(|(child, _, _)| child.child.id()));
    released(&db, &ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}

pub(super) fn backfill() {
    single_vendor_backfill();
    mixed_vendor_backfill();
}

fn single_vendor_backfill() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let projects: Vec<_> = (0..5)
        .map(|n| s.project(&format!("backfill-{n}")))
        .collect();
    let mut daemon = f.spawn_isolated("");
    let installed = super::hook::Vendor::Claude.install(&f, &s, &projects[1]);
    let db = journey::database(&f);
    let (hold_path, hold_listener) = listener(&f, "backfill-hold");
    let mut holder = spawn(
        &f,
        &s,
        &projects[0],
        "backfill-hold",
        "test",
        None,
        Some(&hold_path),
    );
    let mut hold = running(&db, &mut holder, &hold_listener, &f, "backfill-hold");
    let (long_path, long_listener) = listener(&f, "backfill-long");
    let hook = claude_command(&f, &s, &projects[1], &installed, "build", "backfill-long");
    let mut long = spawn(
        &f,
        &s,
        &projects[1],
        "backfill-long",
        "build",
        Some(&hook),
        Some(&long_path),
    );
    queued(&db, &mut long, &f, "backfill-long");
    assert_eq!(
        last_decision(&db, &job_of(&db, long.child.id())).1,
        "cpu_budget"
    );
    let backfilled = |db: &rusqlite::Connection, child: &Owned, long: &mut Owned| {
        assert_eq!(
            last_decision(db, &job_of(db, child.child.id())).1,
            "backfill"
        );
        assert_queued(db, long, &marker(&f, "backfill-long"), "backfill-long");
        resources(db);
    };
    // Observe the first fitting grant before queueing later fitting jobs, so
    // they wait behind the occupied Lint window instead of racing for it.
    let mut shorts = Vec::new();
    for n in 0..3 {
        let name = format!("backfill-short-{n}");
        let (path, listener) = listener(&f, &name);
        let mut child = spawn(&f, &s, &projects[n + 2], &name, "clippy", None, Some(&path));
        if n == 0 {
            let control = running(&db, &mut child, &listener, &f, &name);
            backfilled(&db, &child, &mut long);
            shorts.push((child, listener, name, Some(control)));
        } else {
            queued(&db, &mut child, &f, &name);
            shorts.push((child, listener, name, None));
        }
    }
    for (child, listener, name, control) in shorts.iter_mut().take(2) {
        let mut control = match control.take() {
            Some(control) => control,
            None => {
                let control = running(&db, child, listener, &f, name);
                backfilled(&db, child, &mut long);
                control
            }
        };
        finish(child, &mut control, &f, name);
    }
    assert_queued(
        &db,
        &mut shorts[2].0,
        &marker(&f, "backfill-short-2"),
        "backfill-short-2",
    );
    finish(&mut holder, &mut hold, &f, "backfill-hold");
    let mut long_control = running(&db, &mut long, &long_listener, &f, "backfill-long");
    assert_eq!(
        last_decision(&db, &job_of(&db, long.child.id())).1,
        "aged_turn"
    );
    resources(&db);
    finish(&mut long, &mut long_control, &f, "backfill-long");
    let (child, listener, name, _) = &mut shorts[2];
    let mut last = running(&db, child, listener, &f, name);
    finish(child, &mut last, &f, name);
    let mut ids = vec![holder.child.id(), long.child.id()];
    ids.extend(shorts.iter().map(|(child, ..)| child.child.id()));
    released(&db, &ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}

/// Two project turns pass every entry of an older backlog. A newly queued
/// project still receives its turn after at most one backlog grant.
fn aged_backlog_keeps_project_turns() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let [a, c, d, b] = ["aged-a", "aged-c", "aged-d", "aged-b"].map(|name| s.project(name));
    let mut daemon = f.spawn_isolated("");
    let db = journey::database(&f);
    let held = |project: &Path, name: &str| {
        let (path, listener) = listener(&f, name);
        let child = spawn(&f, &s, project, name, "build", None, Some(&path));
        (child, listener)
    };
    let (mut holder, hold_listener) = held(&a, "aged-a-hold");
    let mut hold = running(&db, &mut holder, &hold_listener, &f, "aged-a-hold");
    let mut backlog = Vec::new();
    for n in 0..3 {
        let name = format!("aged-a-{n}");
        let mut child = spawn(&f, &s, &a, &name, "build", None, None);
        queued(&db, &mut child, &f, &name);
        backlog.push((child, name));
    }
    let mut turns = Vec::new();
    for (project, name) in [(&c, "aged-c"), (&d, "aged-d")] {
        let (mut child, listener) = held(project, name);
        queued(&db, &mut child, &f, name);
        turns.push((child, listener, name));
    }
    finish(&mut holder, &mut hold, &f, "aged-a-hold");
    for (child, listener, name) in &mut turns {
        let mut control = running(&db, child, listener, &f, name);
        assert_eq!(
            last_decision(&db, &job_of(&db, child.child.id())).1,
            "project_fair_turn"
        );
        for (waiter, waiter_name) in &mut backlog {
            assert_queued(&db, waiter, &marker(&f, waiter_name), waiter_name);
        }
        if *name == "aged-d" {
            // Every backlog entry has now been passed twice.
            let (mut newer, newer_listener) = held(&b, "aged-b");
            queued(&db, &mut newer, &f, "aged-b");
            finish(child, &mut control, &f, name);
            let mut newer_control = running(&db, &mut newer, &newer_listener, &f, "aged-b");
            let before = backlog
                .iter()
                .filter(|(waiter, _)| granted(&db, waiter.child.id()))
                .count();
            assert!(
                before <= 1,
                "{before} backlog jobs granted before the newer project"
            );
            assert_eq!(
                last_decision(&db, &job_of(&db, newer.child.id())).1,
                "project_fair_turn"
            );
            resources(&db);
            finish(&mut newer, &mut newer_control, &f, "aged-b");
            turns.push((newer, newer_listener, "aged-b"));
            break;
        }
        finish(child, &mut control, &f, name);
    }
    for (waiter, name) in &mut backlog {
        assert!(waiter.wait(name).unwrap().success());
        assert_eq!(starts(&marker(&f, name)), 1);
    }
    let mut ids = vec![holder.child.id()];
    ids.extend(turns.iter().map(|(child, ..)| child.child.id()));
    ids.extend(backlog.iter().map(|(child, _)| child.child.id()));
    released(&db, &ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}

/// A fitting Test job of a second vendor backfills behind the first vendor's
/// Build head, which cannot fit beside a held Lint permit, once; then the
/// vendor turn holds until the head runs. Cursor's hook routes build and test.
fn mixed_vendor_backfill() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let [held, a, b] = ["mixed-held", "mixed-a", "mixed-b"].map(|name| s.project(name));
    let mut daemon = f.spawn_isolated("");
    let claude = super::hook::Vendor::Claude.install(&f, &s, &a);
    let cursor = super::hook::Vendor::Cursor.install(&f, &s, &b);
    let db = journey::database(&f);
    let (hold_path, hold_listener) = listener(&f, "mixed-hold");
    let mut holder = spawn(
        &f,
        &s,
        &held,
        "mixed-hold",
        "clippy",
        None,
        Some(&hold_path),
    );
    let mut hold = running(&db, &mut holder, &hold_listener, &f, "mixed-hold");
    let (head_path, head_listener) = listener(&f, "mixed-head");
    let hook = claude_command(&f, &s, &a, &claude, "build", "mixed-head");
    let mut head = spawn(
        &f,
        &s,
        &a,
        "mixed-head",
        "build",
        Some(&hook),
        Some(&head_path),
    );
    queued(&db, &mut head, &f, "mixed-head");
    assert_eq!(
        last_decision(&db, &job_of(&db, head.child.id())).1,
        "cpu_budget"
    );
    // Spawn the second fitting job only after the first grant is observed.
    let lint = |n: usize| {
        let name = format!("mixed-test-{n}");
        let (path, listener) = listener(&f, &name);
        let hook = cursor_command(&f, &s, &b, &cursor, "test", &name);
        let child = spawn(&f, &s, &b, &name, "test", Some(&hook), Some(&path));
        (child, listener, name)
    };
    let mut fitting = vec![lint(0)];
    let (first, first_listener, first_name) = &mut fitting[0];
    let mut first_control = running(&db, first, first_listener, &f, first_name);
    assert_eq!(
        vendor_of(&db, head.child.id()).as_deref(),
        Some("claude-code")
    );
    assert_eq!(vendor_of(&db, first.child.id()).as_deref(), Some("cursor"));
    assert_eq!(
        last_decision(&db, &job_of(&db, first.child.id())).1,
        "backfill"
    );
    assert_queued(&db, &mut head, &marker(&f, "mixed-head"), "mixed-head");
    resources(&db);
    fitting.push(lint(1));
    let (second, _, second_name) = &mut fitting[1];
    queued(&db, second, &f, second_name);
    let (first, _, first_name) = &mut fitting[0];
    finish(first, &mut first_control, &f, first_name);
    // The second vendor used its turn: its next job waits for the head.
    let (second, _, second_name) = &mut fitting[1];
    assert_queued(&db, second, &marker(&f, second_name), second_name);
    assert_queued(&db, &mut head, &marker(&f, "mixed-head"), "mixed-head");
    finish(&mut holder, &mut hold, &f, "mixed-hold");
    let mut head_control = running(&db, &mut head, &head_listener, &f, "mixed-head");
    assert_eq!(last_decision(&db, &job_of(&db, head.child.id())).0, "admit");
    let (second, second_listener, second_name) = &mut fitting[1];
    assert_queued(&db, second, &marker(&f, second_name), second_name);
    resources(&db);
    finish(&mut head, &mut head_control, &f, "mixed-head");
    let mut control = running(&db, second, second_listener, &f, second_name);
    finish(second, &mut control, &f, second_name);
    let mut ids = vec![holder.child.id(), head.child.id()];
    ids.extend(fitting.iter().map(|(child, ..)| child.child.id()));
    released(&db, &ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}
