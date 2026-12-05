use super::super::*;
use super::common::*;

/// Build turns from changing projects cannot reset the older build's age.
/// The later test and lint would both fit after the third build releases; they
/// must not pass it, and the next new project must still receive its turn.
pub(super) fn changing_project_turns_keep_age() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let [a, b, c, d, e, test_project, lint_project] = [
        "age-anchor-a",
        "age-anchor-b",
        "age-anchor-c",
        "age-anchor-d",
        "age-anchor-e",
        "age-anchor-test",
        "age-anchor-lint",
    ]
    .map(|name| s.project(name));
    let mut daemon = f.spawn_isolated("");
    let installed = super::hook::Vendor::Claude.install(&f, &s, &test_project);
    let db = journey::database(&f);
    let held = |project: &Path, name: &str, operation: &str| {
        let (path, listener) = listener(&f, name);
        let child = spawn(&f, &s, project, name, operation, None, Some(&path));
        (child, listener)
    };
    let (mut holder, holder_listener) = held(&a, "anchor-holder", "build");
    let mut hold = running(&db, &mut holder, &holder_listener, &f, "anchor-holder");
    let (mut older, older_listener) = held(&a, "anchor-older", "build");
    queued(&db, &mut older, &f, "anchor-older");
    let (mut backlog, backlog_listener) = held(&a, "anchor-backlog", "build");
    queued(&db, &mut backlog, &f, "anchor-backlog");
    let (mut first, first_listener) = held(&b, "anchor-first", "build");
    queued(&db, &mut first, &f, "anchor-first");
    let (mut second, second_listener) = held(&c, "anchor-second", "build");
    queued(&db, &mut second, &f, "anchor-second");
    finish(&mut holder, &mut hold, &f, "anchor-holder");
    let mut first_control = running(&db, &mut first, &first_listener, &f, "anchor-first");
    assert_eq!(
        last_decision(&db, &job_of(&db, first.child.id())).1,
        "project_fair_turn"
    );
    assert_queued(&db, &mut older, &marker(&f, "anchor-older"), "anchor-older");
    resources(&db);
    finish(&mut first, &mut first_control, &f, "anchor-first");
    let mut second_control = running(&db, &mut second, &second_listener, &f, "anchor-second");
    assert_eq!(
        last_decision(&db, &job_of(&db, second.child.id())).1,
        "project_fair_turn"
    );
    assert_queued(&db, &mut older, &marker(&f, "anchor-older"), "anchor-older");
    let (mut third, third_listener) = held(&d, "anchor-third", "build");
    queued(&db, &mut third, &f, "anchor-third");
    let (short_path, short_listener) = listener(&f, "anchor-short");
    let hook = claude_command(&f, &s, &test_project, &installed, "test", "anchor-short");
    let mut short = spawn(
        &f,
        &s,
        &test_project,
        "anchor-short",
        "test",
        Some(&hook),
        Some(&short_path),
    );
    queued(&db, &mut short, &f, "anchor-short");
    let (mut fitting, fitting_listener) = held(&lint_project, "anchor-fitting", "clippy");
    queued(&db, &mut fitting, &f, "anchor-fitting");
    // E queues before D's grant, so an unrelated project grant cannot keep
    // the aged A project waiting indefinitely as more projects arrive.
    let (mut next, next_listener) = held(&e, "anchor-next", "build");
    queued(&db, &mut next, &f, "anchor-next");
    finish(&mut second, &mut second_control, &f, "anchor-second");

    eventually("a grant after two project turns", || {
        [&third, &older, &next, &short, &fitting]
            .iter()
            .any(|child| granted(&db, child.child.id()))
    });
    assert!(
        granted(&db, third.child.id()),
        "a preference reset the older waiter's age"
    );
    assert_queued(&db, &mut short, &marker(&f, "anchor-short"), "anchor-short");
    assert_queued(
        &db,
        &mut fitting,
        &marker(&f, "anchor-fitting"),
        "anchor-fitting",
    );
    let mut third_control = running(&db, &mut third, &third_listener, &f, "anchor-third");
    assert_eq!(
        last_decision(&db, &job_of(&db, third.child.id())).1,
        "project_fair_turn"
    );
    finish(&mut third, &mut third_control, &f, "anchor-third");

    eventually("the aged project receives a turn", || {
        [&older, &next, &short, &fitting]
            .iter()
            .any(|child| granted(&db, child.child.id()))
    });
    assert!(
        granted(&db, older.child.id()),
        "new projects starved the aged build"
    );
    let mut older_control = running(&db, &mut older, &older_listener, &f, "anchor-older");
    assert_eq!(
        last_decision(&db, &job_of(&db, older.child.id())).1,
        "aged_turn"
    );
    for (child, name) in [
        (&mut next, "anchor-next"),
        (&mut short, "anchor-short"),
        (&mut fitting, "anchor-fitting"),
    ] {
        assert_queued(&db, child, &marker(&f, name), name);
    }
    resources(&db);
    finish(&mut older, &mut older_control, &f, "anchor-older");

    // Project E queued before one A grant; it must precede A's backlog.
    let mut next_control = running(&db, &mut next, &next_listener, &f, "anchor-next");
    assert_queued(
        &db,
        &mut backlog,
        &marker(&f, "anchor-backlog"),
        "anchor-backlog",
    );
    assert_eq!(
        last_decision(&db, &job_of(&db, next.child.id())).1,
        "project_fair_turn"
    );
    resources(&db);
    finish(&mut next, &mut next_control, &f, "anchor-next");
    let mut backlog_control = running(&db, &mut backlog, &backlog_listener, &f, "anchor-backlog");
    finish(&mut backlog, &mut backlog_control, &f, "anchor-backlog");
    let mut short_control = running(&db, &mut short, &short_listener, &f, "anchor-short");
    resources(&db);
    finish(&mut short, &mut short_control, &f, "anchor-short");
    let mut fitting_control = running(&db, &mut fitting, &fitting_listener, &f, "anchor-fitting");
    resources(&db);
    finish(&mut fitting, &mut fitting_control, &f, "anchor-fitting");
    released(
        &db,
        &[
            holder.child.id(),
            older.child.id(),
            backlog.child.id(),
            first.child.id(),
            second.child.id(),
            third.child.id(),
            next.child.id(),
            short.child.id(),
            fitting.child.id(),
        ],
    );
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}

