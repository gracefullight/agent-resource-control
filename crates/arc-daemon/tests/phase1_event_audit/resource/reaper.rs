//! Bounded Reaper decisions through the fixture daemon and owned CLI children.
use super::reaper_harness::{
    all_reaper_rows, end_session, job, orphanable, resource_state, rows, spawn_managed, Reaper,
    ELIGIBLE, ENDED,
};
use crate::{fixture, journey, native_exec, support};
use arc_core::process_identity::{probe, probe_live, IdentityStatus};
use arc_ipc::jobs::Outcome;
use std::{fs, io::Write};
#[test]
fn managed_fixture_cleans_up_on_unwind_before_accept_and_registration() {
    let _serial = support::serial();
    let reaper = Reaper::start();
    for stage in 0..3 {
        let mut identities = Vec::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut managed = spawn_managed(&reaper, &format!("unwind-{stage}"));
            if stage > 0 {
                managed.wait_for_identities();
                identities.push(managed.wrapper.clone().unwrap());
                identities.push(managed.child.clone().unwrap());
            }
            if stage == 2 {
                let (gate, _) = native_exec::accept(managed.listener.as_ref().unwrap());
                managed.gate = Some(gate);
            }
            panic!("injected fixture unwind at stage {stage}");
        }));
        assert!(result.is_err());
        assert!(!reaper.f.root.join("owned-cleanup-incomplete").exists());
        for identity in identities {
            assert!(
                matches!(
                    probe(&identity),
                    IdentityStatus::Missing | IdentityStatus::Mismatch
                ),
                "owned process remains after unwind: {identity:?}"
            );
        }
    }
    reaper.stop();
}

