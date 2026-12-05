//! The Docker Sweep decisions on fixture snapshots (no engine, no clock).
use super::*;
use crate::sweep::docker::inventory::{endpoint_is_local, rfc3339_ms, size_bytes, Image, Volume};
use arc_detector::{EndpointFact, EndpointKind};
use std::collections::BTreeMap;

const NOW: u64 = 1_800_000_000_000;

fn at(days: u64) -> u64 {
    NOW - days * DAY_MS
}
fn labels(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect()
}
fn image(id: &str, tags: &[&str], lbl: &[(&str, &str)]) -> Image {
    Image {
        id: id.into(),
        tags: tags.iter().map(|t| (*t).into()).collect(),
        created: "2020-01-01T00:00:00Z".into(),
        created_ms: Some(at(400)),
        tagged_ms: None,
        size: Some(100),
        labels: labels(lbl),
    }
}
fn volume(name: &str, lbl: &[(&str, &str)]) -> Volume {
    Volume {
        name: name.into(),
        created: "2020-01-01T00:00:00Z".into(),
        created_ms: Some(at(400)),
        labels: labels(lbl),
        size: Some(7),
    }
}
fn container(id: &str, status: &str, days: u64, image: &str, vols: &[&str]) -> Container {
    Container {
        id: id.into(),
        created: "x".into(),
        created_ms: Some(at(days)),
        status: status.into(),
        running: status == "running",
        started_ms: Some(at(days)),
        finished_ms: None,
        image: image.into(),
        labels: BTreeMap::new(),
        volumes: vols.iter().map(|v| (*v).into()).collect(),
        size: Some(3),
    }
}
fn seen(entries: &[(&str, &str, u64)]) -> BTreeMap<(String, String), History> {
    entries
        .iter()
        .map(|(t, id, days)| {
            (
                ((*t).into(), (*id).into()),
                History {
                    first_observed_ms: at(*days),
                    last_active_ms: None,
                },
            )
        })
        .collect()
}
fn find<'a>(decisions: &'a [Decision], identity: &str) -> Option<&'a Decision> {
    decisions.iter().find(|d| d.identity.starts_with(identity))
}

#[test]
fn images_follow_first_observation_references_and_jobs() {
    let inventory = Inventory {
        containers: vec![container("c-run", "running", 40, "img-used", &[])],
        images: vec![
            image("img-old", &["a:1"], &[]),
            image("img-young", &["b:1"], &[]),
            image("img-dangling", &[], &[]),
            image("img-used", &["c:1"], &[]),
            Image {
                created_ms: Some(at(45)),
                ..image("img-job", &["d:1"], &[])
            },
        ],
        volumes: vec![],
        ..Inventory::default()
    };
    let history = seen(&[
        (wire::RESOURCE_IMAGE, "img-old", 31),
        (wire::RESOURCE_IMAGE, "img-young", 29),
        (wire::RESOURCE_IMAGE, "img-used", 40),
        (wire::RESOURCE_IMAGE, "img-job", 45),
    ]);
    // A LOCAL_CONTAINER Job spanning the creation of img-job ended 10 days ago.
    let jobs = [JobWindow {
        start_ms: at(46),
        end_ms: at(10),
    }];
    let d = decide(&inventory, &history, &jobs, false, NOW);
    let old = find(&d, "img-old").unwrap();
    assert_eq!((old.protection, old.estimated), (None, true));
    assert_eq!(old.evidence, wire::EVIDENCE_FIRST_OBSERVED);
    assert_eq!(old.last_use_ms, Some(at(31)));
    assert!(find(&d, "img-young").is_none(), "29 days: kept");
    assert!(find(&d, "img-job").is_none(), "an ARC Job counts as use");
    // Never seen before: first observed now, only the dangling one qualifies.
    let dangling = find(&d, "img-dangling").unwrap();
    assert_eq!(dangling.protection, None);
    let used = find(&d, "img-used").unwrap();
    assert_eq!(used.protection, Some(wire::PROTECTION_RUNNING_CONTAINER));
    assert_eq!(used.evidence, wire::EVIDENCE_FIRST_OBSERVED);
}

