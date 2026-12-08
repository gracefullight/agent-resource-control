use super::super::*;
use super::common::*;

/// Wrappers spawned together, and parallel hook threads; the same bound as
/// the cancellation batches, well inside the CLI's fail-open budget.
const ENQUEUE_BATCH: usize = super::super::cancellation::BATCH;

struct Earlier {
    child: Owned,
    name: String,
    listener: UnixListener,
    completed: bool,
}

pub(super) fn run() {
    for same_project in [true, false] {
        scenario(same_project);
    }
}

fn scenario(same_project: bool) {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let held = s.project("vendor-holder");
    let a = s.project("vendor-a");
    let b = if same_project {
        a.clone()
    } else {
        s.project("vendor-b")
    };
    let mut daemon = f.spawn_isolated("");
    let claude = super::hook::Vendor::Claude.install(&f, &s, &a);
    let cursor = super::hook::Vendor::Cursor.install(&f, &s, &b);
    let db = journey::database(&f);
    let (hold_path, hold_listener) = listener(&f, "vendor-holder");
    let mut holder = spawn(
        &f,
        &s,
        &held,
        "vendor-holder",
        "build",
        None,
        Some(&hold_path),
    );
    let mut hold = running(&db, &mut holder, &hold_listener, &f, "vendor-holder");

    // Test time: the 100 installed-hook passes and enqueues were sequential,
    // about a third of this scenario's time in hook processes. Each hook
    // response depends only on its own event and the daemon's unchanged
    // switch state, and every response is still checked by `returned_command`;
    // the hooks now run in ENQUEUE_BATCH parallel threads before the
    // enqueues. No assertion here depends on the order among the A jobs, so
    // each batch of wrappers is spawned together and every wrapper is then
    // observed QUEUED, with no start, before the next batch and before B.
    let names: Vec<String> = (0..100).map(|index| format!("vendor-a-{index}")).collect();
    let hooks: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = names
            .chunks(names.len().div_ceil(ENQUEUE_BATCH))
            .map(|chunk| {
                let (f, s, a, claude) = (&f, &s, &a, &claude);
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|name| claude_command(f, s, a, claude, "build", name))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    let jobs: Vec<_> = names.iter().zip(&hooks).collect();
    let mut earlier = Vec::new();
    for batch in jobs.chunks(ENQUEUE_BATCH) {
        let mut spawned = Vec::new();
        for &(name, hook) in batch {
            let (path, listener) = listener(&f, name);
            let child = spawn(&f, &s, &a, name, "build", Some(hook), Some(&path));
            spawned.push((child, name.clone(), listener));
        }
        for (mut child, name, listener) in spawned {
            queued(&db, &mut child, &f, &name);
            earlier.push(Earlier {
                child,
                name,
                listener,
                completed: false,
            });
        }
    }
    let (other_path, other_listener) = listener(&f, "vendor-b");
    let mut event = super::hook::Vendor::Cursor.recorded();
    event["cwd"] = serde_json::json!(&b);
    event["tool_input"]["cwd"] = serde_json::json!(&b);
    event["tool_use_id"] = serde_json::json!("vendor-b");
    let hook = super::hook::Vendor::Cursor.returned_command(&f, &s, &b, &cursor, &event);
    let mut other = spawn(
        &f,
        &s,
        &b,
        "vendor-b",
        "build",
        Some(&hook),
        Some(&other_path),
    );
    queued(&db, &mut other, &f, "vendor-b");
    assert_eq!(counts(&db), (101, 1, 1));
    let job_b = job_of(&db, other.child.id());
    let job_a = job_of(&db, earlier[0].child.child.id());
    let pair: (String,String,String,String)=db.query_row(
        "SELECT a.project_key,b.project_key,COALESCE(ja.vendor,ja.vendor_codex),COALESCE(jb.vendor,jb.vendor_codex) \
         FROM traffic_entries a, traffic_entries b JOIN jobs jb ON jb.id=b.job_id JOIN jobs ja ON ja.id=a.job_id WHERE a.job_id=?1 AND b.job_id=?2",
        [&job_a,&job_b], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert_eq!(pair.0 == pair.1, same_project);
    assert_eq!((&*pair.2, &*pair.3), ("claude-code", "cursor"));
    assert_eq!(last_decision(&db, &job_b).0, "wait");
    resources(&db);
    finish(&mut holder, &mut hold, &f, "vendor-holder");
    // An earlier granted child must remain alive until the daemon attaches
    // its identity. Without this barrier a fast child can exit before that
    // observation and make the attachment assertion host-speed dependent.
    loop {
        eventually("a vendor fairness grant", || {
            granted(&db, other.child.id())
                || earlier
                    .iter()
                    .any(|job| !job.completed && granted(&db, job.child.child.id()))
        });
        if let Some(job) = earlier
            .iter_mut()
            .find(|job| !job.completed && granted(&db, job.child.child.id()))
        {
            let mut control = running(&db, &mut job.child, &job.listener, &f, &job.name);
            finish(&mut job.child, &mut control, &f, &job.name);
            job.completed = true;
            assert!(
                earlier.iter().filter(|job| job.completed).count() <= 1,
                "more than one earlier vendor job was granted before the other vendor"
            );
        } else {
            break;
        }
    }
    let mut other_control = running(&db, &mut other, &other_listener, &f, "vendor-b");
    let before=earlier.iter().filter(|job| {
        db.query_row("SELECT t.granted_at_ms IS NOT NULL FROM traffic_entries t JOIN job_lifecycle l ON l.job_id=t.job_id WHERE l.observer_pid=?1", [job.child.child.id()], |r|r.get::<_,bool>(0)).unwrap()
    }).count();
    assert!(
        before <= 1,
        "{before} earlier vendor jobs granted after the other vendor queued"
    );
    let reason = last_decision(&db, &job_b);
    assert_eq!(reason.0, "admit");
    assert_eq!(
        reason.1,
        if same_project {
            "vendor_fair_turn"
        } else {
            "project_fair_turn"
        }
    );
    resources(&db);
    let mut completed = 0;
    let mut cancelled = 0;
    for batch in earlier.chunks_mut(cancellation::BATCH) {
        for job in batch.iter() {
            if !job.completed && queue_state(&db, job.child.child.id()).as_deref() == Some("QUEUED")
            {
                cancellation::signal(&job.child);
            }
        }
        for job in batch {
            let status = (!job.completed).then(|| job.child.wait(&job.name).unwrap());
            let (state,attached):(String,Option<u32>)=db.query_row(
            "SELECT t.state,l.child_pid FROM traffic_entries t JOIN job_lifecycle l ON l.job_id=t.job_id WHERE l.observer_pid=?1",
            [job.child.child.id()], |r|Ok((r.get(0)?,r.get(1)?))).unwrap();
            if state == "COMPLETED" {
                completed += 1;
                assert!(job.completed);
                assert!(attached.is_some());
                assert_eq!(starts(&marker(&f, &job.name)), 1);
            } else {
                assert_eq!(state, "CANCELLED");
                assert!(!status.unwrap().success());
                assert!(attached.is_none());
                assert_eq!(starts(&marker(&f, &job.name)), 0);
                cancelled += 1;
            }
        }
    }
    assert_eq!(completed, before);
    assert_eq!(completed + cancelled, 100);
    finish(&mut other, &mut other_control, &f, "vendor-b");
    let mut released_ids = vec![holder.child.id(), other.child.id()];
    released_ids.extend(earlier.iter().filter_map(|job| {
        (queue_state(&db, job.child.child.id()).as_deref() == Some("COMPLETED"))
            .then_some(job.child.child.id())
    }));
    released(&db, &released_ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}
