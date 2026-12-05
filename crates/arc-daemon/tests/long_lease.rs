//! Lane C target (TRF-019): DEV_SERVER and WATCH long leases through built
//! `arcctl exec`, `arcctl classify`, `arcctl job diagnostics` and the
//! installed hook against a real resident daemon. Every program is an
//! offline stub on the sandbox PATH; every process gets a cleared
//! environment, a temporary HOME and explicit socket and database paths.
//! Waits are on observed state; the 60 s deadlines are diagnostic watchdogs.
//!
//! Command forms, from official tool documentation (retrieved 2026-11-26;
//! quoted in `arc-detector` `catalogue/long_running`):
//! - Vite CLI <https://vite.dev/guide/cli>: `vite`, aliases `vite dev`, `vite serve`;
//! - Next.js CLI <https://nextjs.org/docs/app/api-reference/cli/next>: `next dev`;
//! - webpack CLI <https://webpack.js.org/api/cli/>: `webpack serve`, `--watch`/`-w`;
//! - TypeScript <https://www.typescriptlang.org/docs/handbook/compiler-options.html>:
//!   `--watch` (`-w`);
//! - cargo-watch <https://github.com/watchexec/cargo-watch>: `cargo watch -x check`.
#[path = "long_lease/common.rs"]
mod common;
#[path = "long_lease/dev_server.rs"]
mod dev_server;
#[allow(dead_code)] // Shared lane C steps; this target uses a subset.
#[path = "traffic_policy/fixture.rs"]
mod fixture;
#[path = "long_lease/forms.rs"]
mod forms;
#[path = "support/journey.rs"]
mod journey;
#[path = "long_lease/projection.rs"]
mod projection;
#[allow(dead_code)] // The shared fixture also serves unrelated workloads.
#[path = "support/runtime.rs"]
mod runtime;
mod support;
#[path = "long_lease/watch.rs"]
mod watch;

use arc_ipc::{
    traffic::{self, long_lease},
    Classification, JobClass, Locality, Reason, Request, Uncertainty,
};
use runtime::Fixture;
use serde_json::json;

/// Seam: a protocol-1 peer receives every DEV_SERVER and WATCH record as
/// UNKNOWN, the earlier `traffic.job` operation refuses them on a real
/// daemon, and only `traffic.long-lease.v1` is answered for them.
#[test]
fn seam_protocol_1_projection_of_dev_server_and_watch_is_unknown() {
    let unknown = Classification {
        classification: JobClass::Unknown,
        locality: Locality::Unknown,
        reason: Reason::UnresolvedCommand,
        uncertainty: Uncertainty::Observe,
    };
    let records: Vec<_> = long_lease::VOCABULARY
        .iter()
        .map(|(reason, class)| Classification {
            classification: *class,
            locality: Locality::HostLocal,
            reason: *reason,
            uncertainty: Uncertainty::None,
        })
        .collect();
    let _serial = support::serial();
    let fixture = Fixture::new();
    let mut daemon = fixture.spawn_isolated("");
    let observer = arc_ipc::jobs::ProcessIdentity::capture(std::process::id()).unwrap();
    for (index, record) in records.iter().enumerate() {
        assert!(record.is_consistent(), "{record:?}");
        assert_eq!(record.legacy(), unknown);
        let mut request = Request::new(format!("v1-{index}"), traffic::OPERATION_TRAFFIC_JOB);
        request.payload = json!({"action":"ENQUEUE","job_id":format!("{index:032x}"),
            "observer":observer,"classification":record});
        let mut stream = runtime::connect(&fixture.socket);
        let response = arc_ipc::exchange(&mut stream, &request).unwrap();
        assert!(response.result.is_none(), "{response:?}");
        assert!(response.error.is_some(), "{response:?}");
    }
    let mut stream = runtime::connect(&fixture.socket);
    let probe = Request::new("long-lease-probe", long_lease::OPERATION_CAPABILITIES);
    let response = arc_ipc::exchange(&mut stream, &probe).unwrap();
    assert_eq!(
        traffic::interpret_probe_for(
            &probe,
            &response,
            long_lease::OPERATION_CAPABILITIES,
            long_lease::CAPABILITY
        ),
        traffic::ProbeResult::Supported
    );
    daemon.stop(libc::SIGTERM);
}

/// TRF-019 items 1-9: every listed form, and a Bun script whose one leaf is
/// `vite`, classifies to its class on `arcctl classify` and is stored with
/// that record by `arcctl exec`, which runs its stub once under a long
/// lease that is released once.
#[test]
fn trf_019_every_listed_form_classifies_and_runs_once_under_a_released_long_lease() {
    let _serial = support::serial();
    forms::every_listed_form_classifies_and_runs_once();
}

/// TRF-019 item 10: while a DEV_SERVER lease from built `arcctl exec` is held
/// and visible in SQLite and `arcctl job diagnostics`, a BUILD under the
/// Build window of one is granted and runs once; the lease is released once.
#[test]
fn trf_019_build_is_granted_beside_a_held_dev_server_lease_through_arcctl_exec() {
    let _serial = support::serial();
    dev_server::build_beside_a_held_lease(dev_server::Route::Exec);
}

/// TRF-019 item 11: the same through the installed Claude Code hook: the
/// vendor's `vite dev` and `cargo build` are rewritten to `hook-exec` and
/// executed by the vendor's shell.
#[test]
fn trf_019_build_is_granted_beside_a_held_dev_server_lease_through_the_installed_hook() {
    let _serial = support::serial();
    dev_server::build_beside_a_held_lease(dev_server::Route::Hook);
}

/// TRF-019 items 12 and 15: a WATCH start beyond the burst of one is QUEUED
/// with the start-rate reason in SQLite and `arcctl job diagnostics`, never
/// holds a BUILD, and is granted once its token is due; a queued WATCH start
/// cancelled by its caller starts nothing and writes no permit.
#[test]
fn trf_019_watch_beyond_the_burst_is_queued_then_granted_and_a_cancelled_start_never_runs() {
    let _serial = support::serial();
    watch::beyond_the_burst_is_queued_then_granted_and_cancel_starts_nothing();
}

/// TRF-019 items 13-14: every diagnostics reader except
/// `traffic.long-lease.v1.diagnostics.job` (the desktop's native readers,
/// Bun-script, Python and v1) receives a stored DEV_SERVER job as
/// UNKNOWN/UNKNOWN/UNRESOLVED_COMMAND/OBSERVE with no admission; the
/// long-lease read returns the exact record and its lease.
#[test]
fn trf_019_desktop_and_earlier_readers_receive_unknown_and_the_long_lease_read_is_exact() {
    let _serial = support::serial();
    projection::earlier_readers_receive_unknown_and_the_long_lease_read_is_exact();
}
