use super::*;
use arc_core::process_identity::ProcessIdentity;
use arc_ipc::{
    policy::launch::{LaunchRequest, LaunchResult},
    traffic::JobResult,
};
use std::process::Command;

fn owned_process() -> Child {
    Child(Command::new("/bin/sleep").arg("30").spawn().unwrap())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn governor_launch_refreshes_a_stale_native_lineage_after_root_attachment() {
    let f = Fixture::new(None).await;
    let Value::Job(GovernorJobResult::Traffic {
        result:
            JobResult::Granted {
                permit_generation,
                lineage_context,
                ..
            },
    }) = f.governor(enqueue(&f, 1)).await
    else {
        panic!("root did not receive its reservation")
    };
    let nested = owned_process();
    let observer = ProcessIdentity::capture(nested.0.id()).unwrap();
    let nested_id = f.id(2);
    let deadline = Instant::now() + Duration::from_secs(5);
    let Value::Job(GovernorJobResult::Traffic {
        result: JobResult::Reused { .. },
    }) = handle(
        f.client.clone(),
        Input::Job(GovernorJobRequest::Traffic {
            request: JobRequest::Enqueue {
                job_id: nested_id.clone(),
                observer: observer.clone(),
                classification: serde_json::from_value(serde_json::json!({
                    "classification": "BUILD",
                    "locality": "HOST_LOCAL",
                    "reason": "CARGO_BUILD",
                    "uncertainty": "NONE",
                }))
                .unwrap(),
                lineage_context: Some(lineage_context),
                project: None,
                event: None,
                usage: None,
                scheduling: None,
            },
        }),
        observer.pid,
        deadline,
    )
    .await
    .unwrap()
    else {
        panic!("nested request did not reuse the root reservation")
    };

    let root_child = owned_process();
    let root_child_identity = ProcessIdentity::capture(root_child.0.id()).unwrap();
    let attach = JobRequest::Attach {
        job_id: f.id(1),
        observer: f.owner.clone(),
        child: root_child_identity.clone(),
        permit_generation,
    };
    let mut other = arc_storage::open_and_migrate(f.path()).unwrap();
    let mut proofs = 0;
    let decision = handle_inner(
        f.client.clone(),
        Input::Launch(GovernorLaunchRequest::Reserved {
            request: LaunchRequest {
                job_id: nested_id.clone(),
                observer: observer.clone(),
                permit_generation,
            },
        }),
        observer.pid,
        deadline,
        |has_proof| {
            assert!(has_proof, "the real ancestry still exists");
            proofs += 1;
            if proofs == 1 {
                let evidence = repository::ChildEvidence::gather(&root_child_identity);
                assert!(matches!(
                    repository::attach(&mut other, &attach, &evidence, jobs::now()).unwrap(),
                    JobResult::Running {}
                ));
            }
        },
    )
    .await;
    let permit_snapshot = counts(&f);
    let fences: i64 = ro(&f).query_row(
        "SELECT count(*) FROM audit_events WHERE event_type='TRAFFIC_LAUNCH_FENCE' AND entity_id=?1",
        [nested_id.as_str()],
        |row| row.get(0),
    ).unwrap();
    drop(other);
    f.shutdown().await;
    let Value::Launch {
        result: GovernorLaunchResult::Reserved { result },
        fence: None,
    } = decision.expect("refresh the native proof after the root revision changes")
    else {
        panic!(
            "nested launch must reuse the existing reservation without releasing another permit"
        );
    };
    assert_eq!(*result, LaunchResult::Reused { permit_generation });
    assert_eq!(proofs, 2);
    assert_eq!(permit_snapshot, (1, 1));
    assert_eq!(fences, 0);
}
