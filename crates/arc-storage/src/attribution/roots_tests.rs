//! The Proven roots read: RUNNING managed jobs with verified children and
//! active leases only, failing closed over the bound.
use super::*;

fn database() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    crate::migration::migrate(&mut connection, crate::MIGRATIONS).unwrap();
    connection
}

#[test]
fn only_running_jobs_with_verified_children_and_active_leases_are_roots() {
    let db = database();
    let boot = "00000000-0000-4000-8000-000000000000";
    let rows = [
        ("a", "RUNNING", Some("claude-code"), Some(1)),
        ("b", "RUNNING", None, Some(1)),        // released permit
        ("c", "RUNNING", Some("cursor"), None), // ownership never verified
        ("d", "SUCCEEDED", Some("cursor"), Some(1)),
        ("e", "RUNNING", Some("cursor"), Some(1)), // no permit
        ("f", "RUNNING", Some("cursor"), Some(1)), // stale generation
    ];
    for (i, (id, state, vendor, verified)) in rows.into_iter().enumerate() {
        db.execute(
            "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,vendor)
             VALUES(?1,'BUILD','LOCAL','MANAGED',?2,0,?3)",
            params![id, state, vendor],
        )
        .unwrap();
        db.execute(
            "INSERT INTO job_lifecycle(job_id,registered_at_ms,observer_pid,observer_start_token,
               observer_boot_id,observer_verified_at_ms,child_pid,child_start_token,child_boot_id,
               child_verified_at_ms,classification_reason,classification_uncertainty,
               observation_target,observation_status,observation_at_ms,observation_reason,
               revision,updated_at_ms,reason)
             VALUES(?1,0,1,'1',?2,0,?3,'7',?2,?4,'r','NONE','CHILD','VERIFIED_MATCH',0,'r',1,0,'r')",
            params![id, boot, 100 + i as i64, verified],
        )
        .unwrap();
        let context = format!("{i:064x}");
        db.execute(
            "INSERT INTO traffic_entries(job_id,state,queued_at_ms,granted_at_ms,generation,context)
             VALUES(?1,'RUNNING',0,1,1,?2)",
            params![id, context],
        )
        .unwrap();
        if id != "c" && id != "e" {
            db.execute(
                "INSERT INTO permits(id,job_id,state,reserved_at,generation,released_at)
                 VALUES(?1,?1,?2,1,?4,?3)",
                params![
                    id,
                    if id == "b" { "RELEASED" } else { "ACTIVE" },
                    if id == "b" { Some(2) } else { None },
                    if id == "f" { 2 } else { 1 }
                ],
            )
            .unwrap();
        }
    }
    let roots = managed_roots(&db).unwrap();
    let found: Vec<_> = roots
        .iter()
        .map(|root| (root.identity.pid, root.vendor.as_str()))
        .collect();
    assert_eq!(found, vec![(100, "claude-code")]);
    assert_eq!(roots[0].identity.start_token, "7");
    db.execute(
        "UPDATE traffic_entries SET root_job_id='a',context=NULL WHERE job_id='e'",
        [],
    )
    .unwrap();
    assert_eq!(
        managed_roots(&db).unwrap().len(),
        2,
        "nested job shares the root lease"
    );
    db.execute(
        "UPDATE permits SET state='RELEASED',released_at=2 WHERE job_id='a'",
        [],
    )
    .unwrap();
    assert!(
        managed_roots(&db).unwrap().is_empty(),
        "released root lease proves neither job"
    );
}

#[test]
fn root_limit_fails_closed_instead_of_omitting_managed_jobs() {
    let mut db = database();
    let tx = db.transaction().unwrap();
    for i in 0..=MAX_MANAGED_ROOTS {
        let id = format!("job{i}");
        let context = format!("{i:064x}");
        tx.execute("INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at) VALUES(?1,'BUILD','LOCAL','SCHEDULED','RUNNING',0)", [&id]).unwrap();
        tx.execute("INSERT INTO job_lifecycle(job_id,registered_at_ms,observer_pid,observer_start_token,observer_boot_id,observer_verified_at_ms,child_pid,child_start_token,child_boot_id,child_verified_at_ms,classification_reason,classification_uncertainty,observation_target,observation_status,observation_at_ms,observation_reason,revision,updated_at_ms,reason) VALUES(?1,0,1,'1','00000000-0000-4000-8000-000000000000',0,2,'2','00000000-0000-4000-8000-000000000000',1,'r','NONE','CHILD','VERIFIED_MATCH',1,'r',1,1,'r')", [&id]).unwrap();
        tx.execute("INSERT INTO traffic_entries(job_id,state,queued_at_ms,granted_at_ms,generation,context) VALUES(?1,'RUNNING',0,1,1,?2)", params![id, context]).unwrap();
        tx.execute("INSERT INTO permits(id,job_id,state,reserved_at,generation) VALUES(?1,?1,'ACTIVE',1,1)", [&id]).unwrap();
    }
    tx.commit().unwrap();
    assert_eq!(managed_roots(&db), Err(JobError::IdentityUnavailable));
}

