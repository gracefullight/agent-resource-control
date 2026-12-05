//! TRF-017: distinct claims run concurrently; `-p` that is not a port and
//! an exported URL of a Build claim nothing.
use crate::rig::Rig;

/// `(name, argv, environment)` of one job.
type Case<'a> = (&'a str, &'a [&'a str], &'a [(&'a str, &'a str)]);

fn conflict(rig: &Rig, job: &crate::rig::Job) -> bool {
    rig.decisions(job)
        .iter()
        .any(|(_, reason)| reason == "resource_conflict")
}

/// A dev server holds port 1024 and a test database. `go test -p 1024`
/// (parallelism) and `cargo test -p 1024` (a package) claim nothing and run;
/// a Build with the same `DATABASE_URL` exported claims nothing and runs; a
/// Lint without claims runs; a Test claiming the distinct port 1025 runs at
/// the same time as the dev server.
pub fn distinct_claims_run_concurrently_and_non_port_flags_or_build_urls_never_wait() {
    let rig = Rig::start(&[]);
    let url = "postgres://localhost:5432/app_test";
    let server = rig.spawn(
        "dev-server",
        &["vite"],
        &[("PORT", "1024"), ("DATABASE_URL", url)],
        true,
    );
    rig.running(&server);
    assert_eq!(
        rig.claims(&server),
        [
            "port:1024",
            "test_database:postgres://localhost:5432/app_test"
        ]
    );
    let cases: [Case<'_>; 4] = [
        ("go-test-p", &["go", "test", "-p", "1024", "./..."], &[]),
        ("cargo-test-p", &["cargo", "test", "-p", "1024"], &[]),
        ("build-url", &["cargo", "build"], &[("DATABASE_URL", url)]),
        ("lint", &["cargo", "clippy"], &[]),
    ];
    for (name, argv, env) in cases {
        let job = rig.spawn(name, argv, env, false);
        let claims = rig.claims(&job);
        let blocked = conflict(&rig, &job);
        let done = rig.finish(job);
        assert!(done.success, "{name}: {}", done.output);
        assert!(claims.is_empty(), "{name}: {claims:?}");
        assert!(!blocked, "{name}");
        assert_eq!(rig.count("starts", name), 1, "{name}");
    }
    let distinct = rig.spawn(
        "distinct-port",
        &["cargo", "test"],
        &[("PORT", "1025")],
        true,
    );
    rig.running(&distinct);
    assert_eq!(rig.claims(&distinct), ["port:1025"]);
    assert_eq!(rig.state(&server), "RUNNING");
    assert!(!conflict(&rig, &distinct));
    rig.release(&distinct);
    rig.release(&server);
    for job in [distinct, server] {
        let name = job.name.clone();
        let done = rig.finish(job);
        assert!(done.success, "{name}: {}", done.output);
    }
    let waits = rig.daemon.rows(
        "SELECT count(*) AS n FROM policy_decisions WHERE reason_code IN ('resource_conflict','disk_io_pressure')",
    );
    assert_eq!(waits[0]["n"], 0);
}
