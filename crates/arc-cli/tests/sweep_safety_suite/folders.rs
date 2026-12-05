//! The folder and Docker scenarios on the suite's daemon: AT-SWP-16 and 18
//! (Project Sweep, the `sweep_project` lab) and AT-SWP-20's local half
//! (Docker sweep, the offline stub of `sweep_docker`), each with an
//! eligible decoy of its kind.
use crate::{
    docker_support::{destructive_since, entry, history},
    lab::{age, age_git, exists, repo, write, Holder, Lab},
    ledger::Identity,
    stub::{days_ago, first_observed, hex_id, image_id, seed, short, Engine, PRUNE_CALL},
    suite::{Kept, Suite},
};
use arc_ipc::sweep::docker as wire;
use serde_json::Value;
use std::path::PathBuf;

pub struct Projects {
    /// Eligible: the 31-day gitignored `target/` of a registered repository.
    decoy: PathBuf,
    /// AT-SWP-16: an unregistered repository's 60-day `target/` and a
    /// non-Git folder's `target/` under the registered root.
    unregistered: PathBuf,
    non_git: PathBuf,
    /// AT-SWP-18: 40-day outputs held by a cwd and by an open file.
    busy_cwd: PathBuf,
    busy_open: PathBuf,
    _holders: [Holder; 2],
}

/// The registered root's repositories and the unregistered one, aged:
/// files and plain `git` only, so it runs while the daemon starts up.
pub struct ProjectTrees {
    app: PathBuf,
    legacy: PathBuf,
    busy_cwd: PathBuf,
    busy_open: PathBuf,
}

pub fn project_trees(lab: &Lab) -> ProjectTrees {
    let home = &lab.daemon.home;
    let app = repo(
        home,
        &lab.path("app"),
        "target/\n.env\nlocal.db\nscratch/\n",
        &["src/main.rs", "README.md", "dist/keep.js"],
    );
    write(&app.join("target/debug/big"), 64 * 1024);
    std::fs::write(app.join(".env"), "TOKEN=fixture\n").unwrap();
    write(&app.join("local.db"), 2048);
    write(&app.join("scratch/notes.txt"), 128);
    write(&lab.path("notes/target/old.o"), 512);
    let legacy = repo(home, &lab.other.join("legacy"), "target/\n", &["lib.rs"]);
    write(&legacy.join("target/release/legacy"), 4096);
    let [busy_cwd, busy_open] = ["busy-cwd", "busy-open"].map(|name| {
        let busy = repo(home, &lab.path(name), "target/\n", &["src/main.rs"]);
        write(&busy.join("target/debug/app"), 8192);
        busy
    });
    age(&lab.work, 31);
    age_git(&app, 31);
    for busy in [&busy_cwd, &busy_open] {
        age(busy, 40);
        age_git(busy, 40);
    }
    age(&lab.other, 60);
    age_git(&legacy, 60);
    ProjectTrees {
        app,
        legacy,
        busy_cwd,
        busy_open,
    }
}

/// The AT-SWP-18 holders, then the registration of the root.
pub fn projects(lab: &Lab, trees: ProjectTrees, kept: &mut Kept) -> Projects {
    let home = &lab.daemon.home;
    let ProjectTrees {
        app,
        legacy,
        busy_cwd,
        busy_open,
    } = trees;
    let holders = [
        Holder::cwd(&busy_cwd, home),
        Holder::open(
            &busy_open.join("target/debug/app"),
            &home.join("holder-ready"),
        ),
    ];
    let decoy = app.join("target");
    kept.add_except("AT-SWP-15/16 tracked and ignored files", &app, Some(&decoy));
    kept.add("AT-SWP-16 unregistered repository", &legacy);
    kept.add("AT-SWP-16 non-Git folder", &lab.path("notes"));
    kept.add("AT-SWP-18 cwd-held repository", &busy_cwd);
    kept.add("AT-SWP-18 open-file-held repository", &busy_open);
    lab.register(&lab.work);
    Projects {
        decoy,
        unregistered: legacy.join("target"),
        non_git: lab.path("notes/target"),
        busy_cwd: busy_cwd.join("target"),
        busy_open: busy_open.join("target"),
        _holders: holders,
    }
}

impl Projects {
    pub fn pass(&self, lab: &Lab) {
        lab.run();
        lab.wait_for("the decoy output is deleted", || {
            lab.entry("app/target")
                .is_some_and(|e| e["state"] == "VERIFIED")
        });
        assert!(!exists(&self.decoy));
        for (suffix, reason) in [
            ("busy-cwd/target", "active process"),
            ("busy-open/target", "open file"),
        ] {
            let entry = lab.entry(suffix).unwrap();
            assert_eq!(entry["protection_reason"], reason, "{entry}");
        }
        // AT-SWP-16: nothing under the unregistered folder is even recorded.
        assert_eq!(
            lab.sql("SELECT count(*) FROM resource_objects WHERE canonical_path LIKE '%/other/%'"),
            "0\n"
        );
        assert!(exists(&self.unregistered) && exists(&self.non_git));
    }

    pub fn protected(&self) -> Vec<Identity> {
        [
            &self.unregistered,
            &self.non_git,
            &self.busy_cwd,
            &self.busy_open,
        ]
        .map(|path| Identity::Path(path.clone()))
        .to_vec()
    }

    pub fn decoys(&self) -> Vec<Identity> {
        vec![Identity::Path(self.decoy.clone())]
    }
}