/// One `arcctl launch` registration as the launcher writes it.
fn launch(db: &Connection, id: &str, pid: i64) {
    let boot = "00000000-0000-4000-8000-000000000000";
    db.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,vendor,session_key)
         VALUES(?1,'UNKNOWN','UNKNOWN','OBSERVE','RUNNING',0,'cursor',?2)",
        params![id, "ab".repeat(32)],
    )
    .unwrap();
    db.execute(
        "INSERT INTO job_lifecycle(job_id,registered_at_ms,observer_pid,observer_start_token,
           observer_boot_id,observer_verified_at_ms,child_pid,child_start_token,child_boot_id,
           child_verified_at_ms,classification_reason,classification_uncertainty,
           observation_target,observation_status,observation_at_ms,observation_reason,
           revision,updated_at_ms,reason)
         VALUES(?1,0,1,'1',?2,0,?3,'7',?2,1,'UNRESOLVED_COMMAND','OBSERVE','CHILD',
           'VERIFIED_MATCH',0,'r',3,0,'r')",
        params![id, boot, pid],
    )
    .unwrap();
}

/// R-001 item 3: an `arcctl launch` registration (RUNNING UNKNOWN/OBSERVE,
/// verified child, declared vendor and session, no hook overhead, no
/// Traffic entry) is a root with its lifecycle revision as generation; a
/// hook registration, a direct run, an unverified, finished, governed or
/// Traffic-owned job is not.
#[test]
fn only_a_declared_launch_registration_is_a_lifecycle_root() {
    let db = database();
    let changes = [
        ("l1", ""),
        ("l2", "UPDATE jobs SET vendor=NULL,vendor_codex='codex' WHERE id=?1"),
        ("n1", "UPDATE jobs SET hook_overhead_ms=3 WHERE id=?1"),
        ("n2", "UPDATE jobs SET vendor=NULL WHERE id=?1"),
        ("n3", "UPDATE jobs SET session_key=NULL WHERE id=?1"),
        ("n4", "UPDATE job_lifecycle SET child_verified_at_ms=NULL WHERE job_id=?1"),
        ("n5", "UPDATE jobs SET state='SUCCEEDED' WHERE id=?1"),
        ("n6", "UPDATE jobs SET job_class='BUILD' WHERE id=?1"),
        (
            "n7",
            "INSERT INTO traffic_entries(job_id,state,queued_at_ms,granted_at_ms,generation,context)
             VALUES(?1,'RUNNING',0,1,1,'7777777777777777777777777777777777777777777777777777777777777777')",
        ),
    ];
    for (i, (id, change)) in changes.into_iter().enumerate() {
        launch(&db, id, 200 + i as i64);
        if !change.is_empty() {
            assert_eq!(db.execute(change, [id]).unwrap(), 1, "{id}");
        }
    }
    let roots = managed_roots(&db).unwrap();
    let found: Vec<_> = roots
        .iter()
        .map(|r| {
            (
                r.job_id.as_str(),
                r.identity.pid,
                r.vendor.as_str(),
                r.generation,
            )
        })
        .collect();
    assert_eq!(
        found,
        vec![("l1", 200, "cursor", 3), ("l2", 201, "codex", 3)]
    );
    // A revision change is a different generation: the scan's two reads
    // then disagree and that pass proves nothing for the root.
    db.execute("UPDATE job_lifecycle SET revision=4 WHERE job_id='l1'", [])
        .unwrap();
    assert_eq!(managed_roots(&db).unwrap()[0].generation, 4);
    db.execute(
        "UPDATE jobs SET state='SUCCEEDED' WHERE id IN ('l1','l2')",
        [],
    )
    .unwrap();
    assert!(
        managed_roots(&db).unwrap().is_empty(),
        "a finished launch proves nothing"
    );
}