#[test]
fn reaper_retries_confirmed_outcome_after_completion_audit_failure() {
    let _serial = support::serial();
    let mut reaper = Reaper::start();
    let mut managed = orphanable(&reaper, "retry-completion");
    let id = managed.job().job_id.clone();
    end_session(&mut managed);
    reaper.pass(ENDED);
    reaper.pass(ELIGIBLE);
    journey::eventually("wrapper consuming wait outcome", || {
        job(&reaper.f, &id).outcome.is_some()
    });
    assert_eq!(
        job(&reaper.f, &id).outcome,
        Some(Outcome::Signaled {
            signal: libc::SIGTERM as u8,
            core_dumped: false
        })
    );
    assert_eq!(rows(&reaper.f, "gc.delete.started", &id).len(), 1);
    let prior = all_reaper_rows(&reaper.f);
    let db = fixture::database(&reaper.f);
    let count_operations = || {
        db.query_row("SELECT count(*) FROM gc_operations", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap()
    };
    let operations_before = count_operations();
    db.execute_batch("CREATE TRIGGER reject_gc_completion BEFORE INSERT ON audit_events WHEN NEW.event_type='gc.delete.completed' BEGIN SELECT RAISE(ABORT,'test audit failure'); END;").unwrap();
    reaper.pass(ELIGIBLE + 1);
    assert_eq!(all_reaper_rows(&reaper.f), prior);
    assert_eq!(count_operations(), operations_before);
    assert_eq!(
        resource_state(&reaper.f, &id),
        Some(("PROVEN".into(), "TERMINATING".into()))
    );
    db.execute_batch("DROP TRIGGER reject_gc_completion")
        .unwrap();

    reaper.pass(ELIGIBLE + 2);
    let completed = rows(&reaper.f, "gc.delete.completed", &id);
    assert_eq!(completed.len(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&completed[0].4).unwrap()["reason"],
        "TERMINATION_CONFIRMED"
    );
    assert!(rows(&reaper.f, "gc.delete.failed", &id).is_empty());
    assert_eq!(count_operations(), operations_before + 1);
    assert_eq!(
        resource_state(&reaper.f, &id),
        Some(("PROVEN".into(), "RECLAIMED".into()))
    );
    let after = all_reaper_rows(&reaper.f);
    assert_eq!(&after[..prior.len()], &prior);
    reaper.pass(ELIGIBLE + 3);
    assert_eq!(all_reaper_rows(&reaper.f), after);
    drop(db);
    drop(managed);
    reaper.stop();
}

#[test]
fn reaper_gc_events_follow_protection_refusal_and_observed_process_outcome() {
    let _serial = support::serial();
    let mut reaper = Reaper::start();
    let mut managed = orphanable(&reaper, "confirmed");
    let id = managed.job().job_id.clone();
    let child = managed.job().child.clone().unwrap();
    reaper.pass(10_000_000);
    assert_eq!(probe_live(&child), IdentityStatus::VerifiedMatch);
    assert_eq!(rows(&reaper.f, "gc.candidate.found", &id).len(), 1);
    let protected = rows(&reaper.f, "gc.candidate.protected", &id);
    assert_eq!(protected.len(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&protected[0].4).unwrap()["reason"],
        "SESSION_ACTIVE"
    );
    end_session(&mut managed);
    reaper.pass(ENDED);

    // Rejecting the audit insert rolls back the fenced claim. No signal is sent.
    let db = fixture::database(&reaper.f);
    db.execute_batch("CREATE TRIGGER reject_gc_start BEFORE INSERT ON audit_events WHEN NEW.event_type='gc.delete.started' BEGIN SELECT RAISE(ABORT,'test audit failure'); END;").unwrap();
    reaper.pass(ELIGIBLE);
    assert!(rows(&reaper.f, "gc.delete.started", &id).is_empty());
    assert_eq!(
        resource_state(&reaper.f, &id),
        Some(("PROVEN".into(), "TRACKED".into()))
    );
    assert_eq!(probe_live(&child), IdentityStatus::VerifiedMatch);
    db.execute_batch("DROP TRIGGER reject_gc_start").unwrap();
    drop(db);

    reaper.pass(ELIGIBLE + 1);
    let started = rows(&reaper.f, "gc.delete.started", &id);
    assert_eq!(started.len(), 1);
    assert!(rows(&reaper.f, "gc.delete.completed", &id).is_empty());
    assert_eq!(
        resource_state(&reaper.f, &id),
        Some(("PROVEN".into(), "TERMINATING".into()))
    );
    journey::eventually("wrapper consuming wait outcome", || {
        job(&reaper.f, &id).outcome.is_some()
    });
    assert_eq!(
        job(&reaper.f, &id).outcome,
        Some(Outcome::Signaled {
            signal: libc::SIGTERM as u8,
            core_dumped: false
        })
    );
    reaper.pass(ELIGIBLE + 2);
    let completed = rows(&reaper.f, "gc.delete.completed", &id);
    assert_eq!(completed.len(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&completed[0].4).unwrap()["reason"],
        "TERMINATION_CONFIRMED"
    );
    assert_eq!(
        resource_state(&reaper.f, &id),
        Some(("PROVEN".into(), "RECLAIMED".into()))
    );
    assert!(started[0].5 < completed[0].5);
    drop(managed);

    let mut refused = orphanable(&reaper, "refused");
    let failed_id = refused.job().job_id.clone();
    let failed_child = refused.job().child.clone().unwrap();
    end_session(&mut refused);
    reaper.pass(ENDED + 1_000_000);
    fs::write(reaper.control.join("fault-recorded-identity"), "request").unwrap();
    reaper.pass(ENDED + 1_600_000);
    let failed = rows(&reaper.f, "gc.delete.failed", &failed_id);
    assert_eq!(failed.len(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&failed[0].4).unwrap()["reason"],
        "WRAPPER_IDENTITY_MISMATCH"
    );
    assert_eq!(probe_live(&failed_child), IdentityStatus::VerifiedMatch);
    assert_eq!(
        resource_state(&reaper.f, &failed_id),
        Some(("PROVEN".into(), "TRACKED".into()))
    );
    assert!(rows(&reaper.f, "gc.delete.completed", &failed_id).is_empty());
    refused.gate.as_mut().unwrap().write_all(b"x").unwrap();
    journey::eventually("refused child exits on its own", || {
        job(&reaper.f, &failed_id).outcome.is_some()
    });
    assert_eq!(
        job(&reaper.f, &failed_id).outcome,
        Some(Outcome::Exited { code: 17 })
    );
    reaper.pass(ENDED + 1_600_001);
    assert!(rows(&reaper.f, "gc.delete.completed", &failed_id).is_empty());
    drop(refused);

    let prior = all_reaper_rows(&reaper.f);
    for row in &prior {
        assert!(!row.4.contains(reaper.f.root.to_str().unwrap()));
        assert!(!row.4.contains("arc-exec-fixture"));
        assert!(!row.4.contains("reclaimed_bytes"));
    }
    reaper.restart();
    reaper.pass(ENDED + 1_600_002);
    let after = all_reaper_rows(&reaper.f);
    assert_eq!(&after[..prior.len()], &prior);
    reaper.stop();
}
