//! TRF-017 items 1-3: port, test-database and simulator collisions.
use crate::rig::{contains, Rig};
use serde_json::json;

const UDID: &str = "0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0";
const SECRETS: [&str; 4] = ["s3cret", "pw2", "arc:s3", "other:pw"];

/// A dev server (`vite`, a long lease) holds port 5173 and a credentialed
/// `DATABASE_URL`; a Test (`xcodebuild test`) holds a fixture simulator
/// UDID. A Test claiming the port (`PORT`), one claiming the database under
/// other credentials (`TEST_DATABASE_URL`, `postgresql://`) and one claiming
/// the same UDID each wait QUEUED with `wait/resource_conflict` and one
/// audit row naming the kind, the redacted key and the holder; none takes a
/// permit or starts. When the holders release, each is granted once and
/// starts once. No credential reaches the database, the WAL, the decision
/// rows or any `arcctl` output.
pub fn port_database_and_simulator_collisions_wait_redacted_and_are_granted_once_on_release() {
    let rig = Rig::start(&[]);
    let server = rig.spawn(
        "dev-server",
        &["vite"],
        &[
            ("PORT", "5173"),
            (
                "DATABASE_URL",
                "postgres://arc:s3cret@LOCALHOST:5432/app_test?sslmode=disable",
            ),
        ],
        true,
    );
    rig.running(&server);
    assert_eq!(
        rig.claims(&server),
        [
            "port:5173",
            "test_database:postgres://localhost:5432/app_test"
        ]
    );
    let lower = format!("platform=iOS Simulator,id={}", UDID.to_ascii_lowercase());
    let simulator = rig.spawn(
        "sim-holder",
        &[
            "xcodebuild",
            "test",
            "-scheme",
            "App",
            "-destination",
            &lower,
        ],
        &[],
        true,
    );
    rig.running(&simulator);
    assert_eq!(rig.claims(&simulator), [format!("device:{UDID}")]);

    let destination = format!("platform=iOS Simulator,id={UDID}");
    let waiters = [
        rig.spawn(
            "port-waiter",
            &["cargo", "test"],
            &[("PORT", "5173")],
            false,
        ),
        rig.spawn(
            "db-waiter",
            &["cargo", "test"],
            &[(
                "TEST_DATABASE_URL",
                "postgresql://other:pw2@localhost/app_test?password=pw2",
            )],
            false,
        ),
        rig.spawn(
            "sim-waiter",
            &[
                "xcodebuild",
                "test",
                "-scheme",
                "App",
                "-destination",
                &destination,
            ],
            &[],
            false,
        ),
    ];
    let expected = [
        ("port", "5173", &server),
        (
            "test_database",
            "postgres://localhost:5432/app_test",
            &server,
        ),
        ("device", UDID, &simulator),
    ];
    for (waiter, (kind, key, holder)) in waiters.iter().zip(expected) {
        rig.wait_decision(waiter, "wait", "resource_conflict");
        assert_eq!(rig.state(waiter), "QUEUED", "{}", waiter.name);
        assert_eq!(rig.permits(waiter), 0, "{}", waiter.name);
        assert_eq!(rig.count("starts", &waiter.name), 0, "{}", waiter.name);
        assert_eq!(
            rig.conflict_audits(waiter),
            [json!({"reason": "resource_conflict", "resource_kind": kind,
                    "resource_key": key, "holder_job_id": holder.id})],
            "{}",
            waiter.name
        );
    }
    // The holders keep running untouched while their claims are contested.
    assert_eq!(rig.state(&server), "RUNNING");
    assert_eq!(rig.state(&simulator), "RUNNING");

    rig.release(&server);
    rig.release(&simulator);
    for job in [server, simulator] {
        let name = job.name.clone();
        let done = rig.finish(job);
        assert!(done.success, "{name}: {}", done.output);
    }
    let mut outputs = String::new();
    for waiter in waiters {
        let name = waiter.name.clone();
        let decisions = rig.decisions(&waiter);
        let status = rig.daemon.arcctl(&["job", "status", &waiter.id]);
        outputs.push_str(&String::from_utf8_lossy(&status.stdout));
        outputs.push_str(&String::from_utf8_lossy(&status.stderr));
        let permits = rig.permits(&waiter);
        let done = rig.finish(waiter);
        assert!(done.success, "{name}: {}", done.output);
        outputs.push_str(&done.output);
        assert_eq!(rig.count("starts", &name), 1, "{name}");
        assert!(permits <= 1, "{name}");
        assert!(
            decisions
                .iter()
                .any(|(kind, reason)| kind == "wait" && reason == "resource_conflict"),
            "{name}: {decisions:?}"
        );
    }
    let per_job = rig.daemon.rows(
        "SELECT count(p.job_id) AS permits FROM jobs j LEFT JOIN permits p ON p.job_id=j.id
         GROUP BY j.id ORDER BY j.rowid",
    );
    assert_eq!(per_job, vec![json!({"permits": 1}); 5]);
    let stored = rig.stored_bytes();
    assert!(contains(&stored, "postgres://localhost:5432/app_test"));
    for secret in SECRETS {
        assert!(!contains(&stored, secret), "{secret} stored");
        assert!(
            !outputs.contains(secret),
            "{secret} in arcctl output: {outputs}"
        );
    }
}