/// A vendor turn composed with an aged backlog keeps the project bound. A
/// holds the only build permit and queues two Claude Code builds; three
/// unattributed projects age A; Cursor builds of C and B queue before A's
/// aged grant. After C uses Cursor's turn, the Claude Code vendor turn may not
/// grant A's second job: A already passed B once, so B runs first.
pub(super) fn vendor_turn_keeps_project_bound() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let [a, b, c, d, e, g] = [
        "bound-a", "bound-b", "bound-c", "bound-d", "bound-e", "bound-f",
    ]
    .map(|name| s.project(name));
    let mut daemon = f.spawn_isolated("");
    let claude = super::hook::Vendor::Claude.install(&f, &s, &a);
    let cursor = super::hook::Vendor::Cursor.install(&f, &s, &b);
    let db = journey::database(&f);
    let start = |project: &Path, name: &str, hook: Option<String>| {
        let (path, listener) = listener(&f, name);
        let child = spawn(&f, &s, project, name, "build", hook.as_deref(), Some(&path));
        (child, listener)
    };
    let (mut holder, holder_listener) = start(&a, "bound-holder", None);
    let mut hold = running(&db, &mut holder, &holder_listener, &f, "bound-holder");
    let plan: [(&str, &Path, Option<&str>); 7] = [
        ("bound-a1", &a, Some("claude-code")),
        ("bound-a2", &a, Some("claude-code")),
        ("bound-d", &d, None),
        ("bound-e", &e, None),
        ("bound-f", &g, None),
        ("bound-c", &c, Some("cursor")),
        ("bound-b", &b, Some("cursor")),
    ];
    let mut jobs = Vec::new();
    for (name, project, vendor) in plan {
        let hook = match vendor {
            Some("claude-code") => Some(claude_command(&f, &s, project, &claude, "build", name)),
            Some(_) => Some(cursor_command(&f, &s, project, &cursor, "build", name)),
            None => None,
        };
        let (mut child, listener) = start(project, name, hook);
        queued(&db, &mut child, &f, name);
        assert_eq!(
            vendor_of(&db, child.child.id()).as_deref(),
            vendor,
            "{name}"
        );
        jobs.push((name, child, listener));
    }
    assert_eq!(counts(&db), (7, 1, 1));
    let observers: Vec<u32> = jobs.iter().map(|(_, child, _)| child.child.id()).collect();
    finish(&mut holder, &mut hold, &f, "bound-holder");

    let expected = [
        ("bound-d", Some("project_fair_turn")),
        ("bound-e", Some("project_fair_turn")),
        ("bound-f", Some("project_fair_turn")),
        ("bound-a1", Some("aged_turn")),
        ("bound-c", Some("project_fair_turn")),
        ("bound-b", Some("project_fair_turn")),
        ("bound-a2", None),
    ];
    for (turn, reason) in expected {
        eventually("the next single build grant", || {
            jobs.iter()
                .any(|(_, child, _)| granted(&db, child.child.id()))
        });
        let index = jobs.iter().position(|(name, _, _)| *name == turn).unwrap();
        let (name, mut child, listener) = jobs.remove(index);
        assert!(
            granted(&db, child.child.id()),
            "{turn} was not the next grant"
        );
        // Every other waiter is still queued, with its child never started.
        for (other, waiter, _) in &mut jobs {
            assert_queued(&db, waiter, &marker(&f, other), other);
        }
        if name == "bound-b" {
            // A was granted once after B queued; its backlog still waits.
            assert!(jobs.iter().all(|(other, _, _)| *other == "bound-a2"));
        }
        let mut control = running(&db, &mut child, &listener, &f, name);
        let decision = last_decision(&db, &job_of(&db, child.child.id()));
        assert_eq!(decision.0, "admit", "{name}");
        if let Some(reason) = reason {
            assert_eq!(decision.1, reason, "{name}");
        }
        resources(&db);
        finish(&mut child, &mut control, &f, name);
    }
    let mut ids = vec![holder.child.id()];
    ids.extend(observers);
    released(&db, &ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}

