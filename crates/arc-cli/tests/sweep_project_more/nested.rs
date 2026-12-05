//! SWP-027 item 3 through built `arcctl` and a real daemon: nested
//! repositories, submodules and worktrees each count separately.
use crate::{
    coordination,
    lab::{age, age_git, exists, git, repo, write, Lab},
};
use serde_json::json;

/// SWP-027 item 3: nested repositories, submodules and worktrees each count
/// as their own repository with their own ignore rules.
#[test]
fn swp027_nested_repositories_submodules_and_worktrees_count_separately() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let home = lab.daemon.home.clone();
    let origin = repo(&home, &home.join("origin"), "out/\n", &["mod.rs"]);
    let app = repo(&home, &lab.path("app"), "target/\nnested/\n", &["main.rs"]);
    let nested = repo(&home, &app.join("nested"), "build/\n", &["n.rs"]);
    git(
        &home,
        &app,
        &["submodule", "add", "-q", origin.to_str().unwrap(), "sub"],
    );
    git(&home, &app, &["commit", "-q", "-m", "submodule"]);
    let wt = lab.path("wt");
    git(
        &home,
        &app,
        &["worktree", "add", "-q", "-b", "wt", wt.to_str().unwrap()],
    );
    for dir in [
        app.join("target"),
        nested.join("build"),
        app.join("sub/out"),
        wt.join("target"),
    ] {
        write(&dir.join("artifact"), 1024);
    }
    age(&lab.work, 45);
    for repository in [&app, &nested, &app.join("sub"), &wt] {
        age_git(repository, 45);
    }
    lab.register(&lab.work);
    let run = lab.run();
    assert_eq!(
        (run["repositories"].clone(), run["deleted"].clone()),
        (json!(4), json!(4)),
        "{run}"
    );
    for suffix in ["app/target", "nested/build", "sub/out", "wt/target"] {
        assert_eq!(lab.entry(suffix).unwrap()["state"], "VERIFIED", "{suffix}");
    }
    assert!(exists(&app.join("sub/mod.rs")) && exists(&wt.join("main.rs")));
}
