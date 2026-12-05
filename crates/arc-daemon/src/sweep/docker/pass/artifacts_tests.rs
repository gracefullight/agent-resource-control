use super::super::super::inventory::Volume;
use super::*;

const DAY: u64 = 24 * 60 * 60 * 1000;
const NOW: u64 = 1_800_000_000_000;

fn container(
    n: u8,
    status: &str,
    created_ms: u64,
    labels: &[(&str, &str)],
    vols: &[&str],
) -> Container {
    Container {
        id: format!("{n:02x}").repeat(32),
        created: format!("created-{created_ms}"),
        created_ms: Some(created_ms),
        status: status.into(),
        running: status == "running",
        started_ms: Some(created_ms),
        finished_ms: Some(created_ms + 1),
        image: "sha256:img".into(),
        labels: labels
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        volumes: vols.iter().map(|v| (*v).into()).collect(),
        size: Some(10),
    }
}

fn volume(name: &str, created_ms: u64, anonymous: bool) -> Volume {
    let labels = if anonymous {
        [("com.docker.volume.anonymous".to_owned(), String::new())].into()
    } else {
        Default::default()
    };
    Volume {
        name: name.into(),
        created: format!("v-{created_ms}"),
        created_ms: Some(created_ms),
        labels,
        size: None,
    }
}

fn find<'a>(decisions: &'a [Decision], c: &Container) -> Option<&'a Decision> {
    decisions.iter().find(|d| d.identity == c.id)
}

#[test]
fn an_arc_created_stopped_container_is_eligible_at_any_age_and_keeps_exclusions() {
    let young = container(1, "exited", NOW - DAY, &[], &[]);
    let protected = container(2, "exited", NOW - DAY, &[("arc.protect", "true")], &[]);
    let running = container(3, "running", NOW - DAY, &[], &[]);
    let old = container(4, "exited", NOW - 40 * DAY, &[], &[]);
    let inventory = Inventory {
        containers: vec![
            young.clone(),
            protected.clone(),
            running.clone(),
            old.clone(),
        ],
        ..Inventory::default()
    };
    let mut origins = Origins::default();
    for c in [&young, &protected, &running, &old] {
        origins.arc.insert(c.id.clone(), "job".into());
    }
    let mut decisions =
        super::super::super::plan::decide(&inventory, &Default::default(), &[], false, NOW);
    assert_eq!(
        decisions.len(),
        1,
        "only the old one under the engine rules"
    );
    apply(&mut decisions, &inventory, &origins);
    let arc = Origin::ArcCreated {
        job_id: "job".into(),
    };
    for c in [&young, &old] {
        let d = find(&decisions, c).unwrap();
        assert_eq!(
            (d.class, d.protection, d.estimated, &d.origin),
            (wire::CLASS_ARC_CONTAINER, None, true, &arc)
        );
        assert_eq!(d.evidence, wire::EVIDENCE_ARC_JOB_ENDED);
    }
    assert_eq!(
        find(&decisions, &protected).unwrap().protection,
        Some(wire::PROTECTION_PROTECTED_LABEL)
    );
    assert!(find(&decisions, &running).is_none());
}

#[test]
fn an_inferred_container_is_a_protected_skip_and_an_old_one_keeps_the_engine_rule() {
    let young = container(1, "exited", NOW - DAY, &[], &[]);
    let old = container(2, "exited", NOW - 40 * DAY, &[], &[]);
    let untouched = container(3, "exited", NOW - DAY, &[], &[]);
    let inventory = Inventory {
        containers: vec![young.clone(), old.clone(), untouched.clone()],
        ..Inventory::default()
    };
    let mut origins = Origins::default();
    origins.inferred.insert(young.id.clone());
    origins.inferred.insert(old.id.clone());
    let mut decisions =
        super::super::super::plan::decide(&inventory, &Default::default(), &[], false, NOW);
    apply(&mut decisions, &inventory, &origins);
    let d = find(&decisions, &young).unwrap();
    assert_eq!(
        (d.protection, &d.origin, d.class),
        (
            Some(wire::PROTECTION_ORIGIN_INFERRED),
            &Origin::Inferred,
            wire::CLASS_CONTAINER
        )
    );
    let d = find(&decisions, &old).unwrap();
    assert_eq!((d.protection, &d.origin), (None, &Origin::Engine));
    assert!(find(&decisions, &untouched).is_none());
}

#[test]
fn only_anonymous_volumes_created_in_the_job_window_are_recorded() {
    let start = NOW - 10_500;
    let c = container(
        1,
        "exited",
        NOW - 5_000,
        &[],
        &["anon", "early", "named", "same-second"],
    );
    let inventory = Inventory {
        containers: vec![c.clone()],
        volumes: vec![
            volume("anon", NOW - 5_000, true),
            volume("early", NOW - DAY, true),
            volume("named", NOW - 5_000, false),
            // CreatedAt has whole seconds: the start's second still counts.
            volume("same-second", NOW - 11_000, true),
        ],
        ..Inventory::default()
    };
    let names: Vec<_> = anonymous_volumes(&c, &inventory, start, NOW)
        .into_iter()
        .map(|v| v.name)
        .collect();
    assert_eq!(names, ["anon", "same-second"]);
}

#[test]
fn a_cidfile_is_read_only_as_a_regular_file_holding_a_full_id() {
    let dir = std::env::temp_dir().join(format!("arc-cid-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let id = "ab".repeat(32);
    let file = dir.join("cid");
    std::fs::write(&file, &id).unwrap();
    assert_eq!(read_cid(&file), Some(id.clone()));
    let link = dir.join("link");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert_eq!(read_cid(&link), None);
    std::fs::write(&file, "web").unwrap();
    assert_eq!(read_cid(&file), None);
    std::fs::remove_dir_all(&dir).unwrap();
}
