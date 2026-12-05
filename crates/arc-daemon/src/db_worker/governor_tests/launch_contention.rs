use super::*;
use arc_ipc::policy::launch::{LaunchAck, LaunchRequest, LaunchResult};
use std::{io::Write, process::Stdio};

#[tokio::test(start_paused = true)]
async fn governor_cross_class_ready_contention_retries_without_releasing_a_second_child() {
    let time = ManualTime::new();
    let f = Fixture::frozen().await;
    let first = admit(&f, 1, "TEST", "CARGO_TEST").await;
    let second = admit(&f, 2, "LINT", "CARGO_CLIPPY").await;
    assert_ne!(first.permit_generation, second.permit_generation);
    assert_eq!(counts(&f), (2, 2));
    let (a, server_a, _) = controlled_connect(&f).await;
    let (b, server_b, _) = controlled_connect(&f).await;
    assert_ready(&a, &first).await;

    let blocked = launch(&b, &second).await;
    let fences_while_held = (fence_count(&f, &first), fence_count(&f, &second));
    let second_job = arc_storage::jobs::get(&ro(&f), &second.job_id)
        .unwrap()
        .unwrap();
    let second_started = marker(&f, &second).exists();
    let permits_while_held = counts(&f);
    // A request for the first job must remain uncertain with no second release.
    let replay = launch(&b, &first).await;
    // Drop the lease before asserting the snapshots so a failing test cannot
    // strand the frozen meter waiting for it.
    start_and_complete(&f, &a, &first, 17).await;
    assert_eq!(
        blocked.status,
        arc_ipc::STATUS_OK,
        "second launch while the first READY was held: {:?}",
        blocked.error.as_ref().map(|error| &error.code)
    );
    assert_eq!(
        decode_launch_result(&blocked.result.unwrap()).unwrap(),
        GovernorLaunchResult::Retry {}
    );
    assert_eq!(fences_while_held, (1, 0));
    assert!(second_job.child.is_none());
    assert!(!second_started);
    assert_eq!(permits_while_held, (2, 2));
    assert_eq!(
        decode_launch_result(&replay.result.unwrap()).unwrap(),
        GovernorLaunchResult::Unconfirmed {}
    );
    assert_eq!(counts(&f), (2, 1));
    assert!(matches!(poll(&f, 2).await, GovernorJobResult::Traffic {
        result: arc_ipc::traffic::JobResult::Granted { permit_generation, .. }
    } if permit_generation == second.permit_generation));
    assert_ready(&b, &second).await;
    start_and_complete(&f, &b, &second, 23).await;
    assert_eq!(fence_count(&f, &second), 1);
    assert_eq!(counts(&f), (2, 0));
    close(a, server_a).await;
    close(b, server_b).await;
    time.finish().await;
    tokio::time::resume();
    f.shutdown().await;
}

async fn admit(f: &Fixture, n: u32, class: &str, reason: &str) -> LaunchRequest {
    let mut input = enqueue(f, n);
    let Input::Job(GovernorJobRequest::Traffic {
        request: JobRequest::Enqueue { classification, .. },
    }) = &mut input
    else {
        unreachable!()
    };
    *classification = serde_json::from_value(serde_json::json!({
        "classification":class,"locality":"HOST_LOCAL","reason":reason,"uncertainty":"NONE"
    }))
    .unwrap();
    let Value::Job(GovernorJobResult::Traffic {
        result: arc_ipc::traffic::JobResult::Granted {
            permit_generation, ..
        },
    }) = f.governor(input).await
    else {
        panic!("expected independent {class} grant")
    };
    LaunchRequest {
        job_id: f.id(n),
        observer: f.owner.clone(),
        permit_generation,
    }
}

async fn launch(client: &tokio::net::UnixStream, input: &LaunchRequest) -> Response {
    request(
        client,
        OPERATION_LAUNCH,
        serde_json::json!(GovernorLaunchRequest::Reserved {
            request: input.clone()
        }),
    )
    .await
}

async fn assert_ready(client: &tokio::net::UnixStream, input: &LaunchRequest) {
    let reply = launch(client, input).await;
    let result =
        decode_launch_result(reply.result.as_ref().unwrap_or_else(|| panic!("{reply:?}"))).unwrap();
    assert!(matches!(result, GovernorLaunchResult::Reserved { result }
        if matches!(*result, LaunchResult::Ready { permit_generation, .. } if permit_generation == input.permit_generation)));
}

fn fence_count(f: &Fixture, input: &LaunchRequest) -> u32 {
    ro(f)
        .query_row(
            "SELECT count(*) FROM audit_events WHERE id=?1 AND event_type='TRAFFIC_LAUNCH_FENCE'",
            [format!("traffic-launch-{}", input.job_id.as_str())],
            |r| r.get(0),
        )
        .unwrap()
}

fn marker(f: &Fixture, input: &LaunchRequest) -> std::path::PathBuf {
    f.path().with_file_name(input.job_id.as_str())
}

async fn start_and_complete(
    f: &Fixture,
    client: &tokio::net::UnixStream,
    input: &LaunchRequest,
    code: u8,
) {
    let marker = marker(f, input);
    let mut child = Child(
        std::process::Command::new("/bin/sh")
            .env_clear()
            .env("HOME", marker.parent().unwrap())
            .env("PATH", "/usr/bin:/bin")
            .args([
                "-c",
                "printf '%s\\n' \"$$\" >> \"$1\"; IFS= read -r line; exit \"$2\"",
                "launch-fixture",
            ])
            .arg(&marker)
            .arg(code.to_string())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let identity = child.identity();
    let ack = GovernorLaunchAck::Reserved {
        ack: LaunchAck::Started {
            job_id: input.job_id.clone(),
            observer: f.owner.clone(),
            permit_generation: input.permit_generation,
            child: identity.clone(),
        },
    };
    assert_eq!(
        request(client, OPERATION_LAUNCH_ACK, serde_json::json!(ack))
            .await
            .status,
        arc_ipc::STATUS_OK
    );
    f.traffic(JobRequest::Attach {
        job_id: input.job_id.clone(),
        observer: f.owner.clone(),
        child: identity.clone(),
        permit_generation: input.permit_generation,
    })
    .await;
    child.0.stdin.take().unwrap().write_all(b"exit\n").unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "native child {} did not exit",
            identity.pid
        );
        tokio::task::yield_now().await;
    };
    assert_eq!(status.code(), Some(i32::from(code)));
    assert_eq!(
        std::fs::read_to_string(marker).unwrap(),
        format!("{}\n", identity.pid)
    );
    let outcome = Outcome::Exited { code };
    f.traffic(JobRequest::Complete {
        job_id: input.job_id.clone(),
        observer: f.owner.clone(),
        permit_generation: input.permit_generation,
        outcome: outcome.clone(),
    })
    .await;
    let job = arc_storage::jobs::get(&ro(f), &input.job_id)
        .unwrap()
        .unwrap();
    assert_eq!(job.child.as_ref(), Some(&identity));
    assert_eq!(job.outcome.as_ref(), Some(&outcome));
}