/// TEST and LINT hold the whole default CPU budget. B's Cursor TEST, A's
/// unknown BUILD and A's Claude Code BUILD then queue. When the TEST holder
/// releases, the queued TEST fits beside the running LINT and starts before
/// LINT releases; neither BUILD, which cannot fit, holds it back. The BUILDs
/// then run in A's FIFO order once the budget allows, each exactly once.
pub(super) fn runnable_test_is_not_held_behind_an_unfittable_build() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let [a, b, test_home, lint_home] =
        ["fit-a", "fit-b", "fit-test-holder", "fit-lint-holder"].map(|name| s.project(name));
    let mut daemon = f.spawn_isolated("");
    let claude = super::hook::Vendor::Claude.install(&f, &s, &a);
    let cursor = super::hook::Vendor::Cursor.install(&f, &s, &b);
    let db = journey::database(&f);
    let start = |project: &Path, name: &str, operation: &str, hook: Option<String>| {
        let (path, listener) = listener(&f, name);
        let child = spawn(
            &f,
            &s,
            project,
            name,
            operation,
            hook.as_deref(),
            Some(&path),
        );
        (child, listener)
    };
    let (mut test_holder, test_listener) = start(&test_home, "fit-test-holder", "test", None);
    let mut test_hold = running(&db, &mut test_holder, &test_listener, &f, "fit-test-holder");
    let (mut lint_holder, lint_listener) = start(&lint_home, "fit-lint-holder", "clippy", None);
    let mut lint_hold = running(&db, &mut lint_holder, &lint_listener, &f, "fit-lint-holder");
    resources(&db);
    let hook = cursor_command(&f, &s, &b, &cursor, "test", "fit-test");
    let (mut test, test_listener) = start(&b, "fit-test", "test", Some(hook));
    queued(&db, &mut test, &f, "fit-test");
    let (mut unknown, unknown_listener) = start(&a, "fit-unknown", "build", None);
    queued(&db, &mut unknown, &f, "fit-unknown");
    let hook = claude_command(&f, &s, &a, &claude, "build", "fit-claude");
    let (mut claude_build, claude_listener) = start(&a, "fit-claude", "build", Some(hook));
    queued(&db, &mut claude_build, &f, "fit-claude");
    assert_eq!(vendor_of(&db, test.child.id()).as_deref(), Some("cursor"));
    assert_eq!(vendor_of(&db, unknown.child.id()), None);
    assert_eq!(
        vendor_of(&db, claude_build.child.id()).as_deref(),
        Some("claude-code")
    );
    assert_eq!(counts(&db), (3, 2, 2));

    finish(&mut test_holder, &mut test_hold, &f, "fit-test-holder");
    let mut test_control = running(&db, &mut test, &test_listener, &f, "fit-test");
    // LINT is still running with its permit; both BUILDs still wait.
    assert!(lint_holder.child.try_wait().unwrap().is_none());
    assert_eq!(counts(&db), (2, 2, 3));
    for (child, name) in [
        (&mut unknown, "fit-unknown"),
        (&mut claude_build, "fit-claude"),
    ] {
        assert_queued(&db, child, &marker(&f, name), name);
        assert_eq!(starts(&marker(&f, name)), 0);
    }
    resources(&db);
    finish(&mut test, &mut test_control, &f, "fit-test");
    finish(&mut lint_holder, &mut lint_hold, &f, "fit-lint-holder");

    let mut unknown_control = running(&db, &mut unknown, &unknown_listener, &f, "fit-unknown");
    assert_queued(
        &db,
        &mut claude_build,
        &marker(&f, "fit-claude"),
        "fit-claude",
    );
    resources(&db);
    finish(&mut unknown, &mut unknown_control, &f, "fit-unknown");
    let mut claude_control = running(&db, &mut claude_build, &claude_listener, &f, "fit-claude");
    resources(&db);
    finish(&mut claude_build, &mut claude_control, &f, "fit-claude");
    released(
        &db,
        &[
            test_holder.child.id(),
            lint_holder.child.id(),
            test.child.id(),
            unknown.child.id(),
            claude_build.child.id(),
        ],
    );
    assert_eq!(counts(&db), (0, 0, 5));
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}
