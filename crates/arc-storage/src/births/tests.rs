use super::*;
use crate::gc_ledger::tests::TempDb;
use arc_ipc::{
    jobs::JobId,
    sweep::birth::{BirthClaim, BirthSource, LEVEL_PROVEN},
};

const JOB: &str = "0123456789abcdef0123456789abcdef";
const BOOT: &str = "00000000-0000-0000-0000-000000000001";

fn observer() -> ProcessIdentity {
    ProcessIdentity {
        pid: 4242,
        start_token: "1700000000000000".into(),
        boot_id: BOOT.into(),
    }
}

fn seed_job(c: &Connection) {
    c.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at)
         VALUES(?1,'UNKNOWN','UNKNOWN','OBSERVE','RUNNING',100)",
        [JOB],
    )
    .unwrap();
    let o = observer();
    c.execute(
        "INSERT INTO job_lifecycle(job_id,registered_at_ms,observer_pid,observer_start_token,
         observer_boot_id,observer_verified_at_ms,classification_reason,classification_uncertainty,
         observation_target,observation_status,observation_at_ms,observation_reason,revision,
         updated_at_ms,reason) VALUES(?1,100,?2,?3,?4,100,'UNRESOLVED_COMMAND','OBSERVE','NONE',
         'NOT_ATTACHED',100,'REGISTERED',1,100,'REGISTERED')",
        params![JOB, o.pid, o.start_token, o.boot_id],
    )
    .unwrap();
}

fn report(file: &str) -> BirthReport {
    BirthReport {
        kind: SweepKind::Worktree,
        source: BirthSource::Exec,
        job_id: JobId::try_from(JOB.to_owned()).unwrap(),
        observer: observer(),
        claim: BirthClaim {
            resource_type: "fixture_owned".into(),
            resource_identity: "/fixture/w".into(),
            canonical_path: Some("/fixture/w".into()),
            canonical_file_identity: Some(file.into()),
            process: Some(observer()),
            ownership_level: LEVEL_PROVEN.into(),
            evidence: vec!["managed_exec".into()],
        },
        uid: 501,
        executable: None,
        session_key: Some("s".repeat(64)),
        lease_id: None,
        exit_code: Some(0),
        observed_at_ms: 150,
        record_path: None,
        lease_open: None,
    }
}

