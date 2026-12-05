use super::*;
use crate::gc_ledger::{self as ledger, tests::TempDb, Candidate};
use arc_ipc::sweep::SweepKind;

const JOB: &str = "0123456789abcdef0123456789abcdef";

fn container(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn artifact(n: u8, volumes: &[&str]) -> Artifact {
    Artifact {
        container_id: container(n),
        job_id: JOB.into(),
        created: "2026-12-03T00:00:00.123456Z".into(),
        volumes: volumes
            .iter()
            .map(|name| ArtifactVolume {
                name: (*name).into(),
                created: "2026-12-03T00:00:00Z".into(),
            })
            .collect(),
    }
}

#[test]
fn ended_local_container_jobs_alone_are_listed_with_their_windows() {
    let mut db = TempDb::new("artifact-jobs");
    let c = db.connection();
    for (id, locality, finished) in [
        (JOB, "LOCAL_CONTAINER", Some(300)),
        ("1123456789abcdef0123456789abcdef", "LOCAL_CONTAINER", None),
        ("2123456789abcdef0123456789abcdef", "REMOTE", Some(300)),
    ] {
        c.execute(
            "INSERT INTO jobs(id,job_class,locality,enforcement,state,started_at,finished_at,created_at)
             VALUES(?1,'BUILD',?2,'OBSERVE','SUCCEEDED',150,?3,100)",
            params![id, locality, finished],
        )
        .unwrap();
    }
    assert_eq!(
        ended_container_jobs(c, 1_000).unwrap(),
        [ContainerJob {
            job_id: JOB.into(),
            start_ms: 100,
            end_ms: 300
        }]
    );
}

#[test]
fn an_artifact_is_recorded_once_with_its_volumes_and_released() {
    let mut db = TempDb::new("artifact-record");
    let c = db.connection();
    record(c, &artifact(1, &["v1", "v2"]), 10).unwrap();
    // A second record of the same container keeps the first one.
    record(c, &artifact(1, &["other"]), 20).unwrap();
    assert_eq!(recorded_jobs(c).unwrap(), [JOB]);
    assert_eq!(tracked(c).unwrap(), [artifact(1, &["v1", "v2"])]);
    release_volume(c, &container(1), "v1").unwrap();
    assert_eq!(tracked(c).unwrap(), [artifact(1, &["v2"])]);
    release(c, &container(1)).unwrap();
    assert!(tracked(c).unwrap().is_empty());
    let mut bad = artifact(2, &[]);
    bad.container_id = "web".into();
    assert!(matches!(record(c, &bad, 1), Err(JobError::InvalidRequest)));
}

#[test]
fn inventory_fields_name_only_an_attested_recorded_container() {
    let mut db = TempDb::new("artifact-inventory");
    let c = db.connection();
    record(c, &artifact(1, &["v1"]), 10).unwrap();
    let row = |identity: String, level: &str| {
        let candidate = Candidate {
            kind: SweepKind::Docker,
            resource_type: wire::RESOURCE_CONTAINER.into(),
            resource_identity: identity.clone(),
            canonical_path: Some(identity),
            canonical_file_identity: Some("t".into()),
            ownership_level: level.into(),
            ownership_evidence: "fixture".into(),
            gc_reason: "fixture".into(),
            catalogue_class: wire::CLASS_CONTAINER.into(),
            masked_path: "container x".into(),
            last_activity_at_ms: Some(1),
            last_activity_evidence: "fixture".into(),
            estimated: true,
            estimated_bytes: None,
        };
        match ledger::discover(c, &candidate, 10).unwrap() {
            ledger::Discovery::Found(row) | ledger::Discovery::Refreshed(row) => row.id,
            other => panic!("{other:?}"),
        }
    };
    let arc = row(container(1), LEVEL_ATTESTED);
    let engine = row(container(2), "A/Declared");
    // Attested but never captured: not ARC-created.
    let unrecorded = row(container(3), LEVEL_ATTESTED);
    assert_eq!(inventory_fields(c, &arc).unwrap(), Some(vec!["v1".into()]));
    assert_eq!(inventory_fields(c, &engine).unwrap(), None);
    assert_eq!(inventory_fields(c, &unrecorded).unwrap(), None);
}
