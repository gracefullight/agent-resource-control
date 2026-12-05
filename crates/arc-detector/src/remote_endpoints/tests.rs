use super::*;
use crate::{analyze_argv_with_context, MAX_WORK};
use std::ffi::OsString;

#[test]
fn remote_addresses_require_distinct_complete_local_inventory() {
    let context = EndpointContext {
        captured_at_ms: 10_000,
        facts: vec![EndpointFact {
            kind: EndpointKind::SshDestination,
            selector: "@local-addresses".into(),
            endpoints: vec!["192.0.2.5".into(), "::1".into()],
        }],
        ..EndpointContext::default()
    };
    for value in [
        "127.0.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "::127.0.0.1",
        "0.0.0.0",
        "169.254.1.1",
        "224.0.0.1",
        "192.0.2.5",
    ] {
        assert!(!remote_ip(value.parse().unwrap(), &context), "{value}");
    }
    assert!(remote_ip("192.0.2.30".parse().unwrap(), &context));
    assert!(!remote_ip(
        "192.0.2.30".parse().unwrap(),
        &EndpointContext::default()
    ));
    for value in [
        "unix:///tmp/forwarded-docker.sock",
        "unix:///var/run/docker.sock",
        "ssh://192.0.2.30:22",
        "tcp://localhost:2376",
        "tcp://192.0.2.30:0",
        "tcp://127.0.0.1:2376",
    ] {
        assert!(place(value, &context).is_none(), "{value}");
    }
}

#[test]
fn docker_unix_socket_alone_never_proves_local_compute() {
    let context = EndpointContext {
        captured_at_ms: 10_000,
        facts: [EndpointKind::DockerContext, EndpointKind::DockerBuilder]
            .into_iter()
            .map(|kind| EndpointFact {
                kind,
                selector: "local".into(),
                endpoints: vec!["unix:///tmp/fixture-docker.sock".into()],
            })
            .collect(),
        ..EndpointContext::default()
    };
    let argv = ["docker", "--context", "local", "build", "."].map(OsString::from);
    let request = crate::ClassifyRequest {
        command: "docker --context local build .".into(),
        shell_kind: "sh".into(),
    };
    for now in [10_000, 15_001] {
        let argv_result = crate::classify_argv_with_context(&argv, &context, now);
        let shell_result = crate::classify_with_context(&request, &context, now);
        for result in [argv_result, shell_result] {
            assert_eq!(result.classification, JobClass::Unknown);
            assert_eq!(result.locality, crate::Locality::Unknown);
            assert_eq!(result.reason, Reason::EndpointAmbiguous);
            assert_eq!(result.uncertainty, crate::Uncertainty::Observe);
        }
    }
}

#[test]
fn endpoint_scans_obey_the_existing_work_limit() {
    let context = EndpointContext {
        captured_at_ms: 10_000,
        ..EndpointContext::default()
    };
    let args = vec![
        OsString::from("ssh"),
        OsString::from("x".repeat(16_000)),
        OsString::from("make"),
    ];
    let (result, stats) = analyze_argv_with_context(&args, &context, 10_000);
    assert_eq!(result.classification, JobClass::Unknown);
    assert!(stats.work <= MAX_WORK);
}

fn engine_context(current: &str, proof: bool) -> EndpointContext {
    let mut facts = vec![
        EndpointFact {
            kind: EndpointKind::SshDestination,
            selector: "@local-addresses".into(),
            endpoints: vec!["192.0.2.5".into()],
        },
        EndpointFact {
            kind: EndpointKind::DockerContext,
            selector: "@current".into(),
            endpoints: vec![current.into()],
        },
    ];
    if proof {
        facts.push(EndpointFact {
            kind: EndpointKind::DockerContext,
            selector: "@local-proof/0".into(),
            endpoints: vec![current.into()],
        });
    }
    EndpointContext {
        captured_at_ms: 10_000,
        facts,
        ..EndpointContext::default()
    }
}

fn run_result(words: &[&str], context: &EndpointContext) -> crate::Classification {
    let argv: Vec<OsString> = words.iter().map(OsString::from).collect();
    crate::classify_argv_with_context(&argv, context, 10_000)
}

#[test]
fn docker_run_on_a_proven_local_engine_is_a_local_container_job() {
    let local = engine_context("unix:///fixture/docker.sock", true);
    for words in [
        &["docker", "run", "app:dev"][..],
        &[
            "docker", "run", "--rm", "-it", "-e", "A=1", "app:dev", "make", "-j",
        ],
        &["docker", "run", "-d", "--name=web", "-p", "80:80", "web"],
    ] {
        let result = run_result(words, &local);
        assert_eq!(
            (result.classification, result.locality, result.reason),
            (
                JobClass::Build,
                crate::Locality::LocalContainer,
                Reason::LocalEndpointBuild
            ),
            "{words:?}"
        );
        assert_eq!(result.uncertainty, crate::Uncertainty::None, "{words:?}");
    }
}

#[test]
fn docker_run_on_a_remote_engine_stays_remote_and_never_local() {
    let remote = engine_context("tcp://192.0.2.30:2376", false);
    let result = run_result(&["docker", "run", "--rm", "app:dev"], &remote);
    assert_eq!(
        (result.classification, result.locality, result.reason),
        (
            JobClass::RemoteExec,
            crate::Locality::Remote,
            Reason::RemoteEndpointExec
        )
    );
}

#[test]
fn docker_run_with_an_unproven_or_unrecognised_form_stays_ambiguous() {
    let unproven = engine_context("unix:///fixture/docker.sock", false);
    let proven = engine_context("unix:///fixture/docker.sock", true);
    let remote_ssh = engine_context("ssh://build01", true);
    for (words, context) in [
        // A Unix URI alone never proves a local engine.
        (&["docker", "run", "app"][..], &unproven),
        // No image, an unlisted option or a flag missing its value.
        (&["docker", "run", "--rm"][..], &proven),
        (&["docker", "run", "--privileged", "app"][..], &proven),
        (&["docker", "run", "--name"][..], &proven),
        (&["docker", "run", "-itd", "app"][..], &proven),
        // The engine selected on the command line is not the captured one.
        (
            &["docker", "-H", "unix:///other.sock", "run", "app"][..],
            &proven,
        ),
        (
            &["docker", "--context", "missing", "run", "app"][..],
            &proven,
        ),
        (&["docker", "run", "app"][..], &remote_ssh),
    ] {
        let result = run_result(words, context);
        assert_eq!(
            (result.classification, result.reason, result.uncertainty),
            (
                JobClass::Unknown,
                Reason::EndpointAmbiguous,
                crate::Uncertainty::Observe
            ),
            "{words:?}"
        );
    }
}
