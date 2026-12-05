//! TRF-019 items 13-14 on a stored, running DEV_SERVER job: every reader
//! that did not negotiate long leases receives the contract projection
//! UNKNOWN/UNKNOWN/UNRESOLVED_COMMAND/OBSERVE (diagnostics without an
//! admission), never BUILD; only `traffic.long-lease.v1.diagnostics.job`
//! returns the exact record and its lease.
use crate::{
    common::{jobs, Env, Held},
    fixture::rpc,
};
use arc_ipc::{
    jobs::{JobId, StatusRequest, StatusResult, OPERATION_JOB_STATUS},
    traffic::{catalogue, diagnostics, long_lease, native},
    Classification, Reason,
};
use serde_json::json;

pub fn earlier_readers_receive_unknown_and_the_long_lease_read_is_exact() {
    let env = Env::start(&[], &["vite"]);
    let dev = Held::spawn(
        env.exec(&["vite", "serve"], "tty", &env.marker("dev")),
        env.marker("dev"),
        "dev server started under its lease",
    );
    let job = jobs(&env.db(), "DEV_SERVER")[0].0.clone();
    let unknown = json!(Classification::unresolved(Reason::UnresolvedCommand));
    let payload = json!({ "job_id": job });

    // The desktop's native readers, the Bun-script and Python readers and v1.
    for operation in [
        native::OPERATION_DIAGNOSTICS_JOB,
        catalogue::OPERATION_DIAGNOSTICS_JOB,
        diagnostics::OPERATION_PYTHON_JOB,
        diagnostics::OPERATION_JOB,
    ] {
        let value = rpc(&env.f, operation, payload.clone());
        assert_eq!(value["classification"], unknown, "{operation}: {value}");
        assert!(value["admission"].is_null(), "{operation}: {value}");
        assert!(!value.to_string().contains("BUILD"), "{operation}: {value}");
        assert!(
            !value.to_string().contains("DEV_SERVER"),
            "{operation}: {value}"
        );
    }

    // A protocol-1 job snapshot carries the same projection.
    let request = StatusRequest::ById {
        job_id: JobId::try_from(job.clone()).unwrap(),
    };
    let status: StatusResult =
        serde_json::from_value(rpc(&env.f, OPERATION_JOB_STATUS, json!(request))).unwrap();
    let StatusResult::Found { job: snapshot } = status else {
        panic!("{status:?}");
    };
    assert_eq!(json!(snapshot.classification), unknown);

    // The negotiated long-lease read: the exact record and the held lease.
    let exact = rpc(&env.f, long_lease::OPERATION_DIAGNOSTICS_JOB, payload);
    assert_eq!(
        exact["classification"],
        json!({"classification": "DEV_SERVER", "locality": "HOST_LOCAL",
            "reason": "VITE_DEV", "uncertainty": "NONE"}),
        "{exact}"
    );
    assert_eq!(exact["admission"]["state"], "RUNNING", "{exact}");
    assert_eq!(exact["admission"]["permit_active"], true, "{exact}");

    dev.release("dev server");
    env.finish();
}
