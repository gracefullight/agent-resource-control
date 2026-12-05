//! Headless Sweeper through built `arcctl` and a real resident daemon or a
//! scripted older peer (NFR-018 item 3, MET-018 item 1; headless lane).
//!
//! - `journey::headless_sweeper_journey_and_candidate_count`
//! - `coherence::a_failed_git_lookup_or_a_root_removed_mid_scan_keeps_observations_coherent`
//! - `coherence::a_closed_switch_skips_the_docker_preview_before_any_engine_call`
//! - `older_peer::an_older_sweep_v1_daemon_reports_scan_and_inventory_unsupported_without_a_destructive_fallback`
//! - `seam::headless_seam_legacy_run_is_unchanged_and_an_older_daemon_never_receives_a_run`
//!   (contract seam)
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "sweep_headless/coherence.rs"]
mod coherence;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "sweep_headless/git_shim.rs"]
mod git_shim;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_headless/journey.rs"]
mod journey;
#[path = "sweep_project/lab.rs"]
mod lab;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_headless/older_peer.rs"]
mod older_peer;
#[path = "sweep_headless/seam.rs"]
mod seam;
#[path = "sweep_docker/stub.rs"]
mod stub;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
