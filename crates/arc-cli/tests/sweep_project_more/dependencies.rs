//! AT-SWP-17, SWP-029 and the dependency switch through built `arcctl` and a
//! real daemon (moved from `sweep_project` to keep each binary inside its
//! 15 s limit): dependency directories wait for `sweeper.dependency_dirs`,
//! and a pnpm monorepo is one candidate.
use crate::{
    coordination,
    lab::{age, age_git, exists, repo, write, Lab},
};
use serde_json::json;

/// AT-SWP-17 items 1-2, SWP-029 items 1-5, SWP-031 items 5-6,
/// `sweeper.dependency_dirs` item 2: dependency directories are recorded
/// only while the switch is OFF, then deleted after 90 days; a pnpm
/// monorepo's root and package `node_modules/` are one candidate.
#[test]
fn at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let home = lab.daemon.home.clone();
    let mono = repo(
        &home,
        &lab.path("mono"),
        "node_modules/\n",
        &[
            "pnpm-lock.yaml",
            "pnpm-workspace.yaml",
            "packages/a/package.json",
            "packages/b/package.json",
        ],
    );
    for dir in [
        "node_modules/.pnpm/x",
        "packages/a/node_modules/dep",
        "packages/b/node_modules/dep",
    ] {
        write(&mono.join(dir).join("index.js"), 2048);
    }
    let deps_names = [
        ".venv",
        "venv",
        ".tox",
        "vendor",
        "Pods",
        ".dart_tool",
        "node_modules",
    ];
    let ignore: String = deps_names.iter().map(|n| format!("{n}/\n")).collect();
    let deps = repo(&home, &lab.path("deps"), &ignore, &["go.sum"]);
    let php = repo(&home, &lab.path("php"), "vendor/\n", &["index.php"]);
    let fresh = repo(&home, &lab.path("fresh"), "node_modules/\n", &["index.js"]);
    for name in deps_names {
        write(&deps.join(name).join("pkg"), 1024);
    }
    write(&php.join("vendor/pkg"), 1024);
    write(&fresh.join("node_modules/pkg"), 1024);
    // SWP-031 item 6: a modified virtual environment is kept, and one
    // under a name outside the catalogue is never a candidate.
    let py = repo(&home, &lab.path("py"), ".venv/\nenv/\n", &["main.py"]);
    write(&py.join(".venv/lib/site.py"), 1024);
    write(&py.join("env/lib/site.py"), 1024);
    age(&lab.work, 100);
    age(&fresh, 89);
    age(&py.join(".venv/lib/site.py"), 5);
    for repository in [&mono, &deps, &php, &py] {
        age_git(repository, 100);
    }
    age_git(&fresh, 120);
    lab.register(&lab.work);

    let run = lab.run();
    assert_eq!(run["deleted"], 0, "{run}");
    let entry = lab.entry("mono/node_modules").unwrap();
    assert_eq!(entry["state"], "ELIGIBLE");
    assert_eq!(entry["catalogue_class"], "dependency_dir");
    assert!(
        entry["estimated_bytes"].as_u64().unwrap() >= 3 * 2048,
        "{entry}"
    );
    assert!(lab.entry("a/node_modules").is_none() && lab.entry("b/node_modules").is_none());
    assert!(exists(&mono.join("packages/a/node_modules/dep/index.js")));

    lab.set_switch("sweeper.dependency_dirs", true);
    let run = lab.run();
    assert_eq!(run["deleted"], json!(1 + deps_names.len() as u64), "{run}");
    for dir in [
        "node_modules",
        "packages/a/node_modules",
        "packages/b/node_modules",
    ] {
        assert!(!exists(&mono.join(dir)), "{dir}");
    }
    assert_eq!(lab.entry("mono/node_modules").unwrap()["state"], "VERIFIED");
    for name in deps_names {
        assert!(!exists(&deps.join(name)), "{name}");
    }
    assert!(
        exists(&php.join("vendor/pkg")),
        "vendor/ without a lockfile"
    );
    assert!(lab.entry("php/vendor").is_none());
    assert_eq!(
        lab.entry("fresh/node_modules").unwrap()["protection_reason"],
        "recently modified"
    );
    assert!(exists(&fresh.join("node_modules/pkg")));
    assert_eq!(
        lab.entry("py/.venv").unwrap()["protection_reason"],
        "recently modified"
    );
    assert!(exists(&py.join(".venv/lib/site.py")));
    assert!(lab.entry("py/env").is_none());
    assert!(exists(&py.join("env/lib/site.py")));
}
