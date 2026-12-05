use super::*;

/// A background turn in B cannot authorize a foreground job in A to pass an
/// earlier unknown-signal, unknown-vendor entry in A, even when only the
/// foreground TEST fits beside a held LINT reservation.
pub(super) fn run() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let [a, b, test_project, lint_project] =
        ["barrier-a", "barrier-b", "barrier-test", "barrier-lint"].map(|name| s.project(name));
    let mut daemon = f.spawn_isolated("");
    let cursor = super::super::hook::Vendor::Cursor.install(&f, &s, &a);
    let claude = super::super::hook::Vendor::Claude.install(&f, &s, &b);
    let db = journey::database(&f);
    let held = |project: &Path, name: &str, operation: &str| {
        let (path, listener) = listener(&f, name);
        let child = spawn(&f, &s, project, name, operation, None, Some(&path));
        (child, listener)
    };
    // Establish A's most recent BUILD turn, so B is selected when it queues.
    let (mut prior, prior_listener) = held(&a, "barrier-prior", "build");
    let mut prior_control = running(&db, &mut prior, &prior_listener, &f, "barrier-prior");
    finish(&mut prior, &mut prior_control, &f, "barrier-prior");
    let (mut test, test_listener) = held(&test_project, "barrier-test", "test");
    let mut test_control = running(&db, &mut test, &test_listener, &f, "barrier-test");
    let (mut lint, lint_listener) = held(&lint_project, "barrier-lint", "clippy");
    let mut lint_control = running(&db, &mut lint, &lint_listener, &f, "barrier-lint");
    let (mut unknown, unknown_listener) = held(&a, "barrier-unknown", "build");
    queued(&db, &mut unknown, &f, "barrier-unknown");
    let unknown_job = job_of(&db, unknown.child.id());
    let signal: String = db
        .query_row(
            "SELECT payload_redacted_json FROM audit_events WHERE id=?1",
            [format!("traffic-scheduling-{unknown_job}")],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(serde_json::from_str::<String>(&signal).unwrap(), "unknown");
    assert_eq!(vendor_of(&db, unknown.child.id()), None);
    let (fg_path, fg_listener) = listener(&f, "barrier-foreground");
    let (queued_path, queued_listener) = listener(&f, "barrier-foreground-queued");
    let hook = cursor_command(&f, &s, &a, &cursor, "test", "barrier-foreground");
    let mut fg = Session::start(
        &f,
        &s,
        &a,
        "barrier-foreground",
        Mode::ForegroundHook(&hook, &queued_path),
        &fg_path,
    );
    fg.queued(&db, &f, "barrier-foreground", "foreground");
    assert_eq!(vendor_of(&db, fg.pid()).as_deref(), Some("cursor"));
    // Pause the real wrapper after its first queued response. Policy decision
    // history coalesces repeated waits, so an arbitrary later poll need not
    // produce a new row. This checkpoint prevents a pre-release poll from
    // recording the same decision that we need to observe after TEST releases.
    let mut queued_control = accept_checkpoint(&queued_listener, "foreground queue checkpoint");
    let mut checkpoint = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(&mut queued_control),
        &mut checkpoint,
    )
    .unwrap();
    let checkpoint: serde_json::Value = serde_json::from_str(&checkpoint).unwrap();
    let fg_job = job_of(&db, fg.pid());
    assert_eq!(checkpoint["request"]["job_id"], fg_job);
    assert_eq!(last_decision(&db, &fg_job).1, "fifo");
    let (bg_path, bg_listener) = listener(&f, "barrier-background");
    let hook = claude_command(&f, &s, &b, &claude, "build", "barrier-background");
    let mut bg = Session::start(
        &f,
        &s,
        &b,
        "barrier-background",
        Mode::Background(&hook),
        &bg_path,
    );
    bg.queued(&db, &f, "barrier-background", "background");
    assert_eq!(vendor_of(&db, bg.pid()).as_deref(), Some("claude-code"));
    assert_eq!(counts(&db).0, 3);

    finish(&mut test, &mut test_control, &f, "barrier-test");
    released(&db, &[test.child.id()]);
    let decision = || {
        db.query_row(
            "SELECT COALESCE(MAX(rowid),0) FROM policy_decisions WHERE job_id=?1",
            [&fg_job],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    };
    let before = decision();
    queued_control.write_all(b"x").unwrap();
    eventually("foreground repolls with only LINT active", || {
        decision() > before || queue_state(&db, fg.pid()).as_deref() != Some("QUEUED")
    });
    assert_eq!(queue_state(&db, fg.pid()).as_deref(), Some("QUEUED"));
    assert_eq!(last_decision(&db, &fg_job).0, "wait");
    assert_eq!(starts(&marker(&f, "barrier-foreground")), 0);
    assert_queued(
        &db,
        &mut unknown,
        &marker(&f, "barrier-unknown"),
        "barrier-unknown",
    );
    assert_eq!(queue_state(&db, bg.pid()).as_deref(), Some("QUEUED"));
    resources(&db);

    finish(&mut lint, &mut lint_control, &f, "barrier-lint");
    let mut bg_control = bg.running(&db, &bg_listener, &f, "barrier-background");
    assert_eq!(last_decision(&db, &job_of(&db, bg.pid())).0, "admit");
    assert_eq!(queue_state(&db, fg.pid()).as_deref(), Some("QUEUED"));
    bg.finish(&mut bg_control, &f, "barrier-background");
    let mut unknown_control = running(&db, &mut unknown, &unknown_listener, &f, "barrier-unknown");
    assert_eq!(queue_state(&db, fg.pid()).as_deref(), Some("QUEUED"));
    finish(&mut unknown, &mut unknown_control, &f, "barrier-unknown");
    let mut fg_control = fg.running(&db, &fg_listener, &f, "barrier-foreground");
    fg.finish(&mut fg_control, &f, "barrier-foreground");
    released(
        &db,
        &[
            prior.child.id(),
            test.child.id(),
            lint.child.id(),
            unknown.child.id(),
            fg.pid(),
            bg.pid(),
        ],
    );
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}