#[test]
fn a_verified_birth_joins_one_resource_one_lease_and_its_birth_rows() {
    let mut db = TempDb::new("births");
    let c = db.connection();
    seed_job(c);
    assert!(job_observed_by(c, JOB, &observer()).unwrap());
    let mut other = observer();
    other.pid += 1;
    assert!(!job_observed_by(c, JOB, &other).unwrap());

    let first = record(c, &report("1:2"), 200).unwrap();
    let again = record(c, &report("1:2"), 300).unwrap();
    assert_eq!(first, again);
    let births = for_resource(c, &first).unwrap();
    assert_eq!(births.len(), 2);
    assert_eq!(births[0].kind, SweepKind::Worktree);
    assert_eq!(births[0].process, Some(observer()));
    assert_eq!(births[0].evidence, ["managed_exec"]);
    let (leases, level): (i64, String) = c
        .query_row(
            "SELECT (SELECT count(*) FROM resource_leases WHERE resource_id=?1 AND state='ACTIVE'),
             (SELECT ownership_level FROM resource_objects WHERE id=?1)",
            [&first],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((leases, level.as_str()), (1, LEVEL_PROVEN));
    // Different identity evidence for the same resource is never merged.
    assert_eq!(record(c, &report("9:9"), 400), Err(JobError::Conflict));
    assert_eq!(for_resource(c, &first).unwrap().len(), 2);
}

#[test]
fn a_start_claim_opens_the_lease_and_never_carries_an_exit_status() {
    let mut db = TempDb::new("births-lease");
    let c = db.connection();
    seed_job(c);
    let mut starting = report("1:2");
    starting.exit_code = None;
    starting.lease_open = Some(true);
    let resource = record(c, &starting, 200).unwrap();
    let lease = |c: &Connection| -> (String, Option<i64>) {
        c.query_row(
            "SELECT state,expires_at FROM resource_leases WHERE resource_id=?1",
            [&resource],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    assert_eq!(lease(c), (LEASE_ACTIVE.to_owned(), None));
    // The same command's record after its exit is a second birth of the
    // resource, not a rewrite of the start row.
    let exited = record(c, &report("1:2"), 300).unwrap();
    assert_eq!(exited, resource);
    assert_eq!(lease(c), (LEASE_ACTIVE.to_owned(), None));
    let observed: Vec<i64> = c
        .prepare(&format!(
            "SELECT observed_at FROM {} WHERE resource_id=?1 ORDER BY observed_at",
            table(SweepKind::Worktree)
        ))
        .unwrap()
        .query_map([&resource], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(observed, [150, 150]);
    // An open claim can never carry an exit status.
    let mut contradictory = starting;
    contradictory.exit_code = Some(0);
    assert_eq!(
        record(c, &contradictory, 400),
        Err(JobError::InvalidRequest)
    );
}

#[test]
fn conversation_and_cache_births_use_the_0017_table_and_read_back_with_the_rest() {
    let mut db = TempDb::new("births-gc");
    let c = db.connection();
    seed_job(c);
    let mut cache = report("3:4");
    cache.kind = SweepKind::Cache;
    cache.claim.resource_identity = "/fixture/app/target".into();
    cache.claim.canonical_path = Some("/fixture/app/target".into());
    let resource = record(c, &cache, 200).unwrap();
    let count = |table: &str| -> i64 {
        c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(
        (count("resource_births_gc"), count("resource_births")),
        (1, 0)
    );
    let births = for_resource(c, &resource).unwrap();
    assert_eq!(births.len(), 1);
    assert_eq!(births[0].kind, SweepKind::Cache);
    assert_eq!(table(SweepKind::Conversation), "resource_births_gc");
    assert_eq!(table(SweepKind::Process), "resource_births");
}

const JOB_B: &str = "fedcba9876543210fedcba9876543210";

/// A second tracked job of another vendor (`codex`), registered like `JOB`.
fn seed_codex_job(c: &Connection) {
    c.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,vendor_codex)
         VALUES(?1,'UNKNOWN','UNKNOWN','OBSERVE','RUNNING',100,'codex')",
        [JOB_B],
    )
    .unwrap();
    c.execute("UPDATE jobs SET vendor='claude-code' WHERE id=?1", [JOB])
        .unwrap();
}

fn owner_report(job: &str, session: char, level: &str) -> BirthReport {
    let mut report = report("1:2");
    report.job_id = JobId::try_from(job.to_owned()).unwrap();
    report.session_key = Some(session.to_string().repeat(64));
    report.claim.ownership_level = level.into();
    report
}

fn level_of(c: &Connection, resource: &str) -> String {
    c.query_row(
        "SELECT ownership_level FROM resource_objects WHERE id=?1",
        [resource],
        |r| r.get(0),
    )
    .unwrap()
}

/// SWP-024 merge rule: a second vendor's birth of the same identity with a
/// weaker level is merged, never a conflict. The one row takes the weaker
/// level and both owners keep their birth and lease.
#[test]
fn a_second_vendor_birth_with_a_weaker_level_merges_fail_safe_keeping_both_owners() {
    use crate::leases;
    use arc_ipc::sweep::birth::LEVEL_ATTESTED;
    let mut db = TempDb::new("births-merge");
    let c = db.connection();
    seed_job(c);
    seed_codex_job(c);
    let first = record(c, &owner_report(JOB, 'a', LEVEL_PROVEN), 200).unwrap();
    let second = record(c, &owner_report(JOB_B, 'b', LEVEL_ATTESTED), 300).unwrap();
    assert_eq!(first, second, "one resource row for both owners");
    assert_eq!(level_of(c, &first), LEVEL_ATTESTED, "the weaker level wins");
    // A later stronger birth never raises the merged level again.
    record(c, &owner_report(JOB, 'a', LEVEL_PROVEN), 400).unwrap();
    assert_eq!(level_of(c, &first), LEVEL_ATTESTED);
    let rows: i64 = c
        .query_row("SELECT count(*) FROM resource_objects", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    assert_eq!(for_resource(c, &first).unwrap().len(), 3);
    let owners = leases::owners(c, &first).unwrap();
    let listed: Vec<(&str, Option<&str>, bool)> = owners
        .iter()
        .map(|o| (o.holder.as_str(), o.vendor.as_deref(), o.active))
        .collect();
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    assert_eq!(
        listed,
        [
            (a.as_str(), Some("claude-code"), true),
            (b.as_str(), Some("codex"), true)
        ]
    );
    assert_eq!(weaker("ATTESTED", "PROVEN"), "ATTESTED");
    assert_eq!(weaker("PROVEN", "UNKNOWN"), "UNKNOWN");
    assert_eq!(weaker("PROVEN", "PROVEN"), "PROVEN");
}

/// NFR-021 item 2 storage: a released lease is ENDED with one audited
/// `session.closed` row (vendor and cause, no holder); a second release is
/// a no-op; the holder's next birth by starting makes the lease ACTIVE again.
#[test]
fn a_released_lease_is_ended_and_audited_once_and_a_new_birth_reactivates_it() {
    use crate::leases;
    let mut db = TempDb::new("births-release");
    let c = db.connection();
    seed_job(c);
    seed_codex_job(c);
    let resource = record(c, &owner_report(JOB, 'a', LEVEL_PROVEN), 200).unwrap();
    record(c, &owner_report(JOB_B, 'b', LEVEL_PROVEN), 210).unwrap();
    let active = leases::active_birth_leases(c, SweepKind::Worktree, &["fixture_owned"]).unwrap();
    assert_eq!(active.len(), 2);
    assert!(
        leases::active_birth_leases(c, SweepKind::Browser, &["fixture_owned"])
            .unwrap()
            .is_empty()
    );
    let codex = active.iter().find(|l| l.holder == "b".repeat(64)).unwrap();
    assert!(leases::release(
        c,
        &codex.id,
        SweepKind::Worktree,
        leases::CAUSE_PID_REUSED,
        500
    )
    .unwrap());
    assert!(
        !leases::release(c, &codex.id, SweepKind::Worktree, leases::CAUSE_EXITED, 600).unwrap()
    );
    assert_eq!(
        leases::release(
            c,
            "other:lease",
            SweepKind::Worktree,
            leases::CAUSE_EXITED,
            600
        ),
        Err(JobError::InvalidRequest)
    );
    let audit: Vec<(String, String, String)> = c
        .prepare(
            "SELECT event_type,entity_id,payload_redacted_json FROM audit_events
             WHERE event_type='session.closed'",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(audit.len(), 1, "{audit:?}");
    assert_eq!(audit[0].1, resource);
    let payload: serde_json::Value = serde_json::from_str(&audit[0].2).unwrap();
    assert_eq!(
        payload,
        serde_json::json!({"kind": "worktree", "lease": "released", "lease_state": "ENDED",
            "reason": "holder pid reused", "vendor": "codex"})
    );
    assert!(
        !audit[0].2.contains(&"b".repeat(64)),
        "no holder in the audit"
    );
    let states = |c: &Connection| -> Vec<bool> {
        leases::owners(c, &resource)
            .unwrap()
            .iter()
            .map(|o| o.active)
            .collect()
    };
    assert_eq!(states(c), [true, false]);
    c.execute(
        "INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state)
         VALUES('g1',?1,'r','e','DISCOVERED')",
        [&resource],
    )
    .unwrap();
    assert_eq!(leases::owners_of_ledger(c, "g1").unwrap().len(), 2);
    assert!(leases::owners_of_ledger(c, "missing").unwrap().is_empty());
    record(c, &owner_report(JOB_B, 'b', LEVEL_PROVEN), 700).unwrap();
    assert_eq!(states(c), [true, true], "a new birth reactivates the lease");
    let mut starting = owner_report(JOB_B, 'b', LEVEL_PROVEN);
    starting.exit_code = None;
    starting.lease_open = Some(true);
    record(c, &starting, 800).unwrap();
    assert_eq!(states(c), [true, true], "a start claim keeps it ACTIVE");
}
