//! `plugins.switch.v1` on the production writer adapter (Lane A, VND-014).
use super::*;
use crate::{
    connection::{
        plugins_switch_dispatch::{enabled_field, Input as Switch},
        policy_dispatch::{Handler, Input, Value},
    },
    limits::RuntimeLimits,
};
use arc_ipc::plugins::{
    switch::{
        GetPluginSwitchRequest, PluginSwitchMutation, PluginSwitchState, SetPluginSwitchRequest,
    },
    Observation, VendorId,
};
use std::path::PathBuf;

struct Fixture {
    root: PathBuf,
    worker: Option<DbWorker>,
    handler: Handler,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "arc-plugin-switch-worker-{}-{}",
            std::process::id(),
            arc_core::process_identity::random_job_id().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let connection = arc_storage::open_and_migrate(root.join("arc.sqlite3")).unwrap();
        let limits = RuntimeLimits::default();
        let metrics = Arc::new(RuntimeMetrics::new(&limits));
        let config = DbConfig {
            queue_capacity: NonZeroUsize::new(4).unwrap(),
            busy_timeout: Duration::from_millis(50),
            execution_timeout: Duration::from_secs(30),
        };
        let worker = DbWorker::start(connection, config, metrics).unwrap();
        let client = worker.client();
        let handler: Handler = Arc::new(move |input, peer, end| {
            Box::pin(policy::handle(client.clone(), input, peer, end))
        });
        Self {
            root,
            worker: Some(worker),
            handler,
        }
    }
    async fn call(&self, input: Switch) -> Result<serde_json::Value, &'static str> {
        match (self.handler)(
            Input::PluginSwitch(input),
            std::process::id(),
            Instant::now() + Duration::from_secs(60),
        )
        .await
        {
            Ok(Value::Read(value)) => Ok(value),
            Ok(_) => panic!("a switch operation answers with a read value"),
            Err(code) => Err(code),
        }
    }
    async fn get(&self, vendor: VendorId) -> PluginSwitchState {
        let query = GetPluginSwitchRequest { vendor };
        let value = self.call(Switch::Get(query.clone())).await.unwrap();
        arc_ipc::plugins::switch::decode_state(&value, &query).unwrap()
    }
    async fn set(&self, vendor: VendorId, enabled: bool) -> PluginSwitchMutation {
        let request = SetPluginSwitchRequest { vendor, enabled };
        let value = self.call(Switch::Set(request.clone())).await.unwrap();
        arc_ipc::plugins::switch::decode_mutation(&value, &request).unwrap()
    }
    fn policy_changed(&self) -> Vec<serde_json::Value> {
        let connection = rusqlite::Connection::open(self.root.join("arc.sqlite3")).unwrap();
        let rows = connection
            .prepare("SELECT payload_redacted_json FROM audit_events WHERE event_type='policy.changed' ORDER BY rowid")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|text| serde_json::from_str(&text.unwrap()).unwrap())
            .collect();
        rows
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(self.worker.take());
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Each switch is ON by default; one set changes exactly one vendor and
/// writes exactly one `policy.changed` row with its before and after
/// values; the catalogue's `enabled` is then the observed switch.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_set_changes_one_vendor_and_writes_one_policy_changed_row() {
    let f = Fixture::new();
    let deadline = Instant::now() + Duration::from_secs(60);
    for vendor in arc_ipc::plugins::switch::SWITCHABLE {
        assert_eq!(f.get(vendor).await, PluginSwitchState::default_on(vendor));
        assert_eq!(
            enabled_field(Some(&f.handler), vendor, deadline).await,
            Observation::Observed { value: true }
        );
    }
    let off = f.set(VendorId::Cursor, false).await;
    assert!(off.changed && off.before && !off.after);
    assert_eq!(off.switch.revision, 1);
    assert_eq!(f.get(VendorId::Cursor).await, off.switch);
    assert_eq!(
        enabled_field(Some(&f.handler), VendorId::Cursor, deadline).await,
        Observation::Observed { value: false }
    );
    for vendor in arc_ipc::plugins::switch::SWITCHABLE {
        if vendor != VendorId::Cursor {
            assert_eq!(
                enabled_field(Some(&f.handler), vendor, deadline).await,
                Observation::Observed { value: true },
                "{vendor:?}"
            );
        }
    }
    let rows = f.policy_changed();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["key"], "plugins.cursor.enabled");
    assert_eq!(rows[0]["before"]["enabled"], true);
    assert_eq!(rows[0]["after"]["enabled"], false);
    assert_eq!(rows[0]["after"]["revision"], 1);
    // An unchanged set writes nothing; a vendor with no switch (none, while
    // every registered vendor is switchable), or no handler at all, is never
    // a guessed value.
    assert!(!f.set(VendorId::Cursor, false).await.changed);
    assert_eq!(f.policy_changed().len(), 1);
    for vendor in VendorId::ALL {
        if !arc_ipc::plugins::switch::is_switchable(vendor) {
            assert!(matches!(
                enabled_field(Some(&f.handler), vendor, deadline).await,
                Observation::Unavailable { .. }
            ));
        }
    }
    assert!(matches!(
        enabled_field(None, VendorId::Cursor, deadline).await,
        Observation::Unavailable { .. }
    ));
    assert!(f.set(VendorId::Cursor, true).await.changed);
    assert_eq!(f.policy_changed().len(), 2);
}

/// Every registered vendor has a working switch, not only the three hook
/// adapters: each set changes exactly that vendor and writes one
/// `policy.changed` row under its own `plugins.<vendor>.enabled` key, and no
/// other vendor's switch moves.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_registered_vendor_switch_is_independent_and_audited() {
    let f = Fixture::new();
    let deadline = Instant::now() + Duration::from_secs(60);
    for (n, vendor) in arc_ipc::plugins::switch::SWITCHABLE.into_iter().enumerate() {
        let off = f.set(vendor, false).await;
        assert!(off.changed && off.before && !off.after, "{vendor:?}");
        let rows = f.policy_changed();
        assert_eq!(rows.len(), n + 1, "{vendor:?}: {rows:?}");
        assert_eq!(
            rows[n]["key"],
            format!("plugins.{}.enabled", vendor.as_str())
        );
        for other in arc_ipc::plugins::switch::SWITCHABLE {
            let expected = arc_ipc::plugins::switch::SWITCHABLE
                .iter()
                .position(|v| *v == other)
                .unwrap()
                > n;
            assert_eq!(
                enabled_field(Some(&f.handler), other, deadline).await,
                Observation::Observed { value: expected },
                "{vendor:?} off, {other:?}"
            );
        }
    }
}

/// Repeated hook reads return the committed value. Prints the measured
/// writer-side latency of `plugins.switch.v1.get` (the daemon's share of the
/// gate's added PreToolUse latency).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repeated_switch_reads_return_the_committed_value() {
    let f = Fixture::new();
    f.set(VendorId::Codex, false).await;
    let mut samples = Vec::new();
    for _ in 0..50 {
        let started = Instant::now();
        assert!(!f.get(VendorId::Codex).await.enabled);
        samples.push(started.elapsed());
    }
    samples.sort();
    let median = samples[samples.len() / 2];
    eprintln!(
        "plugins.switch.v1.get writer latency: median {median:?}, max {:?}",
        samples[samples.len() - 1]
    );
}
