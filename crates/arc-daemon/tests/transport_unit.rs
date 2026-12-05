//! Compile the owned modules before task-4 wires them into the daemon binary.
#![allow(dead_code)]

#[path = "../src/admission.rs"]
mod admission;
#[path = "../src/connection.rs"]
mod connection;
#[path = "../src/job_meter_dispatch.rs"]
mod job_meter_dispatch;
#[path = "support/journey.rs"]
mod journey;
#[path = "../src/limits.rs"]
mod limits;
#[path = "../src/meter.rs"]
mod meter;
#[path = "../src/platform.rs"]
mod platform;
#[path = "support/runtime.rs"]
mod runtime;
#[path = "../src/runtime_metrics.rs"]
mod runtime_metrics;
mod support;
#[path = "../src/transport.rs"]
mod transport;
#[path = "../src/transport_test_support.rs"]
mod transport_test_support;

#[path = "phase1_event_audit/job_security.rs"]
mod audit_job_security;
#[path = "phase1_event_audit/lifecycle.rs"]
mod audit_lifecycle;

#[path = "../src/transport_tests.rs"]
mod tests;
