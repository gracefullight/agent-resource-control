//! AT-SWP-20 (named volume), SWP-034, the `sweeper.docker` and
//! `sweeper.docker_named_volumes` switches, the Compose volume exclusion
//! and scan-only recording.
use crate::{
    coordination,
    stub::{
        assert_delete_audits, days_ago, first_observed, hex_id, image_id, rows, seed, short,
        PRUNE_CALL,
    },
    support::{destructive_since, entry, history, start, wait_first_pass},
};
use arc_ipc::sweep::docker as wire;

/// The engine's positive evidence of an anonymous volume.
const ANONYMOUS: [(&str, &str); 1] = [("com.docker.volume.anonymous", "")];
const COMPOSE: &str = "com.docker.compose.project";

#[test]
fn at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete() {
    let _serial = coordination::serial();
    let (daemon, engine) = start();
    wait_first_pass(&daemon, &engine);
    let database = daemon.fixture.database.clone();
    let (anon90, anon89, attached) = (hex_id(30), hex_id(31), hex_id(32));
    // `docker volume create <64 hex>`: a named volume whose name looks
    // generated. Without the anonymous label it is named.
    let hex_named = hex_id(35);
    let mut sql = String::new();
    for (name, days, labels, size) in [
        (&anon90, 90, &ANONYMOUS[..], "2MB"),
        (&anon89, 89, &ANONYMOUS[..], "1MB"),
        (&attached, 120, &ANONYMOUS[..], "1MB"),
        (&hex_named, 120, &[][..], "3MB"),
        (&"pgdata".to_owned(), 120, &[][..], "5MB"),
    ] {
        let created = engine.volume(name, days_ago(200), labels, size);
        sql.push_str(&first_observed(
            wire::RESOURCE_VOLUME,
            &format!("{name}@{created}"),
            days_ago(days),
        ));
    }
    seed(&database, &sql);
    let holder = hex_id(33);
    // A protected stopped container still mounts `attached`.
    let protect = [("arc.protect", "true")];
    engine.container(
        &holder,
        "exited",
        days_ago(100),
        &image_id(99),
        &protect,
        &[&attached],
        1,
    );

    // Named volumes switch OFF (default): pgdata is recorded, not deleted.
    let skip = engine.destructive_calls().len();
    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    let mut expected = vec![format!("volume rm {anon90}"), PRUNE_CALL.to_owned()];
    expected.sort();
    assert_eq!(destructive_since(&engine, skip), expected, "{result}");
    assert_eq!(result["reclaimed_bytes"], 2_000_000, "{result}");
    assert!(engine.exists("volumes", "pgdata") && engine.exists("volumes", &anon89));
    assert!(engine.exists("volumes", &attached));
    assert!(engine.exists("volumes", &hex_named));
    let entries = history(&daemon);
    let hex = entry(&entries, &format!("volume {hex_named}"));
    assert_eq!(
        (
            hex["state"].clone(),
            hex["protection_reason"].clone(),
            hex["catalogue_class"].clone()
        ),
        (
            "DISCOVERED".into(),
            wire::PROTECTION_NAMED_VOLUME.into(),
            wire::CLASS_NAMED_VOLUME.into()
        ),
        "{hex}"
    );
    let pgdata = entry(&entries, "volume pgdata");
    assert_eq!(pgdata["state"], "DISCOVERED");
    assert_eq!(pgdata["protection_reason"], wire::PROTECTION_NAMED_VOLUME);
    assert_eq!(pgdata["catalogue_class"], wire::CLASS_NAMED_VOLUME);
    assert_eq!(pgdata["estimated"], true);
    assert_eq!(pgdata["estimated_bytes"], 5_000_000);
    let held = entry(&entries, &format!("volume {}", short(&attached)));
    assert_eq!(
        held["protection_reason"],
        wire::PROTECTION_CONTAINER_REFERENCE
    );
    let removed = entry(&entries, &format!("volume {}", short(&anon90)));
    assert_eq!(
        (removed["state"].clone(), removed["reclaimed_bytes"].clone()),
        ("VERIFIED".into(), 2_000_000.into())
    );

    // A running Compose service of project `shop` and its aged, unattached
    // volume: the Compose exclusion holds even with named volumes ON.
    let shopcache = "shop_cache";
    let created = engine.volume(shopcache, days_ago(200), &[(COMPOSE, "shop")], "6MB");
    seed(
        &database,
        &first_observed(
            wire::RESOURCE_VOLUME,
            &format!("{shopcache}@{created}"),
            days_ago(120),
        ),
    );
    engine.container(
        &hex_id(36),
        "running",
        days_ago(2),
        &image_id(98),
        &[(COMPOSE, "shop")],
        &[],
        1,
    );

    // ON: the 120-day unattached named volumes are removed with `volume rm`.
    let on = daemon.arcctl(&["switch", "set", "sweeper.docker_named_volumes", "on"]);
    assert!(on.status.success(), "{on:?}");
    let skip = engine.destructive_calls().len();
    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    let mut expected = vec![
        "volume rm pgdata".to_owned(),
        format!("volume rm {hex_named}"),
        PRUNE_CALL.to_owned(),
    ];
    expected.sort();
    assert_eq!(destructive_since(&engine, skip), expected, "{result}");
    assert!(!engine.exists("volumes", "pgdata") && !engine.exists("volumes", &hex_named));
    assert!(engine.exists("volumes", shopcache));
    let entries = history(&daemon);
    assert_eq!(
        entry(&entries, "volume pgdata")["reclaimed_bytes"],
        5_000_000
    );
    assert_eq!(
        entry(&entries, &format!("volume {hex_named}"))["reclaimed_bytes"],
        3_000_000
    );
    let shop = entry(&entries, &format!("volume {shopcache}"));
    assert_eq!(
        (
            shop["state"].clone(),
            shop["protection_reason"].clone(),
            shop.get("reclaimed_bytes").cloned()
        ),
        (
            "DISCOVERED".into(),
            wire::PROTECTION_COMPOSE_RUNNING.into(),
            None
        ),
        "{shop}"
    );

    // sweeper.docker OFF: no pass, no deletion, though a volume is due.
    let due = hex_id(34);
    let created = engine.volume(&due, days_ago(200), &ANONYMOUS, "4MB");
    seed(
        &database,
        &first_observed(
            wire::RESOURCE_VOLUME,
            &format!("{due}@{created}"),
            days_ago(100),
        ),
    );
    let off = daemon.arcctl(&["switch", "set", "sweeper.docker", "off"]);
    assert!(off.status.success(), "{off:?}");
    let skip = engine.destructive_calls().len();
    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    assert_eq!(result["gate"], wire::GATE_SWITCH_OFF, "{result}");
    assert_eq!(result["deleted"], 0);
    let status = daemon.json(&["sweep", "docker", "status"]);
    assert_eq!(
        (
            status["available"].clone(),
            status["switch_enabled"].clone()
        ),
        (true.into(), false.into())
    );

    // Scan only: the candidate and its estimated size are recorded, nothing
    // is deleted (the BuildKit prune is gated too).
    for (key, value) in [("sweeper.docker", "on"), ("sweeper.scan_only", "on")] {
        let set = daemon.arcctl(&["switch", "set", key, value]);
        assert!(set.status.success(), "{set:?}");
    }
    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    assert_eq!(
        (result["scan_only"].clone(), result["deleted"].clone()),
        (true.into(), 0.into()),
        "{result}"
    );
    assert!(
        destructive_since(&engine, skip).is_empty(),
        "{:?}",
        engine.calls()
    );
    assert!(engine.exists("volumes", &due));
    let row = entry(&history(&daemon), &format!("volume {}", short(&due)));
    assert_eq!(
        (row["state"].clone(), row["estimated_bytes"].clone()),
        ("ELIGIBLE".into(), 4_000_000.into())
    );
    // Every delete of this test (3 volumes + 2 prunes) and the start-up
    // prune left one gc.delete.completed row.
    assert_delete_audits(&database, 6);
    assert_eq!(
        rows(
            &database,
            "SELECT entity_id AS key, json_extract(payload_redacted_json,'$.before.enabled') AS before,
                 json_extract(payload_redacted_json,'$.after.enabled') AS after
             FROM audit_events WHERE event_type='policy.changed'
                 AND entity_id IN ('sweeper.docker','sweeper.docker_named_volumes') ORDER BY rowid",
        ),
        [
            serde_json::json!({"key": "sweeper.docker_named_volumes", "before": 0, "after": 1}),
            serde_json::json!({"key": "sweeper.docker", "before": 1, "after": 0}),
            serde_json::json!({"key": "sweeper.docker", "before": 0, "after": 1}),
        ]
    );
}
