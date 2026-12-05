//! Lane A Project Sweep (SRS 12.14; SWP-026..031, AT-SWP-15..18, DEC-025,
//! ADR-015; switches `sweeper.project_roots`, `sweeper.build_artifacts`,
//! `sweeper.dependency_dirs`) through built `arcctl` and a real resident
//! daemon. Each test has a cleared environment, a temporary HOME with
//! fixture Git repositories, past ages written with `utimensat` (never
//! waited for), fixture processes holding a cwd or an open file that are
//! killed on drop, and observed-state waits with a 60 s watchdog.
//!
//! Lane A evidence for integration:
//! - SWP-026 items 1–6 and the derived switch: `registration::swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch`.
//! - SWP-027 items 1, 2 and 4, SWP-028 item 4, SWP-030 item 7, SWP-031
//!   items 1–4, AT-SWP-15–16, DEC-025 item 3 and ADR-015:
//!   `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`.
//! - SWP-027 items 3 and 5 are in `sweep_project_more`:
//!   `nested::swp027_nested_repositories_submodules_and_worktrees_count_separately`
//!   and `contents::swp027_the_scan_never_reads_file_contents`.
//! - SWP-028 items 1–3 and 5, build-artifacts switch and DEC-025 item 1:
//!   `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`.
//! - SWP-029, SWP-031 items 5-6, AT-SWP-17, dependency switch and DEC-025
//!   item 2 are in `sweep_project_more`:
//!   `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`.
//! - SWP-030 items 1–5 and AT-SWP-18: the age test above plus
//!   `protection::swp030_recent_git_activity_with_a_later_tree_change_keeps_the_candidate`,
//!   `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate` and
//!   `protection::swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted`.
//! - Interrupted deletion:
//!   `protection::swp030_restart_refuses_changed_identity_and_finishes_unchanged_identity`.
//!
//! Integration additions live in the second target `sweep_project_more.rs`
//! (negotiation of `sweep.capabilities`, per-root figures of `roots list`,
//! scan-only). The default `arcctl sweep history` text (masked path,
//! catalogue class, last-activity evidence, reclaimed bytes) is asserted at
//! the end of the AT-SWP-15 test above.
//!
//! SWP-026 item 7 is proven through the registered native command in
//! `apps/desktop/src-tauri/tests/registered_commands.rs`. SWP-030 item 6 (a
//! candidate on a different filesystem) is EXTERNAL on this host: a second
//! filesystem cannot be mounted inside a fixture-owned directory and a
//! DiskArbitration volume under `/Volumes` is not writable (closing.md lists
//! the commands). No fake is written: an injected device value or a symlink
//! would not prove the production check.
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

#[path = "sweep_project/lab.rs"]
mod lab;
#[path = "sweep_project/protection.rs"]
mod protection;
#[path = "sweep_project/registration.rs"]
mod registration;
#[path = "sweep_project/scan.rs"]
mod scan;
