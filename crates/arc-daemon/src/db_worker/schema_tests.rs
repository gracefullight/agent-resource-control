//! The new assessment keeps cancellation, deadline, one-worker and join guarantees.
use super::*;

#[tokio::test]
async fn schema_assessment_cancellation_deadline_and_shutdown_keep_worker_owned() {
    for mode in ["cancel", "deadline", "shutdown"] {
        let database = Database::new();
        let mut connection = database.open();
        let (started, observed) = sync_mpsc::sync_channel(1);
        let (release, receiver) = sync_mpsc::sync_channel(1);
        let mut once = Some(receiver);
        connection
            .authorizer(Some(move |context: rusqlite::hooks::AuthContext<'_>| {
                if matches!(
                    context.action,
                    rusqlite::hooks::AuthAction::Pragma {
                        pragma_name: "user_version",
                        ..
                    }
                ) {
                    if let Some(receiver) = once.take() {
                        started.send(()).unwrap();
                        receiver
                            .recv_timeout(Duration::from_secs(60))
                            .expect("test releases schema gate");
                    }
                }
                rusqlite::hooks::Authorization::Allow
            }))
            .unwrap();
        // The execution budget bounds the integrity check that precedes the
        // assessment and the recovery doctor. Each outcome below comes from
        // the request's cancellation, its own absolute deadline or shutdown,
        // never from this budget, so it is not one a loaded host can exhaust.
        let limits = DbConfig {
            execution_timeout: Duration::from_secs(60),
            ..config()
        };
        let metrics = metrics(&config());
        let mut worker = DbWorker::start(connection, limits, Arc::clone(&metrics)).unwrap();
        let client = worker.client();
        // A request whose deadline passes before the worker reaches the
        // assessment never opens the gate: the worker refuses it and drops
        // its outstanding slot. The test then retries with a doubled window.
        // The first request that opens the gate is the one asserted below.
        let mut window = Duration::from_millis(100);
        let (ticket, request_deadline) = loop {
            let request_deadline = if mode == "deadline" {
                Instant::now() + window
            } else {
                deadline()
            };
            let ticket = client.try_doctor(request_deadline).unwrap();
            let watchdog = Instant::now() + Duration::from_secs(60);
            let gated = loop {
                // A gated job holds its slot until the release below.
                if observed.try_recv().is_ok() {
                    break true;
                }
                if metrics.snapshot().gauge(Gauge::DbOutstanding).current == 0 {
                    break observed.try_recv().is_ok();
                }
                assert!(
                    Instant::now() < watchdog,
                    "{mode}: the worker did not finish the request"
                );
                tokio::task::yield_now().await;
            };
            if gated {
                break (ticket, request_deadline);
            }
            assert_eq!(
                mode, "deadline",
                "{mode}: the request ended before the gate"
            );
            let early = ticket.receive().await;
            assert!(matches!(early, Err(DbError::Deadline)), "{mode}: {early:?}");
            window *= 2;
            assert!(
                window <= Duration::from_secs(60),
                "no request reached the assessment within 60 s"
            );
        };
        match mode {
            "shutdown" => {
                worker.begin_shutdown();
                release.send(()).unwrap();
                assert!(matches!(ticket.receive().await, Err(DbError::Stopping)));
            }
            "deadline" => {
                // Wait on the admitted request's absolute deadline while assessment is active.
                tokio::time::sleep_until(tokio::time::Instant::from_std(request_deadline)).await;
                release.send(()).unwrap();
                assert!(matches!(ticket.receive().await, Err(DbError::Deadline)));
                let report = recover(&client).await;
                assert_eq!(
                    report.schema.unwrap().status,
                    arc_ipc::SchemaStatus::Compatible
                );
            }
            _ => {
                drop(ticket);
                release.send(()).unwrap();
                let report = recover(&client).await;
                assert_eq!(
                    report.schema.unwrap().status,
                    arc_ipc::SchemaStatus::Compatible
                );
            }
        }
        assert_bounds(&metrics);
        assert_eq!(metrics.snapshot().gauge(Gauge::DbExecuting).high_water, 1);
        stop(&mut worker, &database).await;
    }
}