#[test]
fn containers_need_thirty_stopped_days() {
    let mut protected = container("c-protect", "exited", 40, "i", &[]);
    protected.labels = labels(&[("arc.protect", "true")]);
    let mut compose = container("c-compose", "exited", 40, "i", &[]);
    compose.labels = labels(&[(COMPOSE_LABEL, "shop")]);
    let mut web = container("c-web", "running", 1, "j", &[]);
    web.labels = labels(&[(COMPOSE_LABEL, "shop")]);
    let inventory = Inventory {
        containers: vec![
            container("c-exited", "exited", 31, "i", &[]),
            container("c-created", "created", 30, "i", &[]),
            container("c-dead", "dead", 35, "i", &[]),
            container("c-young", "exited", 29, "i", &[]),
            container("c-paused", "paused", 90, "i", &[]),
            protected,
            compose,
            web,
        ],
        images: vec![],
        volumes: vec![],
        ..Inventory::default()
    };
    let d = decide(&inventory, &BTreeMap::new(), &[], false, NOW);
    for id in ["c-exited", "c-created", "c-dead"] {
        assert_eq!(find(&d, id).unwrap().protection, None, "{id}");
    }
    assert!(find(&d, "c-young").is_none());
    assert!(find(&d, "c-paused").is_none());
    assert!(find(&d, "c-web").is_none());
    assert_eq!(
        find(&d, "c-protect").unwrap().protection,
        Some(wire::PROTECTION_PROTECTED_LABEL)
    );
    assert_eq!(
        find(&d, "c-compose").unwrap().protection,
        Some(wire::PROTECTION_COMPOSE_RUNNING)
    );
}

#[test]
fn volumes_need_ninety_unattached_days_and_the_named_switch() {
    let anon = "a".repeat(64);
    // Explicitly named (`docker volume create <hex>`): no anonymous label.
    let hex_named = "b".repeat(64);
    let mut web = container("c-web", "running", 1, "i", &[]);
    web.labels = labels(&[(COMPOSE_LABEL, "shop")]);
    let inventory = Inventory {
        containers: vec![
            web,
            container("c-stopped", "exited", 200, "i", &["attached"]),
        ],
        images: vec![],
        volumes: vec![
            volume(&anon, &[("com.docker.volume.anonymous", "")]),
            volume(&hex_named, &[]),
            volume("pgdata", &[]),
            volume("young", &[]),
            volume("attached", &[]),
            volume("shopdata", &[(COMPOSE_LABEL, "shop")]),
        ],
        ..Inventory::default()
    };
    let id = |name: &str| format!("{name}@2020-01-01T00:00:00Z");
    let history: BTreeMap<_, _> = [
        (anon.as_str(), 90),
        (hex_named.as_str(), 120),
        ("pgdata", 120),
        ("young", 89),
        ("attached", 120),
        ("shopdata", 120),
    ]
    .into_iter()
    .map(|(name, days)| {
        (
            (wire::RESOURCE_VOLUME.to_owned(), id(name)),
            History {
                first_observed_ms: at(days),
                last_active_ms: None,
            },
        )
    })
    .collect();
    let d = decide(&inventory, &history, &[], false, NOW);
    let a = find(&d, &anon).unwrap();
    assert_eq!(
        (a.class, a.protection),
        (wire::CLASS_ANONYMOUS_VOLUME, None)
    );
    let named = find(&d, "pgdata").unwrap();
    assert_eq!(named.protection, Some(wire::PROTECTION_NAMED_VOLUME));
    let hex = find(&d, &hex_named).unwrap();
    assert_eq!(
        (hex.class, hex.protection),
        (
            wire::CLASS_NAMED_VOLUME,
            Some(wire::PROTECTION_NAMED_VOLUME)
        )
    );
    assert!(find(&d, "young").is_none());
    // A stopped container still mounts it: not deleted.
    assert_eq!(
        find(&d, "attached").unwrap().protection,
        Some(wire::PROTECTION_CONTAINER_REFERENCE)
    );
    assert_eq!(
        find(&d, "shopdata").unwrap().protection,
        Some(wire::PROTECTION_COMPOSE_RUNNING)
    );
    let on = decide(&inventory, &history, &[], true, NOW);
    assert_eq!(find(&on, "pgdata").unwrap().protection, None);
    assert_eq!(find(&on, &hex_named).unwrap().protection, None);
    // A running Compose service keeps its volume even with the switch ON.
    assert_eq!(
        find(&on, "shopdata").unwrap().protection,
        Some(wire::PROTECTION_COMPOSE_RUNNING)
    );
}

