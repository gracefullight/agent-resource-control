//! Contract safety rules on the production writer: zero roots walk
//! nothing, an unconfigured docker starts nothing, and no telemetry
//! endpoint opens nothing.
use super::*;
use crate::{
    db_worker::{DbConfig, DbWorker},
    limits::RuntimeLimits,
    runtime_metrics::RuntimeMetrics,
};
use arc_ipc::{governor::GovernorSwitchKey as Key, sweep::SweeperHealth};
use std::{num::NonZeroUsize, path::PathBuf, sync::Arc, time::Duration};

/// The lane counters are process-wide; these tests run one at a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Fixture {
    root: PathBuf,
    worker: Option<DbWorker>,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "arc-sweep-contract-{}-{}",
            std::process::id(),
            arc_core::process_identity::random_job_id().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let connection = arc_storage::open_and_migrate(root.join("arc.sqlite3")).unwrap();
        let limits = RuntimeLimits::default();
        let config = DbConfig {
            queue_capacity: NonZeroUsize::new(4).unwrap(),
            busy_timeout: Duration::from_millis(50),
            execution_timeout: Duration::from_secs(30),
        };
        let worker =
            DbWorker::start(connection, config, Arc::new(RuntimeMetrics::new(&limits))).unwrap();
        Self {
            root,
            worker: Some(worker),
        }
    }
    fn client(&self) -> DbClient {
        self.worker.as_ref().unwrap().client()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            worker.begin_shutdown();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

// Only the stable safety rules are asserted here. What a configured root,
// executable or endpoint does is each lane's behaviour, tested in the lane's
// own test target (contract.md).
#[tokio::test]
async fn zero_registered_roots_walk_nothing() {
    let _serial = SERIAL.lock().await;
    let fixture = Fixture::new();
    let client = fixture.client();
    let before = project::walks_started();
    let result = project::run_now(&client, deadline()).await.unwrap();
    assert_eq!(result.deleted, 0);
    assert_eq!(project::walks_started(), before, "no root: no walk");
}

#[tokio::test]
async fn an_unconfigured_docker_is_unavailable_and_starts_no_process() {
    let _serial = SERIAL.lock().await;
    let before = docker::spawns_started();
    assert_eq!(
        docker::check(&docker::Config::none()).await,
        Err(arc_ipc::sweep::docker::UnavailableReason::NotConfigured)
    );
    assert_eq!(
        docker::spawns_started(),
        before,
        "no configured executable: nothing starts"
    );
}

#[tokio::test]
async fn no_telemetry_endpoint_opens_nothing_and_keeps_the_queue() {
    let _serial = SERIAL.lock().await;
    let fixture = Fixture::new();
    let client = fixture.client();
    db(&client, deadline(), |c| {
        for n in 0..3 {
            arc_storage::telemetry_queue::enqueue(c, "app_started", "{}", n).unwrap();
        }
    })
    .await
    .unwrap();
    let before = telemetry::connects_started();
    let config = telemetry::Config::none();
    assert_eq!(
        telemetry::deliver(&client, &config, deadline()).await,
        Ok(telemetry::Delivery::NotConfigured)
    );
    assert_eq!(
        telemetry::connects_started(),
        before,
        "no endpoint: no socket"
    );
    let queued = db(&client, deadline(), |c| {
        arc_storage::telemetry_queue::len(c).unwrap()
    })
    .await
    .unwrap();
    assert_eq!(queued, 3);
    // OFF wins even with an endpoint: nothing connects.
    db(&client, deadline(), |c| {
        let tx = c.transaction().unwrap();
        let request = arc_ipc::governor::SetGovernorSwitchRequest {
            key: Key::TelemetryEnabled,
            enabled: false,
            expected_revision: 0,
            mutation_id: format!("0-{}", "c".repeat(32)),
        };
        arc_storage::governor::set_switch(&tx, &request, 9).unwrap();
        tx.commit().unwrap();
    })
    .await
    .unwrap();
    let configured = telemetry::Config::from_parts(Some("https://127.0.0.1:9/".into()), None);
    assert_eq!(
        telemetry::deliver(&client, &configured, deadline()).await,
        Ok(telemetry::Delivery::Disabled)
    );
    assert_eq!(telemetry::connects_started(), before);
}

#[tokio::test]
async fn health_inputs_follow_the_committed_switches() {
    // No configured engine in this fixture: Docker is never effective.
    const NO_DOCKER: bool = false;
    let fixture = Fixture::new();
    let client = fixture.client();
    let inputs = db(&client, deadline(), |c| switch_inputs(c))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(inputs, [true, true, false, false, true]);
    let [g, e, s, p, d] = inputs;
    assert_eq!(
        SweeperHealth::derive(g, e, s, p, d && NO_DOCKER),
        SweeperHealth::Off
    );
    let inputs = db(&client, deadline(), |c| {
        let tx = c.transaction().unwrap();
        arc_storage::sweep_switch::set_derived(&tx, Key::SweeperProjectRoots, true, 5).unwrap();
        tx.commit().unwrap();
        switch_inputs(c)
    })
    .await
    .unwrap()
    .unwrap();
    let [g, e, s, p, d] = inputs;
    assert_eq!(
        SweeperHealth::derive(g, e, s, p, d && NO_DOCKER),
        SweeperHealth::On
    );
}
