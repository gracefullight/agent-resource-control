//! Lane A Project Sweep integration evidence beyond `sweep_project.rs`
//! (a second target keeps each binary inside its time limit): the roots
//! client's `sweep.capabilities` negotiation, the dependency switch and
//! monorepo (AT-SWP-17), nested repositories, the never-read-contents rule,
//! a local database inside a stale tree (SWP-031),
//! the per-root figures of
//! `arcctl sweep roots list` and the scan-only case, through built `arcctl`
//! and either a real resident daemon or a scripted IPC peer.
//!
//! - `contents::swp027_the_scan_never_reads_file_contents`
//! - `contents::swp031_a_local_database_inside_a_stale_build_tree_is_never_deleted`
//! - `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`
//! - `negotiation::roots_commands_negotiate_sweep_v1_before_their_first_roots_request`
//! - `negotiation::an_unsupported_or_invalid_advertisement_cannot_reach_a_roots_request`
//! - `nested::swp027_nested_repositories_submodules_and_worktrees_count_separately`
//! - `roots_list::swp026_root_list_reports_each_roots_candidates_protections_and_reclaimed_bytes`
//! - `scan_only::sweeper_scan_only_records_the_candidate_and_estimate_but_deletes_nothing`
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

#[path = "sweep_project_more/contents.rs"]
mod contents;
#[path = "sweep_project_more/dependencies.rs"]
mod dependencies;
#[path = "sweep_project/lab.rs"]
mod lab;
#[path = "sweep_project_more/negotiation.rs"]
mod negotiation;
#[path = "sweep_project_more/nested.rs"]
mod nested;
#[path = "sweep_project_more/roots_list.rs"]
mod roots_list;
#[path = "sweep_project_more/scan_only.rs"]
mod scan_only;