#[test]
fn engine_text_parsers_and_scheme_only_endpoints() {
    assert_eq!(rfc3339_ms("1970-01-01T00:00:01Z"), Some(1000));
    assert_eq!(
        rfc3339_ms("2024-02-29T12:00:00.123456789Z"),
        Some(1_709_208_000_123)
    );
    assert_eq!(
        rfc3339_ms("2024-02-29T13:00:00+01:00"),
        Some(1_709_208_000_000)
    );
    assert_eq!(rfc3339_ms("0001-01-01T00:00:00Z"), None);
    assert_eq!(rfc3339_ms("yesterday"), None);
    assert_eq!(size_bytes("1.5kB"), Some(1500));
    assert_eq!(size_bytes("2GB"), Some(2_000_000_000));
    assert_eq!(size_bytes("0B"), Some(0));
    assert_eq!(size_bytes("lots"), None);
    let fact = |endpoint: &str| EndpointFact {
        kind: EndpointKind::DockerContext,
        selector: "@current".into(),
        endpoints: vec![endpoint.into()],
    };
    assert!(endpoint_is_local(&fact("unix:///var/run/docker.sock")));
    assert!(endpoint_is_local(&fact("npipe:////./pipe/docker_engine")));
    for remote in [
        "ssh://build01",
        "tcp://10.0.0.5:2376",
        "tcp://127.0.0.1:2375",
        "",
    ] {
        assert!(!endpoint_is_local(&fact(remote)), "{remote}");
    }
}

#[test]
fn a_job_window_that_contains_an_image_tag_counts_as_use() {
    let retagged = |tagged_days: u64| Image {
        tagged_ms: Some(at(tagged_days)),
        ..image("img-tagged", &["app:dev"], &[])
    };
    let history = seen(&[(wire::RESOURCE_IMAGE, "img-tagged", 60)]);
    let run = |image: Image, jobs: &[JobWindow]| {
        let inventory = Inventory {
            containers: vec![],
            images: vec![image],
            volumes: vec![],
            ..Inventory::default()
        };
        decide(&inventory, &history, jobs, false, NOW)
    };
    // A docker build -t 5 days ago, inside a Job that ended 4 days ago.
    let recent = [JobWindow {
        start_ms: at(6),
        end_ms: at(4),
    }];
    assert!(run(retagged(5), &[])
        .iter()
        .any(|d| d.identity == "img-tagged"));
    assert!(run(retagged(5), &recent).is_empty(), "a recent Job: kept");
    // A tag time outside every window is no evidence.
    assert!(!run(retagged(9), &recent).is_empty());
    // An old Job is still the latest evidence, labelled as such.
    let old = [JobWindow {
        start_ms: at(36),
        end_ms: at(34),
    }];
    let d = run(retagged(35), &old);
    let found = find(&d, "img-tagged").unwrap();
    assert_eq!(found.evidence, wire::EVIDENCE_ARC_JOB);
    assert_eq!((found.last_use_ms, found.estimated), (Some(at(34)), true));
    let without = run(retagged(35), &[]);
    let found = find(&without, "img-tagged").unwrap();
    assert_eq!(found.evidence, wire::EVIDENCE_FIRST_OBSERVED);
    assert_eq!(found.last_use_ms, Some(at(60)));
}