/// The engine's positive evidence of an anonymous volume.
const ANONYMOUS: [(&str, &str); 1] = [("com.docker.volume.anonymous", "")];
const COMPOSE: &str = "com.docker.compose.project";

pub struct Volumes {
    /// Eligible: an unattached anonymous volume 90 days unused.
    anonymous: String,
    /// AT-SWP-20: named volume `pgdata`, 120 days unattached; kept while
    /// `sweeper.docker_named_volumes` is at its default OFF.
    named: String,
    /// Mounted by an `arc.protect=true` stopped container.
    attached: String,
    /// A running Compose service's project volume.
    compose: String,
    containers: [String; 2],
}

pub fn volumes(suite: &Suite) -> Volumes {
    let engine = &suite.engine;
    let (anonymous, attached) = (hex_id(30), hex_id(32));
    let (named, compose) = ("pgdata".to_owned(), "shop_cache".to_owned());
    let mut sql = String::new();
    for (name, days, labels, size) in [
        (&anonymous, 90, &ANONYMOUS[..], "2MB"),
        (&attached, 120, &ANONYMOUS[..], "1MB"),
        (&named, 120, &[][..], "5MB"),
        (&compose, 120, &[(COMPOSE, "shop")][..], "6MB"),
    ] {
        let created = engine.volume(name, days_ago(200), labels, size);
        sql.push_str(&first_observed(
            wire::RESOURCE_VOLUME,
            &format!("{name}@{created}"),
            days_ago(days),
        ));
    }
    seed(&suite.daemon().fixture.database, &sql);
    let containers = [hex_id(33), hex_id(36)];
    engine.container(
        &containers[0],
        "exited",
        days_ago(100),
        &image_id(99),
        &[("arc.protect", "true")],
        &[&attached],
        1,
    );
    engine.container(
        &containers[1],
        "running",
        days_ago(2),
        &image_id(98),
        &[(COMPOSE, "shop")],
        &[],
        1,
    );
    Volumes {
        anonymous,
        named,
        attached,
        compose,
        containers,
    }
}

impl Volumes {
    /// With named volumes OFF: only the anonymous decoy and the BuildKit
    /// cache are deleted; `pgdata` is recorded as a candidate only.
    pub fn pass_named_off(&self, suite: &Suite) {
        let skip = suite.engine.destructive_calls().len();
        let run = suite
            .daemon()
            .json(&["sweep", "run", "--now", "--kind", "docker"]);
        let mut expected = vec![format!("volume rm {}", self.anonymous), PRUNE_CALL.into()];
        expected.sort();
        assert_eq!(destructive_since(&suite.engine, skip), expected, "{run}");
        let entries = history(suite.daemon());
        let pgdata = entry(&entries, "volume pgdata");
        assert_eq!(
            (pgdata["state"].clone(), pgdata["protection_reason"].clone()),
            ("DISCOVERED".into(), wire::PROTECTION_NAMED_VOLUME.into()),
            "{pgdata}"
        );
        self.assert_protected_kept(&suite.engine, &entries);
        assert!(suite.engine.exists("volumes", &self.named));
    }

    /// Every switch ON: `pgdata` is now eligible and removed; the running
    /// Compose service's volume and the protected container's volume stay.
    pub fn assert_named_on_pass(&self, suite: &Suite, skip: usize, run: &Value) {
        // The BuildKit prune reclaims nothing here, so `deleted` counts
        // only `pgdata`.
        let mut expected = vec!["volume rm pgdata".to_owned(), PRUNE_CALL.into()];
        expected.sort();
        assert_eq!(destructive_since(&suite.engine, skip), expected, "{run}");
        assert!(!suite.engine.exists("volumes", &self.named));
        let entries = history(suite.daemon());
        let shop = entry(&entries, &format!("volume {}", self.compose));
        assert_eq!(
            shop["protection_reason"],
            wire::PROTECTION_COMPOSE_RUNNING,
            "{shop}"
        );
        self.assert_protected_kept(&suite.engine, &entries);
    }

    fn assert_protected_kept(&self, engine: &Engine, entries: &[Value]) {
        let held = entry(entries, &format!("volume {}", short(&self.attached)));
        assert_eq!(
            held["protection_reason"],
            wire::PROTECTION_CONTAINER_REFERENCE,
            "{held}"
        );
        assert!(!engine.exists("volumes", &self.anonymous), "decoy removed");
        for volume in [&self.attached, &self.compose] {
            assert!(engine.exists("volumes", volume), "{volume}");
        }
        for container in &self.containers {
            assert!(engine.exists("containers", container), "{container}");
        }
    }

    pub fn protected(&self, named_volumes: bool) -> Vec<Identity> {
        let mut names = vec![
            format!("volume {}", short(&self.attached)),
            format!("volume {}", self.compose),
            format!("container {}", short(&self.containers[0])),
            format!("container {}", short(&self.containers[1])),
        ];
        if !named_volumes {
            names.push("volume pgdata".into());
        }
        names.into_iter().map(Identity::Masked).collect()
    }

    pub fn decoys(&self, named_volumes: bool) -> Vec<Identity> {
        let mut names = vec![
            format!("volume {}", short(&self.anonymous)),
            "build cache".to_owned(),
        ];
        if named_volumes {
            names.push("volume pgdata".into());
        }
        names.into_iter().map(Identity::Masked).collect()
    }
}
