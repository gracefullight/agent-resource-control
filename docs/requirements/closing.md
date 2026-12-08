# Phase 0 closure inventory

This inventory fixes the finite cases for the five selected rows from the
[SRS](ARC_SRS_2026-11-06.md). Each numbered item is a required case or a
finite group of the explicitly named variants. `HOST` means an isolated,
offline fixture can exercise the production CLI/daemon path on this host;
`EXTERNAL` would mean the remaining acceptance actually needs an unavailable
external environment. External items below require a live cluster or a Windows/WSL environment.
The agent scenario is simulated, not live vendor or GitHub acceptance. A
missing HOST test is work remaining, not Blocked.

The named test mapping and the current integration assessment are below.
A focused test receipt is not the runner's final verification. The 42 historical simulated remote fixtures remain separate from
the unique named built-CLI/real-daemon cases and are not counted twice for
the two routes. A remote-case report must give each denominator separately,
plus recognized-remote, UNKNOWN and false-local counts on each production
route. UNKNOWN must never be counted as recognized remote.

Sources: [parser §8.2](ARC_SRS_2026-11-06.md#82-파서-아키텍처),
[locality §8.5](ARC_SRS_2026-11-06.md#85-locality-판정네트워크-요청과-로컬-컴퓨팅의-분리),
[detector §8.7](ARC_SRS_2026-11-06.md#87-detector-요구사항),
[safety §17.3](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙),
[NFR §18](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) and
[traffic acceptance §21.2](ARC_SRS_2026-11-06.md#212-gherkin-기반-acceptance-tests--traffic).
Unless otherwise stated, locality evidence is in
`capture_integration::closing_locality`, shell evidence is in
`capture_integration::closing_shell`, and hook/execution evidence is in
`capture_integration::closing_exec`; all must exercise built CLI and daemon,
not only a pure detector or a separately submitted classification.

## DET-005 — remote CI and SSH exclusion

Source: §8.5, §8.7 DET-005; linked AT-TRF-02, AT-TRF-04 and AT-TRF-12.

1. **HOST** — `gh workflow run build.yml` with proven remote host: REMOTE_CI;
   evidence: installed-hook execution in `closing_exec` (AT-TRF-02).
2. **HOST** — `gh run watch` and `gh run view`: REMOTE_CI queries;
   evidence: each named case in `closing_locality`.
3. **HOST** — `git push` with a proven remote CI destination and
   `gitlab pipeline run` with a proven remote host: REMOTE_CI; evidence:
   each named case in `closing_locality`.
4. **HOST** — `ssh build01 'make test'` with a proven remote destination:
   REMOTE_EXEC; evidence: `closing_locality`.
5. **HOST** — `docker --context prod build .` and `docker buildx build .`
   with proven remote endpoints: REMOTE_EXEC; evidence: `closing_locality`
   and the held-permit Buildx execution (AT-TRF-04).
6. **HOST** — `kubectl exec remote-pod -- make` without placement proof is
   UNKNOWN/OBSERVE; see `closing_locality::kubectl_without_placement_proof_stays_observed_without_starting_a_probe`. Proven remote placement is item 12.
7. **HOST** — `ssh -L8080:localhost:80 build01` forwarding, a missing Docker
   context, and a Buildx builder with mixed local/remote nodes:
   UNKNOWN/OBSERVE; evidence: `closing_locality`.
8. **HOST** — `make test && gh workflow run ci.yml` with the literal Makefile
   and proven remote CI endpoint specified in DET-001 item 7: MIXED; evidence:
   `closing_shell` on both production routes. This item is classification
   evidence; the stage-by-stage control of the same compound is
   [AT-TRF-12](#at-trf-12--mixed-command) and
   [DET-016](#det-016--stage-by-stage-permits-for-mixed-commands).
9. **HOST** — `docker build .` and `docker buildx build .` with proven local
   engine/builder endpoints are BUILD controls placed in a Local Container:
   `arcctl classify` and the negotiated `job.status.container.v1` reader name
   the compute location `LOCAL_CONTAINER`; every reader that did not negotiate
   it (`*.locality.v1`, Traffic diagnostics, the desktop) receives the
   HOST_LOCAL projection, and a protocol-1 reader keeps UNKNOWN. Each control
   takes one queue entry and one reservation. For `act -j build`,
   `wsl.exe -- cargo build`, and the fixture `./self-hosted-runner` with no
   proof of their execution endpoint, the expected result is UNKNOWN/OBSERVE.
   The SRS labels
   an actual WSL workload LOCAL_VM and a runner on this machine HOST_LOCAL;
   these unproved negative controls do not complete those broader
   local-detection cases. Evidence: individual `closing_locality` controls;
   the local-endpoint controls are
   `closing_locality::docker_local_listener_controls_use_both_production_routes_and_admission`,
   which is macOS-only.
10. **HOST** — `pnpm run deploy` with fixture script
    `cargo build && gh workflow run ci.yml` and a proven remote CI endpoint is
    MIXED. Evidence:
    `capture_integration::closing_locality::pnpm_deploy_literal_build_and_remote_ci_is_mixed_on_both_routes`.
11. **HOST** — for `docker --context prod build .`, explicit local versus
    remote endpoint facts take precedence over the context name; conflicting
    or incomplete endpoint evidence is UNKNOWN/OBSERVE. Evidence:
    `closing_locality`.
12. **EXTERNAL** — a pod observed on a genuinely remote cluster has proven
    remote placement. The local capture path does not probe a cluster; the
    simulated pod fact is not a live placement observation.
13. **HOST** — `act -j build` with an explicit Unix Docker endpoint and a
    fixture listener proven to be a local engine is BUILD with compute
    location `LOCAL_CONTAINER` (HOST_LOCAL for a reader that did not negotiate
    it) and receives local admission: one queue entry and one reservation.
    Evidence: the case "act on local engine" of the same macOS-only test.
14. **HOST** — a same-PC simulated self-hosted runner starts a locally
    managed `cargo build`; its actual child identity and local admission are
    recorded. An arbitrary runner without that evidence stays UNKNOWN.
15. **EXTERNAL** — `wsl.exe -- cargo build` with actual LOCAL_VM placement
    requires a Windows host with WSL; the unproved macOS control in item 9
    remains UNKNOWN/OBSERVE.

## SAFE-008 — remote work is not forcibly scheduled locally

Source: §17.3 SAFE-008 and §8.5; linked AT-TRF-02, AT-TRF-04, AT-SWP-20.

1. **HOST** — installed-hook `gh workflow run build.yml` executes while a
   separate local Build permit remains held, with no new queue entry or
   reservation; evidence: `closing_exec` (also AT-TRF-02).
2. **HOST** — remote SSH and remote Docker context/Buildx execution are
   recorded against their actual stub child without local queue or reservation;
   evidence: `closing_locality` and held-permit Buildx test (AT-TRF-04).
3. **HOST** — remote Git push, GitLab dispatch and gh queries do not acquire a local permit; kubectl without placement proof remains UNKNOWN/OBSERVE without a local permit. Proven remote pod placement is item 6.
4. **HOST** — unresolved remote destinations and SSH forwarding remain
   UNKNOWN/OBSERVE without forced local scheduling; evidence:
   `closing_locality`.
5. **HOST** — mixed local-test/remote-CI classification is not misrepresented
   as a blanket remote bypass; evidence: `closing_shell`. The stage-by-stage
   control of the two named compounds is separate evidence, assessed under
   [AT-TRF-12](#at-trf-12--mixed-command); no live dispatch is claimed.
6. **EXTERNAL** — a genuinely remote pod and its remote execution require a live cluster; see DET-005 item 12.

AT-SWP-20 also requires a remote Docker context to disable the Docker sweep
switch **and** a local context's unconnected named volume to remain a candidate
without deletion when the volume switch is OFF. Neither a remote-build
classification nor this scheduling row completes that sweep acceptance test.

## NFR-007 — zero false-local for the finite remote cases

Source: §18 NFR-007 and the named §8.5 examples; linked AT-TRF-02 and
AT-TRF-04. This is the mission's finite SRS-derived set, not a claim to have
enumerated every possible official trigger.

Preservation evidence, separate from the numbered HOST acceptance cases: retain
CI01–CI20 and EP01–EP22 (42 simulated cases) and report their outcomes per
detector route. The fixture tests are
`remote_ci::ci01_through_ci20_remote_denominator_is_zero_false_local_on_both_routes`
and `remote_endpoints::named_simulated_srs_endpoint_denominator_has_zero_false_local`.
These injected-fact detector tests are not built-CLI/daemon execution evidence.

1. **HOST** — the distinct production-path remote cases in DET-005 items 1–6
   and SAFE-008 items 1–3 have named inputs and outcomes on both CLI
   classification and execution routes; report denominator, recognized remote,
   UNKNOWN, and false-local (must be zero) without double-counting routes or
   overlapping cases. Production-path evidence:
   `capture_integration::closing_locality::proven_remote_cases_never_classify_local_on_either_route`
   and `capture_integration::closing_exec::installed_claude_hook_executes_same_remote_child_with_held_build_permit`.
2. **HOST** — ambiguous/unknown controls and local controls in DET-005 items
   7 and 9 are reported separately from proven-remote cases. Passing
   production-path evidence:
   `capture_integration::closing_locality::ambiguous_and_local_controls_are_counted_separately`.
3. **EXTERNAL** — the genuinely remote pod-placement case in DET-005 item 12 requires a live cluster; its unproved control is HOST and remains UNKNOWN.

## AT-TRF-02 — agent-triggered GitHub Actions bypass

Source: [AT-TRF-02](ARC_SRS_2026-11-06.md#at-trf-02-원격-github-actions-우회).

1. **HOST** — install an existing supported hook in a temporary home and
   submit the representative `gh workflow run build.yml` agent event; the
   returned command is the one executed. Evidence: `closing_exec`.
2. **HOST** — against a real daemon and offline gh stub while another local
   Build permit is held, the same execution is recorded REMOTE_CI; stub runs
   exactly once and creates no local queue entry or reservation. Correlate
   event, execution and child/daemon record. Evidence: `closing_exec`.
3. **HOST** — preserve argv, cwd, environment, stdin/stdout/stderr, exit
   status, existing Cargo/Bun build-hook rewrites and normal vendor permission
   evaluation, without an approval decision. The installed-hook tests in
   `closing_exec` compare the actual execution and native result in sh, Bash
   and zsh, including aliases, functions, the continuing shell and zsh line
   numbers. Non-default inherited shell options, altered special parameters and
   descriptor limits below 256 are outside the operator's stated scope.
4. **HOST** — delayed endpoint capture beyond the former preparation budget
   still registers with a healthy daemon and classifies/executes the same child
   once; genuine daemon outage remains fail-open. Use injected clock and
   observed state. Evidence: named exec-route regression and `closing_exec`.

## DET-001 — Bash/zsh direct, pipeline and compound recognition

Source: §8.2 grammar, §8.7 DET-001, §8.5 mixed example, linked AT-TRF-12.
Run each applicable case as both Bash and zsh inspection and through the
managed execution route; unsafe dynamic forms may be UNKNOWN/OBSERVE rather
than guessed. All evidence targets are `closing_shell` unless specified.

1. **HOST** — direct `cargo build` is BUILD/HOST_LOCAL; `bun test`,
   `cargo test 'two words'`, and `MODE=test cargo test` are TEST/HOST_LOCAL.
   Evidence: `capture_integration::closing_shell::direct_commands_are_classified_on_both_routes`.
2. **HOST** — `cargo test | cargo test`, `cargo test && cargo test`,
   `cargo test || cargo test`, `cargo test; cargo test` and `(cargo test)`
   are TEST/HOST_LOCAL. Evidence:
   `capture_integration::closing_shell::test_pipelines_and_compounds_are_classified_on_both_routes`.
3. **HOST** — `cargo test $(printf x)`: conservative UNKNOWN/OBSERVE without
   evaluating the substitution during classification. Evidence:
   `capture_integration::closing_shell::command_substitution_is_observed_without_evaluation`.
4. **HOST** — with the offline cargo fixture at each indicated path,
   `./cargo build`, `<fixture-root>/bin/cargo build` (a literal absolute
   path), and `./검증/cargo build` are BUILD/HOST_LOCAL. With an existing
   fixture directory, `cd fixtures && cargo build` is BUILD/HOST_LOCAL;
   `cd "$TARGET" && cargo build`, with `TARGET=fixtures`, is UNKNOWN/OBSERVE
   because the directory is dynamically selected. Evidence:
   `capture_integration::closing_shell::literal_paths_and_directory_changes_are_classified_on_both_routes`.
5. **HOST** — `env cargo test`, `timeout 10 cargo build`, `nice cargo test`,
   `sudo cargo build` and `printf x | xargs cargo test`. The first and third
   are TEST/HOST_LOCAL, the second is BUILD/HOST_LOCAL, and the sudo and
   piped-input xargs cases are UNKNOWN/OBSERVE. Use offline wrappers, not a
   real privilege operation. Evidence:
   `capture_integration::closing_shell::literal_and_unproved_wrappers_are_classified_on_both_routes`.
6. **HOST** — `sh -c 'cargo test'` is TEST/HOST_LOCAL on both routes; evidence: `capture_integration::closing_shell::nested_sh_literal_is_local_test_on_both_routes`.
   For `bash -c 'gh workflow run build.yml'` with a fixture `BASH_ENV`, and
   `bash -lc 'gh workflow run build.yml'` with a fixture login profile, the
   startup files set `GH_HOST=localhost`: both are UNKNOWN/OBSERVE on both
   routes, and inspection does not run startup. Passing baseline evidence:
   `capture_integration::closing_shell::nested_bash_startup_cannot_borrow_captured_endpoint_facts_on_either_route`.
7. **HOST** — `make test && gh workflow run ci.yml` with a literal Makefile
   `test` recipe `cargo test`, and `bun test && gh workflow run ci.yml`, with
   a proven remote CI endpoint, are MIXED on both routes. Evidence:
   `capture_integration::closing_shell::actual::bash_and_zsh_execute_the_same_direct_pipeline_compound_and_mixed_commands`.
   On `arcctl exec -- bash -c` the MIXED record is the request record and its
   two stages are recorded separately. Classification alone does not establish
   AT-TRF-12; its local-Test control is the separate evidence in
   [AT-TRF-12](#at-trf-12--mixed-command), and no live dispatch is claimed.
8. **HOST** — the following dynamic wrapper fixtures are UNKNOWN/OBSERVE on
   both routes; inspection does not execute their contents. `./build.sh`
   contains `#!/bin/sh` followed by `exec "$RUNNER"`; `pnpm run deploy` has
   `package.json` script `"deploy": "cargo build && $DEPLOY_STEP"`; `make test`
   has `Makefile` recipe `$(TEST_RUNNER) test`; `just test` has `Justfile`
   recipe `{{env_var("TEST_RUNNER")}} test`; and `task test` has a
   `Taskfile.yml` `test` command `{{.TEST_RUNNER}} test`. The fixture sets
   `RUNNER` and `TEST_RUNNER` to the offline `cargo` stub and `DEPLOY_STEP` to
   `gh workflow run ci.yml`. Production-path evidence:
   `capture_integration::closing_shell::dynamic_wrappers_and_targets_are_observed_on_both_routes`.
   Separately, `npm run verify` has `package.json` scripts
   `"preverify": "$PREVERIFY"` and `"verify": "eslint && vitest"`; with
   `PREVERIFY` set to an offline stub, the dynamic lifecycle makes the whole
   invocation UNKNOWN/OBSERVE on both routes and is not executed by inspection.
   Evidence:
   `capture_integration::closing_shell::npm_verify_with_dynamic_lifecycle_is_observed_on_both_routes`.
   These dynamic controls do not replace DET-005 item 10's distinct literal
   mixed deployment script.

The PowerShell, cmd, Windows Drive/UNC and unrelated language-catalog cases in
§8.2 are not Bash/zsh DET-001 cases. Their own requirement rows remain
independent. Classification of either mixed example is not AT-TRF-12's
stage-by-stage acceptance; that acceptance was assessed later, with its own
named tests, in [Phase 0 locality and desktop](#phase-0-locality-and-desktop).

## Task 1 baseline evidence

The first-wave named built-CLI/real-daemon baseline comprises four distinct
offline cases, observed on each production route: the proven gh workflow case
in `closing_locality::proven_gh_remote_is_the_same_inspected_and_executed_child`,
the custom-command control in
`closing_exec::unknown_child_runs_once_with_native_arguments_and_recorded_outcome`,
and Bash `-c` and `-lc` startup controls in
`closing_shell::nested_bash_startup_cannot_borrow_captured_endpoint_facts_on_either_route`.
The production-path baseline denominator is **4**, with **1 recognized remote,
3 UNKNOWN, and false-local: 0** per route; the two routes observe the same four
cases. These controls do not complete the full SRS-derived inventories above.
Protocol-1's existing syntax-only classification remains compatible; the CLI
rejects a confident legacy reply when the guarded contextual analysis does not
agree, as checked by
`classify::tests::repair::nested_bash_rejects_legacy_peer_results_when_startup_can_change_endpoints`.

The two preserved simulated detector fixture tests were rerun independently:
their separate simulated denominator is **42** (CI01–CI20 and EP01–EP22),
with **42 recognized remote, 0 UNKNOWN and false-local: 0** per route. These
injected facts are not live endpoint or vendor acceptance. An ordinary run
with `LLVM_PROFILE_FILE` set also passed the new closure cases and the exact
environment comparison; that checks forwarding, not a coverage measurement.

Task 1 used `oma-backend`. The focused CLI/daemon build passed. Named checks
passed for the detector guard and frozen protocol-1 matrix, the CLI legacy-peer
guard and existing capture path, the three `capture_integration::closing_`
tests, four `shared_execution_contract::synthetic_` tests, both simulated
denominators and the daemon/CLI classification matrices. Scoped Clippy passed
for detector and CLI all targets and daemon all targets; scoped rustfmt and
`git diff --check` passed. The first version of the guard failed the frozen
protocol-1 matrix and empty-shell diagnostic; a contextual-only guard repaired
both. A preliminary daemon/CLI matrix run failed its old CLI expectation for
case 17; its prior fixture did not establish account/interface isolation.
The repaired matrix retained the protocol-1 assertion, required the new
UNKNOWN/OBSERVE CLI result, installed synthetic account/interface interposition
and passed again with an isolated daemon. Runner-owned checks remain pending.

Task 1 repair rechecked the named detector and legacy-peer guards, all three
closure baselines, the daemon/CLI contract matrix, four synthetic shared
execution tests, and both simulated-denominator tests; all passed. The three
closure baselines and the exact-environment test also passed with
`LLVM_PROFILE_FILE` set. `cargo build -p arc-cli -p arc-daemon --bin arcctl
--bin arc-exec-fixture --bin arc-daemon` passed before those checks. The
simulated and production baseline denominators above remain distinct; none of
the planned lane tests above is asserted to have passed in this repair.
The first inventory-structure check failed because its assertion compared an
uppercase word against lowercased text; the corrected check passed for all
five sections, consecutive numbering and the named examples. The contract
check passed for its size, the exact four commands and non-ignored handoffs.

Lane coordination: `crates/arc-cli/src/exec/capture.rs::merge_invocation`
currently rejects UNKNOWN leaves before merging endpoint facts, while
`crates/arc-cli/src/exec/metadata.rs::classify_with_context` delegates
non-Bun native argv to the detector without expanding shell or target
metadata. The positive Make/mixed and native `sh -c` cases therefore need
the shell-parser, locality-capture and exec owners to connect their respective
routes; integration owns final wiring. These are planned lane obligations,
not passing evidence from the task 1 baselines.

The configured Serena tools were unavailable, so inspection used scoped reads
of already identified files. Git reported `av.yaml: Operation not permitted`;
the tracked HEAD blob is readable but does not establish the current runner
configuration or configured container health. Global worktree cleanliness and
those runner prerequisites remain unverified.

## Selected row status

| Row | Status | Remaining item |
| --- | --- | --- |
| DET-001 | Complete | None in the numbered HOST list. |
| DET-005 | Blocked | External remote pod and Windows WSL placement. |
| SAFE-008 | Blocked | External remote pod placement. |
| NFR-007 | Blocked | External remote pod placement. |
| AT-TRF-02 | Complete | None in the numbered HOST list under the operator's shell-state ruling. |

## Integration evidence and outstanding boundary

The current repair inspected Actor snapshot commit
`8795feb3575e0f3f3f175253df6ef696af076bc9`, tree
`350e64fd5d9923bcfc6ecb742d3a5da6d278b202`; its hook, test and documentation
edits are uncommitted on that snapshot. The earlier integration attempt inspected snapshot commit
`282168c41863fab677de50c4d81d95517bfc05a8`, tree
`35658d5ec45e8c584baeecb101b231bad1b5e4fd`, with its integration edits then
uncommitted. The preceding repair inspected snapshot `ffd79b71ca0e07f0e5855b87170378f3e7d6f659`,
tree `76eba86d02af69a0b8929e2cde170200424404de`, which includes those earlier
deliveries. The repair edits are uncommitted on this snapshot. The accepted
committed baseline is `566db287c54320a49692ac238220b180f21787fe`, tree
`b7622ba1c876b8cc4680358acbd4857ac304cce8`. These are focused local checks,
not the runner's final execution or independent QA.

The initial pnpm mixed test returned UNKNOWN on both routes; after bounded
capture and script-proof wiring it passed on both. The first Make mixed run
failed because macOS's case-insensitive filesystem made `makefile` and
`Makefile` aliases; selecting Make's actual precedence fixed it. The first
closed-stderr trace test failed because the helper process reopened a standard
descriptor; the revised shell-side check passed alone and in the 19-test
hook/execution group. These are repaired failures, not flaky-test exclusions.

- DET-005 items 1–5: `closing_locality::proven_gh_remote_is_the_same_inspected_and_executed_child`, `closing_locality::proven_remote_cases_never_classify_local_on_either_route`, `closing_locality::gitlab_explicit_public_endpoint_and_unresolved_controls_on_both_routes`, and `closing_locality::remote_docker_and_ssh_execute_while_local_build_permit_remains_held`.
- DET-005 items 6–7, 9 and 11: `closing_locality::kubectl_without_placement_proof_stays_observed_without_starting_a_probe`, `closing_locality::ambiguous_and_local_controls_are_counted_separately`, `closing_locality::explicit_prod_context_takes_precedence_over_docker_host_on_both_routes`, and `closing_locality::docker_local_listener_controls_use_both_production_routes_and_admission`. The last test includes the proven-local act item 13; item 14 is `closing_locality::integration::same_pc_runner_starts_a_recorded_locally_admitted_build_child`. The local engine listener inventory is simulated and the socket is not contacted by classification.
- DET-005 items 8 and 10: `closing_shell::actual::bash_and_zsh_execute_the_same_direct_pipeline_compound_and_mixed_commands`, `closing_shell::actual::makefile_selection_and_post_capture_changes_fail_closed_on_both_routes`, and `closing_locality::pnpm_deploy_literal_build_and_remote_ci_is_mixed_on_both_routes`; `closing_locality::integration::pnpm_manifest_change_after_capture_is_observed_on_both_routes` checks revalidation.
- SAFE-008 items 1–5 and NFR-007 items 1–2 use the same named cases; `closing_exec::installed_claude_hook_executes_same_remote_child_with_held_build_permit` proves the installed-hook child and held-permit record together.
- DET-001 items 1–8: `closing_shell::direct_commands_are_classified_on_both_routes`, `test_pipelines_and_compounds_are_classified_on_both_routes`, `command_substitution_is_observed_without_evaluation`, `literal_paths_and_directory_changes_are_classified_on_both_routes`, `literal_and_unproved_wrappers_are_classified_on_both_routes`, `nested_sh_literal_is_local_test_on_both_routes`, `nested_bash_startup_cannot_borrow_captured_endpoint_facts_on_either_route`, `dynamic_wrappers_and_targets_are_observed_on_both_routes`, `npm_verify_with_dynamic_lifecycle_is_observed_on_both_routes`, `actual::bash_and_zsh_execute_the_same_direct_pipeline_compound_and_mixed_commands`, and `actual::zsh_startup_that_changes_endpoints_is_observed_on_both_routes`. `actual::managed_bash_and_zsh_records_name_the_real_shell_child` ties the held fixture child to the daemon's shell-child identity. These are under `capture_integration::closing_shell`; the shell tests exercise the same source through real isolated Bash/zsh managed entry points.
- AT-TRF-02 items 1–2 and 4: `closing_exec::installed_claude_hook_executes_same_remote_child_with_held_build_permit`, its Bash and zsh variants, `injected_capture_delay_keeps_daemon_registration_and_child_identity`, and `actual_daemon_outage_still_runs_the_offline_child_once`. Item 3 includes `installed_hook_preserves_sh_functions_and_aliases`, the Bash and zsh function and alias regressions, and `edge_cases::installed_hook_preserves_default_shell_state_after_managed_execution`, `installed_hook_preserves_later_zsh_line_number_in_default_shell`, and `installed_hook_preserves_zsh_environment_when_command_ends_with_semicolon`. `edge_cases::installed_hook_passes_through_zsh_script_context_when_exec_position_is_unknown` checks the conservative script fallback.

In the preceding snapshot's separate isolated-shell comparisons, Bash 5.3 with
`BASH_XTRACEFD=10` directed to stderr produced 225 extra stderr bytes for the
rewritten event, while status and stdout matched; descriptor 3 matched all
three. With zsh tracing enabled, the submitted `gh` command's output matched,
but a subsequent `print` in the same shell was traced at `zsh:23` instead of
`zsh:1` because the returned rewrite contains source newlines. These are
observed stream differences on that snapshot. The current single-line rewrite
fixes the default-shell line-number difference. The operator's later ruling
places inherited xtrace and high trace descriptors outside this mission's
acceptance; the earlier high-descriptor observation is not claimed fixed.

The current focused repair passed `cargo test -p arc-daemon --test
managed_exec closing_exec -- --test-threads=1` (26 tests), including the
installed-hook held-permit, deadline and outage cases. The five new edge cases
also passed with `LLVM_PROFILE_FILE` supplied; that establishes propagation,
not coverage. `cargo test -p arc-cli --bin arcctl hooks -- --test-threads=1`
passed 23 tests; the Claude and Cursor hook targets passed 27 and 44. Scoped
CLI and daemon-test Clippy and changed-file rustfmt checks passed. An initial
unqualified `--exact` filter selected zero tests and is not counted; the
corrected line-number test first reproduced `23` versus `1` and then passed.
The `closing_locality` group passed 14 tests and `closing_shell` passed 15.
The earlier `remote_ci::derived_hooks_and_real_daemon_bypass_a_held_build_permit_with_one_offline_gh_execution` also passed.
Both named simulated-denominator tests passed in the daemon test target; a
prior attempt against the detector's reserved test target selected zero tests
and is not counted. The 42 simulated and 10 production-path cases retain the
separate outcomes documented in [traceability](traceability.md#phase-0-closure-integration-evidence).
An exploratory interrupted-work test with a 10-descriptor limit still failed
on `/bin/sh`; limits below 256 are outside the operator's later ruling and
remain a follow-up. That exploratory test was not part of the tracked snapshot.

The preceding repair's checks used `oma-backend`, offline Cargo and `RUSTC_WRAPPER=`. The
scoped CLI fixture build passed. `cargo test -p arc-cli --bin arcctl hooks`
passed 23 tests, and the Claude and Cursor hook test targets passed 27 and 44.
`cargo test -p arc-daemon --test managed_exec capture_integration::closing_exec`
passed 21, including both new exact-event trace regressions, the held-permit
hook execution, injected capture delay and genuine-outage execution. The
held-permit case also passed with `LLVM_PROFILE_FILE` set; this is forwarding
evidence, not a coverage measurement. The two runner-reported classification
tests, `literal_payloads_and_options_are_preserved_in_one_request` and
`actual_daemon_and_cli_delivered_contract_matrix`, passed after linking the
system Bash and zsh executables into the temporary fixture PATH. Named
Kubernetes no-probe, local Docker listener, pnpm mixed-script, and real
Bash/zsh mixed-command tests passed. Scoped CLI and daemon-test Clippy and
changed-file rustfmt checks passed. The two simulated-denominator tests and
all four named tests in the 10-case production denominator were rerun in
this repair and passed; the counts remain 42/42 remote for the simulated set
and 9 remote plus 1 UNKNOWN for the separate production set, with zero
false-local on each route.

The first trace test attempt lacked the separately built `arcctl` fixture;
after the scoped build, both new trace regressions reproduced the reported
differences. Intermediate hook changes failed existing zsh compatibility and
the hook rewrite shape assertion; those failures were fixed and their groups
passed above. An attempted `arc-cli --lib` check failed because that package
has no library target; the binary-target hook check passed. The high-descriptor
observation belongs to that earlier snapshot. The
runner's workspace, desktop, coverage, traceability and harness gates remain
pending; `av.yaml` still returns `Operation not permitted`, so its actual
configuration and any configured container health are not established here.

The 42 simulated cases and the 10 named production-path remote/uncertain
cases are accounted separately in [traceability](traceability.md#phase-0-closure-integration-evidence).
`AT-TRF-12` and `AT-SWP-20` kept their existing statuses in that cycle;
AT-TRF-12 was assessed later in
[Phase 0 locality and desktop](#phase-0-locality-and-desktop). The Kubernetes
probe remains removed; an API endpoint alone does not prove pod placement.

## Remaining Phase 0 inventories

These lists record the SRS obligations and their existing traceability status;
they do not promote unrelated rows. `HOST` identifies a locally testable case,
including one that has not yet been implemented or rerun. `EXTERNAL` identifies
a case requiring the stated unavailable platform or installed environment.
Historical evidence for each row is in its corresponding primary row in
[traceability](traceability.md); a historical receipt is not a new check.
SAFE-001, SAFE-007, NFR-010 and R-007 were assessed in the later Reaper
safety cycle; their named tests are in
[Phase 0 Reaper safety, ownership and recovery](#phase-0-reaper-safety-ownership-and-recovery).
AT-GUI-01, AT-GUI-04, DEC-003, DEC-004, DEC-012, DEC-022, G-02, ADR-002 and
ADR-005 were assessed in the locality and desktop cycle; their named tests are
in [Phase 0 locality and desktop](#phase-0-locality-and-desktop).
NFR-001 to NFR-005, R-004, DET-002 and NFR-022 were assessed in the Phase 1
entry cycle; the measured values, the conditions of each test and the two
rows that hold external items only are in
[Phase 1 entry: assessment](#phase-1-entry-assessment).

### Requirements

- **DET-002** — 1. **EXTERNAL** PowerShell direct command and quoting on Windows; 2. **EXTERNAL** Windows cmd direct command and quoting. Blocked; items 1 and 2 remain, both need a Windows host, and neither was run or claimed.
- **DET-006** — 1. **HOST** the selected remote `gh workflow run` does not occupy a local slot. Complete in the existing row; this does not itself close AT-TRF-02's hook journey.
- **DET-007** — 1. **HOST** an unverified command remains UNKNOWN/OBSERVE and executes without forced admission. Complete in the existing row.
- **DET-008** — 1. **HOST** analysis of a fixture build and poisoned metadata does not execute the workload. Complete in the existing row.
- **SAFE-001** — 1. **HOST** owned process identity is tracked; 2. **HOST** a process of unknown ownership is never automatically killed by the Reaper. Complete.
- **SAFE-007** — 1. **HOST** current-user job and socket ownership checks; 2. **EXTERNAL** another authenticated account's files and processes remain inaccessible. Blocked; only item 2 remains.
- **SAFE-011** — 1. **HOST** genuine daemon failure does not indefinitely prevent an ordinary development command. Complete in the existing row.
- **NFR-001** — 1. **HOST** measure long-run idle daemon CPU against the stated 0.5% target. Complete; `phase0_targets::nfr_001_idle_daemon_cpu_below_half_percent_of_one_core`.
- **NFR-002** — 1. **HOST** measure settled idle daemon RSS against the stated 50 MB target; 2. **EXTERNAL** establish the result on each required platform. Blocked; only item 2 remains. Item 1: `bounded::native_probe_then_full_100000_attempt_workload`.
- **NFR-003** — 1. **HOST** measure bypass-hook P95 against the stated 50 ms target. Complete; `phase0_targets::nfr_003_installed_hook_bypass_p95_overhead_within_50_ms`.
- **NFR-004** — 1. **HOST** measure small local IPC round trips against the stated 20 ms P95 target. Complete; `bounded::native_probe_then_full_100000_attempt_workload`.
- **NFR-005** — 1. **HOST** measure cached ordinary classification against the stated 50 ms P95 target. Complete; `phase0_targets::nfr_005_cached_ordinary_classification_p95_within_50_ms`.
- **NFR-010** — 1. **HOST** forced termination and restart preserve database integrity; 2. **HOST** run the integrity check on the recovered database. Complete.
- **NFR-014** — 1. **HOST** a new non-destructive job executes once when the daemon is unavailable. Complete in the existing row.
- **NFR-022** — 1. **EXTERNAL** after real login, the installed daemon passes its health check; 2. **EXTERNAL** the installed tray passes its health check. Blocked; items 1 and 2 remain, both need an installed login service and tray, and neither was run or claimed.

### Acceptance tests

- **AT-TRF-11** — 1. **HOST** UNKNOWN command passes without a local permit; 2. **HOST** its actual execution and native result are retained. Complete in the existing row.
- **AT-GUI-01** — 1. **HOST** closing the fixture window hides it and leaves the daemon running; 2. **EXTERNAL** installed macOS menu-bar and Windows tray remain available after window close. Blocked; only item 2 remains.
- **AT-GUI-04** — 1. **HOST** About shows the specified icon-only links and Try OMA; 2. **EXTERNAL** each link opens its official destination in the real default browser. Blocked; only item 2 remains.

### Product decisions, goals, architecture and risks

- **DEC-001** — 1. **HOST** the product and switch display the specified Agent Resource Control / ARC identity. Complete.
- **DEC-003** — 1. **HOST** GUI and CLI use the shared Rust daemon; 2. **EXTERNAL** per-user installation and lifecycle on the required platforms. Blocked; only item 2 remains.
- **DEC-004** — 1. **HOST** fixture window close hides without daemon exit; 2. **EXTERNAL** installed macOS menu-bar and Windows tray behavior. Blocked; only item 2 remains.
- **DEC-005** — 1. **HOST** daemon uses Rust/Tokio and SQLite without a persistent Node or LLM service. Complete.
- **DEC-006** — 1. **HOST** desktop uses the declared React 19 and TypeScript 7 stack. Complete.
- **DEC-007** — 1. **HOST** Bun is the declared JS/TS package manager. Complete.
- **DEC-008** — 1. **HOST** desktop uses the declared Tailwind, basecn and Phosphor stack. Complete.
- **DEC-009** — 1. **HOST** Biome is the declared JS/TS formatting and lint tool. Complete.
- **DEC-012** — 1. **HOST** the named local and remote endpoint controls in DET-005; 2. **EXTERNAL** proven remote pod placement and Windows WSL placement. Blocked; only item 2 remains. These cases do not close other endpoint families.
- **DEC-022** — 1. **HOST** specified About icons and CTA are displayed; 2. **EXTERNAL** actual browser opening of their official destinations. Blocked; only item 2 remains.
- **G-02** — 1. **HOST** the named finite remote triggers bypass local admission; 2. **EXTERNAL** remaining placement-dependent scenarios; 3. **HOST** [AT-TRF-03](#at-trf-03--local-docker-build): a local Docker build is placed as Local Container and takes a Build reservation; 4. **HOST** [AT-TRF-12](#at-trf-12--mixed-command): only the local Test stage of the mixed command is admitted and the remote CI trigger uses no local slot. Blocked; only item 2 remains. The SRS names AT-TRF-02, 03, 04 and 12 for this goal (§1.2 and §24); AT-TRF-02 and AT-TRF-04 are already Complete, so items 3 and 4 are the whole remainder of the former open item.
- **ADR-002** — 1. **HOST** separated Rust daemon and React/Tauri GUI; 2. **EXTERNAL** installed cross-platform lifecycle. Blocked; only item 2 remains.
- **ADR-005** — 1. **HOST** named endpoint-based local, remote and UNKNOWN decisions; 2. **EXTERNAL** live pod and WSL placement; 3. **HOST** a local Docker engine is placed as Local Container ([DET-011](#det-011--local-dockerwsl-detection) item 1); 4. **HOST** a local Buildx builder is placed as Local Container (DET-011 item 2); 5. **HOST** stage-by-stage permits for the two named mixed compounds ([DET-016](#det-016--stage-by-stage-permits-for-mixed-commands) items 1 and 2). Blocked; only item 2 remains. Items 3 to 5 are the cases its related IDs DET-011 and DET-016 and the §8.5 table give, and replace the former open item; WSL placement stays in item 2.
- **ADR-011** — 1. **HOST** the declared Bun, TS7, React19, Tailwind4, basecn, Phosphor and Biome stack is maintained. Complete.
- **R-004** — 1. **HOST** macOS admission fallback; 2. **EXTERNAL** Windows and Linux capability/hard-limit behavior. Blocked; only item 2 remains. Item 1: `traffic_cli::measurement::two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full`.
- **R-007** — 1. **HOST** PID/start-time identity evidence; 2. **HOST** Reaper revalidation before acting on a reused PID. Complete.
- **R-018** — 1. **HOST** pinned dependencies and Rust/TS agreement; 2. **HOST** native no-bundle build smoke; 3. **EXTERNAL** multi-OS smoke. Blocked (switch-catalogue integration): item 2 is `arc-desktop --test tray_resources` `measure::built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss`; Remaining: 3 (EXTERNAL).

## Phase 0 Reaper safety, ownership and recovery

This cycle assessed four rows from the inventories above against their
numbered cases: SAFE-001, SAFE-007, NFR-010 and R-007. Sources:
[safety §17.3](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙),
[NFR §18](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) and the
[risk register §25](ARC_SRS_2026-11-06.md#25-위험제약대응-책임). The shared
route, definitions and fixture seams are in the
[cycle contract](../../.arc-verify/phase-0-reaper-safety/contract.md).

Unless stated otherwise the tests below are in the `arc-daemon` target
`managed_exec` and run the built `arcctl`, a daemon and a real fixture child
with a cleared environment, a temporary HOME and explicit socket and database
paths. Two kinds of daemon appear, and each case says which:

- the **real daemon** is the `arc-daemon` binary, started isolated;
- a **fixture daemon** (`arc-reaper-daemon-fixture`,
  `arc-recovery-daemon-fixture`) compiles the production daemon sources and
  runs the same startup, adding only the seams named in the contract: an
  injected Reaper clock, a pass trigger and named faults, or a commit barrier.

### SAFE-001 — unknown ownership is never reaped

1. **HOST** — owned process identity is tracked.
   `reaper_safety::managed_route_tracks_owned_child` (real daemon): the job
   row names the wrapper and the child's PID, start time and boot, and a fresh
   native capture of that PID is the same identity.
   `reaper_safety::owned_inactive_child_reclaimed_and_recorded` (fixture
   daemon): a verified registration is recorded `PROVEN`; after the owner
   session is observed ended and the grace period has elapsed on the injected
   clock, the wrapper signals its own child, and the decision rows and four
   audit rows end in `RECLAIMED` / `TERMINATION_CONFIRMED`.
2. **HOST** — a process of unknown ownership is never automatically killed by
   the Reaper. `reaper_safety::protected_candidates_receive_no_signal`
   (fixture daemon): a real child of a client that never registers is recorded
   `BLOCKED` / `UNKNOWN_OWNERSHIP`; two forged registrations are rejected; a
   live owner session gives `SESSION_ACTIVE`; a restart of the daemon on the
   same database gives `INSUFFICIENT_AUTHORITY`. Both children stay alive and
   then exit by their own code 17.
   `reaper_safety::unconfirmed_actions_are_never_recorded_as_reclaimed`
   shows that an unread reply or a lost capability is never recorded as a
   reclaim. `reaper_escalation::injected_authority_and_stale_request_faults_send_no_signal_and_never_claim_reclaim`
   and `reaper_escalation::indeterminate_identity_sends_nothing_and_ignored_sigterm_escalates_after_grace`
   cover injected authority, stale-request and indeterminate-identity faults.

The linked AT-SWP-01 and AT-SWP-14 keep their own Pending status.

### SAFE-007 — current-user job and socket ownership

1. **HOST** — current-user job and socket ownership checks (real daemon).
   `current_user_ownership::built_cli_current_user_socket_and_job_ownership`:
   the endpoint is a socket owned by the effective user with mode `0600`; the
   daemon, CLI and child report this user's real and effective UID; the job is
   bound to the CLI that registered it and to the child that CLI launched.
   `current_user_ownership::forged_or_mismatched_job_identity_is_rejected`:
   the live daemon named as observer, an unrelated live same-user process or
   the observer itself named as child, and completion or attach as the CLI from
   another same-user peer (with and without a forged proof callback) are all
   rejected and leave the job unchanged; PID 1 never becomes a verified running
   child. A relay that forwards requests unchanged is still accepted.
2. **EXTERNAL** — another authenticated account's files and processes remain
   inaccessible. This needs a real second account on the host. It was not run,
   selected or claimed; every process above runs as the current user, and a
   same-user forged identity is not a second-account test.

### NFR-010 — database integrity after forced termination

1. **HOST** — forced termination and restart preserve database integrity
   (recovery fixture daemon, real SQLite writer).
   `crash_recovery::forced_daemon_death_before_commit_rolls_back_and_integrity_ok`:
   the writer is held inside the commit hook of one lifecycle start; an
   independent connection sees the write lock held, job 700 committed and job
   701 absent; the daemon gets SIGKILL there. After restart 700 is found, 701
   is not, and 701 registers again as `Created`.
   `crash_recovery::forced_daemon_death_after_commit_survives_and_integrity_ok`:
   the writer is held after the commit and before the reply; job 702 is
   visible, and a copy of the main file alone lacks it, so it exists only in
   the WAL; the daemon gets SIGKILL there. After restart 702 and 703 are found
   and the retry is `Unchanged`.
2. **HOST** — run the integrity check on the recovered database. Both tests
   restart the daemon on the same database and WAL, then read `ok` from the
   daemon's doctor report and from `PRAGMA integrity_check` on an independent
   connection, with `journal_mode` still `wal`.

The barriers are socket announcements, not sleeps. The uncommitted change is
lost from SQLite's page cache; a transaction large enough to spill
uncommitted frames into the WAL is not exercised. The linked AT-SWP-10 stays
Pending/Outstanding: its browser-profile GC crash scenario is not demonstrated.

### R-007 — PID reuse

1. **HOST** — PID/start-time identity evidence.
   `reaper_safety::managed_route_tracks_owned_child` (real daemon): a record
   with the live child's PID and a start time one tick earlier probes as
   `Mismatch`, and the exited child probes as `Missing`. The `arc-platform`
   unit test
   `reaper_identity::tests::fresh_direct_child_evidence_rejects_stale_identity_and_changed_fields`
   covers the parent, UID and executable fields of the same evidence.
2. **HOST** — Reaper revalidation before acting on a reused PID (fixture
   daemon). `reaper_safety::stale_recorded_identity_keeps_live_child_alive`: a
   live child is paired with a stale recorded identity, first at the daemon
   (`IDENTITY_MISMATCH`, nothing claimed) and then at the wrapper
   (`WRAPPER_IDENTITY_MISMATCH`, the claim withdrawn); the child stays alive
   and exits by its own code 17.
   `reaper_safety::revalidation_precedes_every_signal`: ten failing
   conditions and one wrapper refusal are each evaluated before SIGTERM and
   again before SIGKILL; none delivers a signal, and the escalation happens
   only after a separate, fully revalidated request. The wrapper-side gate is
   covered by the `arc-cli` unit tests
   `mismatched_identity_is_refused_and_each_accepted_request_sends_one_signal`
   and `no_signal_is_sent_after_reaped_clears_supervision`.

These are stale-identity tests. No test observes the operating system reusing
a PID, and AT-SWP-14 keeps its Pending status. The identity-bound supervision
is the wrapper itself: it is the child's direct parent and only reaper, and it
checks PID, start time, parent, both UIDs and the executable's path, device
and inode while holding the wait gate, so the PID cannot be reaped or reused
between the check and the signal. The daemon never signals.

### Row outcomes

| Row | Status | Remaining item |
| --- | --- | --- |
| SAFE-001 | Complete | None in the numbered HOST list. |
| SAFE-007 | Blocked | External cross-account case (item 2). |
| NFR-010 | Complete | None in the numbered HOST list. |
| R-007 | Complete | None in the numbered HOST list. |

At the end of this cycle Phase 0 was 18 Complete, 10 Partial, 8 Pending and
4 Blocked of 40; see
[traceability](traceability.md#phase-0-reaper-safety-integration-evidence).
The current counts are under
[Phase 1 entry: assessment](#phase-1-entry-assessment).

### Integration checks and boundary

This integration inspected Actor snapshot
`40d2ca1735e865da3ea24fb9ab512f5d912f7463`, tree
`5a58415d96c44c0f4f3c5463a635bb99a76cb528`; the accepted committed baseline is
`86fac84ec77e216f2d86b8c072140ccdf91564b7`, tree
`27635eb500955608140eb71ba557adc5bf5ae371`. One test repair and the
documentation edits are uncommitted on that snapshot. These are focused local
checks using `oma-backend` and offline Cargo, not the runner's final
verification or the independent QA report.

- Passed on the final source: `cargo fmt --all -- --check`; `cargo clippy
  --workspace --all-targets -- -D warnings`; `cargo test -p arc-daemon --test
  managed_exec` twice in succession, 163 of 163 each time; and the 17 Reaper,
  ownership, recovery and forwarder tests again serially on their own.
- Passed before the second forwarder fix below, which changed only that test
  file: `arc-storage` 172 (116 unit tests and its integration targets,
  including the four `nfr010` tests); `arc-platform` 15; `arc-ipc` 128; the
  `arcctl` unit tests 184; and the unit tests of `arc-daemon` 142 and of the
  Reaper and recovery fixture daemons 127 each.
  `bun scripts/requirements/traceability.ts` reports the matrix valid with
  the counts above.
- Repaired, two causes in one test: the runner's integration check of
  2026-11-21T12:12Z failed
  `capture_integration::closing_locality::forwarded_docker_socket_is_not_contacted_or_treated_as_local`
  in the full run (`ConnectionRefused` at the first probe) and passed it
  alone. First cause: the test waited for the forwarder's socket file, which
  exists from `bind` before `listen` accepts. The probe now retries a refused
  connect within the existing 60-second deadline; a refused connect reaches
  nothing, so the barrier is unchanged. With only that fix the test then
  failed once alone, in the first of ten repeated runs, before any daemon had
  started. Second cause: the target listener is nonblocking and on macOS an
  accepted socket inherits that mode, so the sentinel read could return
  `WouldBlock` between the forwarder's connect and its write. A temporary
  300 ms delay before that write reproduced the failure every time; with the
  accepted socket set to blocking the delayed test passed, and the delay was
  removed. On the final source the test passed in 40 repeated runs alone and
  in both full runs. Under the mission rule this test failed in a full run
  and once alone; both failures have an identified cause and a repair.
- Recorded, not reproduced: the recovery lane reported one full-run failure
  of `current_user_ownership::relay_holding_upstream_cannot_change_the_observers_request`
  on the earlier version of that file. The delivered version no longer
  unwraps that read, and the test passed in the runner's check and in every
  run above.
- Not run here, by assignment: the workspace test command, coverage, the
  architecture harness, SwiftPM-backed tests, desktop tests and any browser
  or screen check.

Gaps that the row statuses do not cover: no test runs the resident
`arc-daemon` with `ARC_REAPER=process` on its own interval; foreground
protection is reached only through an injected fault; the lease and protected
conditions are written into the ownership tables by the test because no
production writer exists yet; scheduled (Traffic, Governor) jobs are not
registered with the Reaper.

Unmet prerequisite: the working `av.yaml` and the global `settings.yaml`
return `Operation not permitted`, directly and through `av doctor`. The
tracked `av.yaml` blob declares no container-observation target, but the
configuration in effect cannot be read from this workspace. Whether container
targets are configured, and their health, availability and recent errors, is
therefore not established, and this document does not claim mission
completion.

## Phase 0 locality and desktop shell: finite Phase 2 lists

The replacements for G-02 item 3 and ADR-005 item 3 above name cases that
belong to four Phase 2 rows. Their finite lists are fixed here before any lane
starts; the interfaces and file ownership are in the
[cycle contract](../../.arc-verify/phase-0-locality-desktop/contract.md).
Sources: [locality §8.5](ARC_SRS_2026-11-06.md#85-locality-판정네트워크-요청과-로컬-컴퓨팅의-분리),
[detector §8.7](ARC_SRS_2026-11-06.md#87-detector-요구사항) and
[traffic acceptance §21.2](ARC_SRS_2026-11-06.md#212-gherkin-기반-acceptance-tests--traffic).

This section fixed the obligations before the lanes started. Integration then
assessed every item against a named test; the files, the conditions and the
row outcomes are in
[Phase 0 locality and desktop](#phase-0-locality-and-desktop), and the status
line under each list is that assessment. An item
counts only when the path a user's command takes (the installed hook,
`hook-exec`, `arcctl exec` or `arcctl classify`, then a real daemon) produces
the behaviour with offline stubs; an injected fact proves the classifier only.
No live Docker engine, GitHub dispatch or vendor runtime is run or claimed.

"Proven local endpoint" below means an isolated Docker context and Buildx
builder whose Unix endpoint has a fixture listener the existing socket
inventory proves to be a local engine. Classification never contacts that
socket. The compute location is the negotiated value `LOCAL_CONTAINER`; a
protocol-1 peer or a reader that did not negotiate it receives a valid earlier
record instead.

### AT-TRF-03 — local Docker build

1. **HOST** — `docker buildx build .` with a proven local endpoint is recorded
   BUILD with compute location Local Container on the `arcctl exec` route.
   Test: `local_container_buildx_via_exec`.
2. **HOST** — the same command on the `hook-exec` route. Test:
   `local_container_buildx_via_hook_exec`.
3. **HOST** — the global resource budget is checked: on both routes the build
   takes one BUILD queue entry and reservation; while a separate Build permit
   is held the offline docker stub has zero starts, then runs exactly once and
   releases its permit. Asserted by the two tests above.
4. **HOST** — classification executes nothing and contacts no socket, and
   `arcctl classify` names the location. Test:
   `local_container_classify_contacts_no_socket`.

Status: Complete. Every item has a passing test; all three tests are
macOS-only.

### AT-TRF-12 — mixed command

1. **HOST** — `bun test && gh workflow run ci.yml` with a proven remote CI
   endpoint through the installed hook: the local Test stage is recorded
   TEST/HOST_LOCAL and admitted; while a separate TEST permit is held it has
   zero starts, then runs exactly once and releases its permit; the gh stage
   is recorded REMOTE_CI with no queue entry or reservation and is not delayed
   by a held Build permit; both stage records are linked to the one request.
   Test: `mixed_bun_stages_via_hook`.
2. **HOST** — the same compound through `arcctl exec -- bash -c`. Test:
   `mixed_bun_stages_via_exec`.
3. **HOST** — shell semantics are preserved: a failing test stage prevents the
   gh stage, and arguments, working directory, environment, streams and exit
   status are unchanged. Test: `mixed_failing_test_stage_skips_gh_stage`, with
   the exact comparisons in the two tests above.
4. **HOST** — the command graph is analysed without executing anything. Test:
   `mixed_classify_executes_nothing`.

Status: Complete. Every item has a passing test.

### DET-011 — local Docker/WSL detection

1. **HOST** — `docker build .` on a proven local engine is BUILD with compute
   location Local Container on both production routes and takes a BUILD
   reservation. Tests: `local_container_docker_build_via_exec`,
   `local_container_docker_build_via_hook_exec`.
2. **HOST** — `docker buildx build .` with a proven local context and builder,
   as AT-TRF-03 items 1 to 3. Tests: `local_container_buildx_via_exec`,
   `local_container_buildx_via_hook_exec`.
3. **HOST** — remote, mixed-node, missing or conflicting endpoints keep their
   existing REMOTE_EXEC or UNKNOWN/OBSERVE result and take no local
   reservation (the AT-TRF-04 control). Test:
   `local_container_other_endpoints_unchanged`.
4. **HOST** — detection contacts no socket and runs nothing. Test:
   `local_container_classify_contacts_no_socket`.
5. **HOST** — `act -j build` on a proven local engine shares the reason
   `LOCAL_ENDPOINT_BUILD` and the §8.5 expectation, so it moves with the Docker
   cases. Test: `closing_locality::docker_local_listener_controls_use_both_production_routes_and_admission`,
   which is macOS-only (`#[cfg(target_os = "macos")]`, it injects the socket
   inventory through `DYLD_INSERT_LIBRARIES`); on another host this item has no
   executed evidence.
6. **HOST** — the location is additive vocabulary: a protocol-1 peer keeps
   protocol-1 vocabulary and every reader that did not negotiate receives the
   HOST_LOCAL projection. Test: `local_container_projection_for_earlier_peers`
   (daemon replies: protocol-1 status, locality status, the three Traffic
   diagnostics operations and an earlier-peer enqueue). For the desktop reader
   two further tests continue from the same record:
   `registered_traffic_diagnostics_return_the_local_container_projection`
   (`apps/desktop/src-tauri/tests/registered_commands_support/traffic_diagnostics.rs`)
   and "local container build diagnostics are read as the HOST_LOCAL
   projection and LOCAL_CONTAINER is rejected"
   (`apps/desktop/tests/traffic-scripts-contract.test.ts`). These are three
   tests joined by one identical record (daemon reply, registered command,
   TypeScript reader), not one end-to-end test.
7. **EXTERNAL** — `wsl.exe -- cargo build` with actual LOCAL_VM placement
   needs a Windows host with WSL (DET-005 item 15). Not selected or claimed.

Status: Blocked; only item 7 remains. Items 1, 2, 4, 5 and 6 have executed
evidence on macOS only.

The Sweeper's Docker switch condition (SRS §12.15, `sweeper.docker`) cites
DET-011 but belongs to the Sweeper rows and is not an item here.

### DET-016 — stage-by-stage permits for mixed commands

1. **HOST** — `bun test && gh workflow run ci.yml`: the stage-by-stage permits
   of AT-TRF-12 items 1 and 2 on both routes. Tests:
   `mixed_bun_stages_via_hook`, `mixed_bun_stages_via_exec`.
2. **HOST** — `make test && gh workflow run ci.yml` with the literal Makefile
   recipe `cargo test` and a proven remote CI endpoint: the same on both
   routes. Tests: `mixed_make_stages_via_hook`, `mixed_make_stages_via_exec`.
3. **HOST** — a failing test stage prevents the gh stage and the compound's
   exit status is the shell's. Test: `mixed_failing_test_stage_skips_gh_stage`.
4. **HOST** — a compound that cannot be separated safely (command
   substitution, redirection, a dynamic target, a startup-altering nested
   shell) keeps today's MIXED or UNKNOWN/OBSERVE pass-through with no stage
   record. Test: `mixed_unseparable_compounds_pass_through`.
5. **HOST** — classification executes nothing. Test:
   `mixed_classify_executes_nothing`.

Status: Complete. Every item has a passing test.

Exactly these two compounds are separated. Every other source, including
`sh -c` and `zsh -c` on the `arcctl exec` route, keeps today's result.

## Phase 0 locality and desktop

This cycle assessed thirteen rows against their numbered cases: nine Phase 0
rows from the [remaining inventories](#remaining-phase-0-inventories)
(DEC-003, DEC-004, ADR-002, AT-GUI-01, AT-GUI-04, DEC-022, DEC-012, G-02 and
ADR-005) and the four Phase 2 rows whose
[finite lists](#phase-0-locality-and-desktop-shell-finite-phase-2-lists)
replaced the two former open items (AT-TRF-03, AT-TRF-12, DET-011 and
DET-016). The interfaces are in the
[cycle contract](../../.arc-verify/phase-0-locality-desktop/contract.md).
Sources: [product decisions §0](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정),
[product goals §1.2](ARC_SRS_2026-11-06.md#12-제품-목표),
[architecture decisions §4.4](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records),
[locality §8.5](ARC_SRS_2026-11-06.md#85-locality-판정네트워크-요청과-로컬-컴퓨팅의-분리)
and the linked acceptance tests.

### Where the tests are and what limits them

- **Desktop shell**, under `apps/desktop/src-tauri/tests`: `lifecycle.rs`
  (target `lifecycle`), and `registered_commands_support/input_validation.rs`
  and `registered_commands_support/traffic_diagnostics.rs` (target
  `registered_commands`). Each builds the application through
  `configure_with_ports` with the production command handlers on Tauri's mock
  runtime. `apps/desktop/tests/credits.test.ts` and
  `apps/desktop/tests/traffic-scripts-contract.test.ts` are Bun tests of the
  React About view and of the TypeScript reader.
- **Mixed stages**, under
  `crates/arc-daemon/tests/managed_exec/capture_integration` (target
  `managed_exec`): `closing_exec/stages.rs` for the installed-hook route and
  `closing_shell/stages.rs` for `arcctl exec -- bash -c`. Both run
  `closing_shell/stages/admission.rs` with the helpers in
  `closing_shell/stages/harness.rs`.
- **Local container**, same target: `closing_locality/local_container.rs` with
  `local_container/fixture.rs` and `local_container/readers.rs`, and
  `closing_locality/docker_controls.rs`.

A test that starts a binary runs the built `arcctl` and the real `arc-daemon`
with a cleared environment, a temporary HOME and explicit socket and database
paths, against offline stubs. The conditions below limit what the evidence
shows:

- **macOS-only local proof.** The six local-proof container tests (every
  `local_container_*` test except `local_container_other_endpoints_unchanged`)
  and the Docker controls test are compiled only on macOS: the listener
  inventory that proves a local engine is injected through
  `DYLD_INSERT_LIBRARIES`. They ran on this macOS host; on another host those
  items have no executed evidence.
- **Hook route for the container literals.** The two `*_via_hook_exec` tests
  first assert that the installed Claude hook returns exactly
  `'<arcctl>' hook-exec -- <literal>`, and then run that `hook-exec` command
  directly. The vendor shell is not in between, because macOS removes
  `DYLD_INSERT_LIBRARIES` for system shells and with it the injected inventory.
- **Four-core Traffic budget.** The four `mixed_*_stages_via_*` tests start
  the daemon with `ARC_TRAFFIC_CPU_BUDGET_MILLIS=4000`. With the default
  two-core budget one held Build reservation is the whole budget, so the Test
  stage would also wait for the build; with four cores only the TEST window
  delays it. On the hook route the rewrite returned by the installed Claude
  hook is run by `/bin/sh` (Bun compound) and `/bin/zsh` (Make compound). The
  Cursor adapter shares the rewrite and has no installed-hook stage test.
- **Injected close request.** The desktop test calls
  `lifecycle::close_requested`, the adapter that `on_window_event` installs,
  with a counting prevention port, because Tauri's `CloseRequestApi` has no
  public constructor. No native close event is delivered. (Cycle
  `phase-4-closeout` replaced this adapter: R-015 item 2 destroys the
  window's WebView on close instead of preventing the close and hiding it.
  The test now closes the window through the registered `hide_dashboard`
  command and delivers the Destroyed event that Tauri's mock runtime does
  not emit; see DEC-004 below.)
- **Self-reported daemon identity is macOS-only.** In the same test, the step
  in which the daemon states its own PID and start time (the registered
  `meter_snapshot` and `arcctl meter snapshot --json`) is compiled on macOS
  only. On another Unix host the test shows the unchanged process identity,
  `daemon_health` and `arcctl status`.

### Desktop shell rows

**DEC-003** — public shared local daemon.

1. **HOST** — GUI and CLI use the shared Rust daemon.
   `close_request_hides_main_and_same_daemon_serves_bridge_and_cli`
   (`lifecycle.rs`): one private real daemon answers the registered
   `daemon_health` command and the built `arcctl status` from the same socket,
   and (macOS) names the same PID and start time to both; a job started with
   `arcctl exec` is read through the registered `job_by_id` as RUNNING, is
   first in `recent_jobs`, and reads COMPLETED with exit 17 after exactly one
   launch. `registered_app_reads_private_real_daemon` (same file) is the seam
   test for the registered application reading that daemon.
2. **EXTERNAL** — per-user installation and lifecycle on the required
   platforms. Not selected or claimed.

**DEC-004** — window close hides, daemon keeps running.

1. **HOST** — fixture window close hides without daemon exit. The same test
   (as updated by cycle `phase-4-closeout`, where R-015 item 2 makes close
   destroy the WebView instead of hiding it): after `open_dashboard`, the
   registered `hide_dashboard` command removes the `main` window; the shell
   records `show, unminimize, focus, hide`; the last window's exit request
   is prevented exactly once, with no exit, no quitting flag and no bridge
   shutdown; the window ledger reports zero open windows; the daemon's
   process identity is unchanged before and after, and at the end of the
   test, and a reopened window serves the registered commands again.
   `close_request_hides_existing_window` (same file) is the same close
   without a daemon.
2. **EXTERNAL** — installed macOS menu-bar and Windows tray behavior. Not
   selected or claimed.

**ADR-002** — Rust per-user daemon with a separate React/Tauri GUI.

1. **HOST** — separated Rust daemon and React/Tauri GUI. The same test: the
   daemon is its own `arc-daemon` process, reached by the desktop only through
   the registered bridge commands; hiding the GUI window changes neither the
   daemon's identity nor its answers to the CLI, and the CLI's job is visible
   to the GUI only through that daemon.
2. **EXTERNAL** — installed cross-platform lifecycle. Not selected or claimed.

**AT-GUI-01** — menu bar / tray.

1. **HOST** — closing the fixture window hides it and leaves the daemon
   running. `close_request_hides_main_and_same_daemon_serves_bridge_and_cli`,
   as under DEC-004 item 1 and DEC-003 item 1.
2. **EXTERNAL** — installed macOS menu-bar and Windows tray remain available
   after window close. Not selected or claimed.

**AT-GUI-04** — credits links.

1. **HOST** — About shows the specified icon-only links and Try OMA.
   `apps/desktop/tests/credits.test.ts`, test "exact SRS identity and three
   destinations use only the fixed native opener": GitHub and LinkedIn are
   links with an accessible name and one `aria-hidden` SVG each, equal to the
   glyph Phosphor's `GithubLogoIcon` and `LinkedinLogoIcon` render, with no
   visible text; the Try OMA call to action is present; the three clicks reach
   the opener with the three fixed destinations.
   `registered_opener_accepts_exactly_the_three_enum_destinations`
   (`registered_commands_support/input_validation.rs`): the registered
   `open_credit_link` command accepts exactly `github`, `linkedin` and `oma`
   with the three fixed official URLs, rejects five other values with
   `invalid_request`, and the opener plugin's own command is refused.
2. **EXTERNAL** — each link opens its official destination in the real default
   browser. Not selected or claimed; the opener port is a recording fake.

**DEC-022** — Credit/About.

1. **HOST** — specified About icons and CTA are displayed. The same
   `credits.test.ts` test.
2. **EXTERNAL** — actual browser opening of their official destinations. Not
   selected or claimed.

### Locality rows

Test names below are in `capture_integration::closing_locality`,
`closing_shell` or `closing_exec` as named in
[DET-005](#det-005--remote-ci-and-ssh-exclusion) and in the
[finite Phase 2 lists](#phase-0-locality-and-desktop-shell-finite-phase-2-lists).

**DEC-012** — the place where the computation runs decides, not the command.

1. **HOST** — the named local and remote endpoint controls in DET-005, set
   from the existing tests of that list:
   - remote, items 1 to 5:
     `closing_exec::installed_claude_hook_executes_same_remote_child_with_held_build_permit`,
     `closing_locality::proven_gh_remote_is_the_same_inspected_and_executed_child`,
     `closing_locality::proven_remote_cases_never_classify_local_on_either_route`,
     `closing_locality::gitlab_explicit_public_endpoint_and_unresolved_controls_on_both_routes`
     and
     `closing_locality::remote_docker_and_ssh_execute_while_local_build_permit_remains_held`;
   - unresolved, items 6, 7 and 11:
     `closing_locality::kubectl_without_placement_proof_stays_observed_without_starting_a_probe`,
     `closing_locality::ambiguous_and_local_controls_are_counted_separately`
     and
     `closing_locality::explicit_prod_context_takes_precedence_over_docker_host_on_both_routes`;
   - local, items 9, 13 and 14:
     `closing_locality::docker_local_listener_controls_use_both_production_routes_and_admission`
     (macOS-only; restated above for `LOCAL_CONTAINER`) and
     `closing_locality::integration::same_pc_runner_starts_a_recorded_locally_admitted_build_child`;
   - mixed, items 8 and 10:
     `closing_shell::actual::bash_and_zsh_execute_the_same_direct_pipeline_compound_and_mixed_commands`,
     `closing_shell::actual::makefile_selection_and_post_capture_changes_fail_closed_on_both_routes`
     and
     `closing_locality::pnpm_deploy_literal_build_and_remote_ci_is_mixed_on_both_routes`.
2. **EXTERNAL** — proven remote pod placement and Windows WSL placement
   (DET-005 items 12 and 15). Not selected or claimed.

**G-02** — only local execution is scheduled.

1. **HOST** — the named finite remote triggers bypass local admission: the
   five remote tests listed under DEC-012 item 1. They are the evidence
   already accepted for [SAFE-008](#safe-008--remote-work-is-not-forcibly-scheduled-locally)
   items 1 to 3 (no local queue entry or reservation), and two of them run
   while a separate local Build permit stays held (AT-TRF-02 and AT-TRF-04).
2. **EXTERNAL** — remaining placement-dependent scenarios. Not selected or
   claimed.
3. **HOST** — AT-TRF-03: `local_container_buildx_via_exec` and
   `local_container_buildx_via_hook_exec` (`local_container.rs`).
4. **HOST** — AT-TRF-12: `mixed_bun_stages_via_hook`
   (`closing_exec/stages.rs`) and `mixed_bun_stages_via_exec`
   (`closing_shell/stages.rs`).

This is the finite set the SRS names for the goal (AT-TRF-02, 03, 04 and 12).
It is not a measurement of every official remote trigger, and no live GitHub
dispatch ran.

**ADR-005** — the actual execution location decides the Traffic target.

1. **HOST** — named endpoint-based local, remote and UNKNOWN decisions: the
   remote, unresolved and local tests listed under DEC-012 item 1.
2. **EXTERNAL** — live pod and WSL placement. Not selected or claimed.
3. **HOST** — a local Docker engine is placed as Local Container:
   `local_container_docker_build_via_exec` and
   `local_container_docker_build_via_hook_exec`.
4. **HOST** — a local Buildx builder is placed as Local Container:
   `local_container_buildx_via_exec` and
   `local_container_buildx_via_hook_exec`.
5. **HOST** — stage-by-stage permits for the two named mixed compounds:
   `mixed_bun_stages_via_hook`, `mixed_make_stages_via_hook`,
   `mixed_bun_stages_via_exec` and `mixed_make_stages_via_exec`.

### What the Phase 2 tests show

The four container build tests each run one build on one route with an
isolated `DOCKER_CONFIG` and `BUILDX_CONFIG`: `arcctl classify` names
`LOCAL_CONTAINER`; while a separate `arcctl exec -- cargo build`, whose
`cargo` is an offline stub, holds the Build permit, the docker stub has zero
starts and the build has a QUEUED entry with no reservation; after the release the stub runs exactly once, the stored
location is `LOCAL_CONTAINER`, the one reservation has the same CPU and memory
amounts as the held build and is released, and the Docker socket has zero
connections. `local_container_other_endpoints_unchanged` keeps REMOTE_EXEC or
UNKNOWN on both routes with no admission for a remote context, a remote
builder, a mixed-node builder, a missing endpoint, and an engine and builder
that conflict. Selectors that conflict on the command line are UNKNOWN on
`arcctl exec`; the installed hook leaves that command alone and `hook-exec`
rejects it without starting a child.

The four stage tests each run one compound on one route: the Test stage is
recorded TEST/HOST_LOCAL and QUEUED with zero stub starts while separate TEST
and Build permits are held; after the TEST permit is released it starts
exactly once with an ACTIVE permit and ends COMPLETED/RELEASED; the gh stage
is recorded REMOTE_CI/REMOTE with no queue entry, reservation or schedule
while the Build permit is still ACTIVE; both stage records are read back in
order from the one request. The exit status, stdout, child stderr, arguments,
working directory, stdin and environment equal a native run.
`mixed_stages_run_once_without_a_daemon` (`closing_shell/stages.rs`) adds
that with no daemon each stage still runs exactly once.

**Queue notice.** A waiting stage or build writes one notice to its own
stderr, which on the hook route is the vendor shell's:
`QUEUED`, `Waiting to start.`, `Reference: <job id>`. The four stage tests
require the reference to be the waiting TEST stage's job id and exclude the
notice from the child-stream comparison; the four container build tests
require it to be the waiting build's id. The gh stage writes none. The
reference line was added to this admission route in this integration
(`crates/arc-cli/src/exec/governor/admission.rs`); the same route also serves
directly executed Cargo, Bun, Python and native-tool waits, whose notices now
carry it too.

**Desktop.** The desktop does not distinguish container builds. It accepts
the HOST_LOCAL projection of a local container build, a record that is
BUILD/HOST_LOCAL like any other local build and is shown as one, and it never
accepts `LOCAL_CONTAINER`: the TypeScript reader rejects a record that carries
it. The evidence is the chain of three tests named under
[DET-011](#det-011--local-dockerwsl-detection) item 6, joined by one
identical record; it is not one end-to-end test, and no test renders a
container build in the dashboard.

### Row outcomes

| Row | Status | Remaining item |
| --- | --- | --- |
| DEC-003 | Blocked | External per-user installation and lifecycle (item 2). |
| DEC-004 | Blocked | External installed menu-bar and tray behavior (item 2). |
| ADR-002 | Blocked | External installed cross-platform lifecycle (item 2). |
| AT-GUI-01 | Blocked | External installed menu-bar and tray (item 2). |
| AT-GUI-04 | Blocked | External real default-browser opening (item 2). |
| DEC-022 | Blocked | External real browser opening (item 2). |
| DEC-012 | Blocked | External remote pod and Windows WSL placement (item 2). |
| G-02 | Blocked | External placement-dependent scenarios (item 2). |
| ADR-005 | Blocked | External live pod and WSL placement (item 2). |
| AT-TRF-03 | Complete | None in the numbered HOST list. |
| AT-TRF-12 | Complete | None in the numbered HOST list. |
| DET-016 | Complete | None in the numbered HOST list. |
| DET-011 | Blocked | External Windows WSL placement (item 7). |

At the end of this cycle Phase 0 was 18 Complete, 1 Partial, 8 Pending and
13 Blocked of 40; R-018 was the remaining Partial row and was not selected.
Phase 2 was 4 Complete, 8 Partial, 30 Pending and 1 Blocked of 43. Phases 1,
3, 4 and 5 were unchanged: 13/46/12/0 of 71, 0/5/103/0 of 108, 0/15/29/0 of
44 and 0/1/9/0 of 10 in the same order. See
[traceability](traceability.md#phase-0-locality-and-desktop-integration-evidence).
The current counts are under
[Phase 1 entry: assessment](#phase-1-entry-assessment). These are row counts; no phase
is declared finished.

Not claimed by any row: a live Docker engine, a live GitHub dispatch, a live
vendor runtime, a native tray click, an installed menu bar, a real browser or
a screen check. No customer or revenue effect is claimed. No EXTERNAL item
was selected, run or claimed.

### Integration checks and boundary

This integration inspected Actor snapshot
`5faacb7876621e232ca75077c7bd3400111b2fdd`, tree
`0cf6af957ffe732899b86e067caa82f07ae142a0`, which contains the shared seam,
the three lane deliveries and the desktop reader vocabulary; the accepted
committed baseline is `aabf278d0d29f07fa9514d3ff8df4cb52742a7dc`, tree
`a2f228e88a90465c619430f7f27134547e358cad`. The integration edits are
uncommitted on that snapshot: the queue-notice reference and the test helpers
that read it, `docs/managed-exec.md`, the cycle contract, this document and
the traceability matrix. These are focused local checks using `oma-backend`,
not the runner's final verification. The independent QA report
(`.arc-verify/phase-0-locality-desktop/qa.md`) is written separately for its
own snapshot and is not cited here.

- Passed on the final source: `cargo fmt --all -- --check`; `cargo clippy
  --workspace --all-targets -- -D warnings`; `cargo test -p arc-daemon --test
  managed_exec`, 181 of 181 with none ignored; `cargo test -p arc-cli`, all 13
  targets (202 unit tests, `binary` 66, `governor` 34, `classification` 7);
  `cargo test -p arc-detector -p arc-ipc -p arc-storage`, every target; the
  `arc-daemon` unit tests (143, and 128 for each of the three fixture
  daemons) with `bounded`, `classification`, `db_worker_unit`, `governor`,
  `memory_pressure`, `resident`, `startup`, `traffic_bun_scripts`,
  `traffic_cli`, `traffic_python_tests`, `transport_unit`, `worker_runtime`
  and `legacy_preparation`; and the `arc-desktop` unit tests with
  `lifecycle` (10), `registered_commands` (31), `daemon_bridge` (14),
  `governor`, `job_meter_acceptance` (35), `memory_pressure`,
  `traffic_bun_scripts` and `traffic_python_tests`. No target reported a
  failed or ignored test.
- Passed: `bun test` on `apps/desktop/tests/credits.test.ts`,
  `apps/desktop/tests/traffic-scripts-contract.test.ts`,
  `scripts/requirements/traceability-parser.test.ts` and
  `scripts/requirements/traceability.test.ts`, 44 pass and 0 fail;
  `bun scripts/requirements/traceability.ts` reports the matrix valid with
  the counts above.
- No test failed in a combined run and passed alone in these checks, so there
  is no such result to record.
- Not run here, by assignment: the workspace test command, coverage, the
  architecture harness, any browser or screen check, and the SwiftPM-backed
  `traffic_native_tools` targets of `arc-daemon` and `arc-desktop`. The
  daemon target reads the queue notice only by checking that stderr contains
  `QUEUED` and `Waiting to start.`
  (`crates/arc-daemon/tests/traffic_native_tools/witnesses.rs`), which the
  added reference line still satisfies; that is a reading of the source, not
  an execution.
- **The 60-second rule is not met for `managed_exec`.** The binary took 112 s
  for its 163 tests before this mission, 134.79 s in the runner's check after
  the lanes and 137.02 s for 181 tests here. The mission's new test modules
  were not moved to their own target: they use the fixtures and helpers of
  their mod parents (`capture_integration.rs`, `closing_exec.rs`,
  `closing_shell.rs`, `closing_locality.rs`), so a second target would need
  those parents compiled into it, running their existing tests twice, or a
  refactor of the shared helpers. That is more than a manifest entry and
  mod-parent lines. No test was ignored or removed. No other binary run here
  exceeded 60 s; the longest were `traffic_cli` at 47.01 s and the desktop
  `daemon_bridge` at 40.91 s.

Gaps that the row statuses do not cover:

- No installed-hook stage test uses the Cursor adapter; it shares the rewrite
  with the Claude adapter.
- The hook rewrites the two compounds without checking the endpoint or the
  Makefile recipe; each stage is classified on its own when it runs. The
  hook-route case with an unproven remote endpoint is not exercised.
- With no daemon, the `arcctl exec` route writes one outage notice per stage
  and one for the request; the test asserts their presence, not their count.
- A shell alias or function named `bun`, `make`, `gh` or `docker` is bypassed
  by a stage or container rewrite, as documented in
  [managed execution](../managed-exec.md#bounded-hook-behavior).
- Job rows stored before this cycle keep HOST_LOCAL; there is no backfill, so
  the negotiated reader returns HOST_LOCAL for them.
- The desktop's Rust bridge forwards whatever the diagnostics decoder accepts.
  The daemon projects every diagnostics reply, so `LOCAL_CONTAINER` does not
  reach it today; if it did, only the TypeScript reader would reject it.
- The non-macOS configuration of the container test modules was not compiled
  on this host.

Unmet prerequisite: the working `av.yaml` returns `Operation not permitted`
from this workspace, so the runner configuration in effect, and whether any
container targets are configured and healthy, is not established here. This
document does not claim mission completion; the runner's four commands and
the final review decide that.

## Phase 1 entry: Traffic journey lists

These are the first Phase 1 closing lists. They fix the finite cases of three
acceptance rows before any lane starts; the interfaces, the lane test names
and the file ownership are in the
[cycle contract](../../.arc-verify/phase-1-entry/contract.md). Sources:
[fairness §9.6](ARC_SRS_2026-11-06.md#96-공정성-정책),
[nested jobs §9.7](ARC_SRS_2026-11-06.md#97-중첩-작업과-이중-permit-방지),
[hook timeout §9.8](ARC_SRS_2026-11-06.md#98-hook-timeout과-비동기-큐-문제) and
[traffic acceptance §21.2](ARC_SRS_2026-11-06.md#212-gherkin-기반-acceptance-tests--traffic),
SRS lines 2657-2665, 2667-2675 and 2687-2695.

The rules of the lists above apply. An item counts only when the path a
user's command takes (the installed hook, `hook-exec` or `arcctl exec`, then a
real daemon) produces the behaviour with offline stubs; an injected fact
proves the classifier only. As in [AT-TRF-02](#at-trf-02--agent-triggered-github-actions-bypass),
the installed hook fed a Claude Code PreToolUse payload derived from the
versioned vendor contract stands for the vendor, and the command the hook
returns is the one executed. The hook manages exactly the whole commands
`cargo test` and `bun run test` in addition to today's literals; a Test
command with an argument, such as `cargo test -p x`, is outside these lists
and keeps today's pass-through.

Every case below is HOST: the SRS text of these three tests forces no
EXTERNAL case. This section records obligations only. Each item is assessed
against its named passing test in
[Phase 1 entry: assessment](#phase-1-entry-assessment).

### AT-TRF-05 — nested execution without a second permit

Source: [AT-TRF-05](ARC_SRS_2026-11-06.md#at-trf-05-중첩-실행-이중-permit-방지),
§9.7 and §9.8. Root literal `bun run test`, whose package script is `vitest`,
an offline stub; nested literal `cargo test`. Lane test:
`at_trf_05_nested_hook_test_shares_the_root_test_permit`.

1. **HOST** — with a real daemon and TEST window 1, the agent command
   `bun run test` passes through the installed hook, the returned command is
   the one executed, and it holds exactly one TEST permit.
2. **HOST** — its `vitest` child calls the ARC hook again: it executes the
   command the installed hook returns for the nested literal `cargo test`.
3. **HOST** — that nested execution is recorded on the existing job lineage:
   the daemon attributes it to the root's permit from the job identity and
   process ancestry it verifies, not from an environment value alone (§9.7).
4. **HOST** — it requests no new permit and never waits on itself: TEST
   permit high-water is 1, no QUEUED notice is written, and the nested
   command runs exactly once.
5. **HOST** — the one permit is the root's: it is released only after the
   root exits (§9.7, the same permit).
6. **HOST** — for `bun run test` and for the nested `cargo test`, the hook
   only replaces the command and returns without waiting in a queue (§9.8):
   every other field of the tool input is unchanged, no approval decision is
   emitted, and the nested command's arguments, working directory,
   environment, streams and exit status are unchanged.

### AT-TRF-06 — fail-open

Source: [AT-TRF-06](ARC_SRS_2026-11-06.md#at-trf-06-fail-open) and §9.8.
Literal `cargo test`. Lane test:
`at_trf_06_installed_hook_cargo_test_fails_open_exactly_once`.

1. **HOST** — with no daemon reachable, a Claude Code PreToolUse payload for
   the literal `cargo test` passes through the installed hook, and the
   returned command is the one executed with an offline cargo stub.
2. **HOST** — the internal error is recorded: exactly one ARC notice,
   `TRACKING_UNAVAILABLE`, is written to the stderr of the executed command
   and nothing is added to its stdout (§9.8, the diagnostic channel).
3. **HOST** — the original command is not blocked: the stub runs exactly once
   with unchanged arguments, working directory, environment, streams and exit
   status.
4. **HOST** — no destructive GC runs: no Reaper or GC action is started,
   recorded or signalled.
5. **HOST** — a failure of the hook itself blocks nothing: when the hook
   cannot produce its rewrite it emits no decision and the vendor runs the
   literal `cargo test` unchanged.

### AT-TRF-08 — fairness between projects

Source: [AT-TRF-08](ARC_SRS_2026-11-06.md#at-trf-08-공정성) and §9.6. Lane
test: `at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`.

1. **HOST** — one coordinator holds both projects' requests in one queue:
   with built `arcctl exec`, a real daemon, offline stubs and Build window 1,
   while a separate Build permit is held, project A queues 100 Build requests
   and then project B queues 1, each enqueue confirmed from daemon state. The
   project of each job is recorded without user input, as an opaque key
   derived locally from the working directory without running a tool.
2. **HOST** — project B is not starved: as the slot frees one job at a time
   after the release, at most one project A job is granted between B's
   enqueue and B's grant. Every job runs exactly once or is cancelled with
   zero starts, and all permits are released.
3. **HOST** — the decision reason is recorded: project B's record carries the
   fairness reason, readable through SQLite and through `arcctl job
   diagnostics`.

The other §9.6 statements (interactive priority, fairness between vendors,
short-job preference with aging, bounded backfilling) are not cases of
AT-TRF-08; they belong to TRF-013 and its related rows, which this cycle did
not select. Two conditions hold for the items above and are checked by
existing tests rather than counted as cases: a request without a project key
is ordered exactly as today, and order within one project stays first in,
first out.

Not a case of any list above and not claimed: a live vendor session, and a
queued wait measured against a vendor's tool timeout (§9.8). In AT-TRF-05 the
nested command does not wait, and in AT-TRF-06 there is no daemon to queue on.

## Phase 1 entry: assessment

This cycle assessed eight Phase 0 rows of the
[inventories above](#remaining-phase-0-inventories) (NFR-001 to NFR-005,
R-004, DET-002 and NFR-022) and the three acceptance rows of the
[Traffic journey lists](#phase-1-entry-traffic-journey-lists) (AT-TRF-05,
AT-TRF-06 and AT-TRF-08), and wrote a closing list for every other Phase 1
row under [Remaining Phase 1 inventories](#remaining-phase-1-inventories).
The decisions, the fixed test names and the file ownership are in the
[cycle contract](../../.arc-verify/phase-1-entry/contract.md).

The tests named in the next two subsections are `arc-daemon` test targets.
Each starts built binaries (the real `arc-daemon`, built `arcctl`, the hook as
`arcctl hooks install` writes it) with a cleared environment, a temporary HOME
and explicit socket and database paths, and uses offline stubs for Cargo, Bun
and Vitest. The one exception is the R-004 test, which predates this cycle and
inherits the runner's environment with a real Cargo.

### Performance targets (NFR-001 to NFR-005)

Each target is asserted at the SRS number by one named test. The values below
were printed by one run of this integration: `cargo test -p arc-daemon --test
phase0_targets -- --nocapture` once, and the named `bounded` test once. They
are from one macOS host, fixture workload (Apple M1 Pro, 8 cores, Darwin
27.2.0 arm64, debug build). They are measurements of this run, not benchmarks
or field results.

| Row | Bound the test asserts | Measured in this run | Samples and window |
| --- | --- | --- | --- |
| NFR-001 | idle daemon CPU below 0.5% of one core | 0.021% (6.29 ms of CPU) | one 30.0 s window after a 3 s settle, holding 2 idle Meter ticks (15 s cadence) |
| NFR-002 | settled idle RSS below 50 MB | 8.04 MB maximum; lifetime peak 9.85 MB | 100 samples in a 10 s window after a 5 s settle |
| NFR-003 | P95(hook) minus P95(reference) at most 50 ms | hook P95 10.34 ms absolute, reference P95 7.96 ms, difference 2.39 ms | 300 hook, 300 reference and 300 bare-spawn runs, interleaved |
| NFR-004 | small IPC round trip P95 at most 20 ms | P95 0.080 ms (P50 0.066 ms, maximum 0.246 ms) | 10,000 exchanges after 200 warm-up |
| NFR-005 | classification P95 at most 50 ms | P95 0.094 ms (`job.classify`) and 0.124 ms (`job.classify.locality.v1`) | 1,000 round trips per request form after 200 warm-up, on one connection |

Tests: NFR-001 `phase0_targets::nfr_001_idle_daemon_cpu_below_half_percent_of_one_core`;
NFR-003 `phase0_targets::nfr_003_installed_hook_bypass_p95_overhead_within_50_ms`;
NFR-005 `phase0_targets::nfr_005_cached_ordinary_classification_p95_within_50_ms`;
NFR-002 and NFR-004 `bounded::native_probe_then_full_100000_attempt_workload`,
an existing test named as evidence, not duplicated.

- **NFR-001.** The numerator is the daemon's user plus system CPU time from
  the OS (`proc_pidinfo`, converted with the Mach timebase), so host load
  cannot inflate it. The test first checks the reader against a child that
  burns CPU: 293.19 ms from the counters against 293.20 ms from `wait4`, and
  it requires agreement within 10%. It also requires at least one Meter tick
  inside the window with the Meter in idle mode. The window is 30 s. The SRS
  says long-run average; no longer window was measured.
- **NFR-003.** The payload is the recorded Claude Code 2.1.327 PreToolUse
  event carrying `git status`, which the hook passes through. The reference is
  a no-op (`/usr/bin/true`) started through the same `/bin/sh -c` as the
  installed hook command, so the difference is what the hook adds to starting
  a process that way. The absolute hook P95 in this run, 10.34 ms, is below
  50 ms. Against a bare no-op spawn (P95 1.89 ms) the difference is 8.45 ms;
  that figure is printed, not asserted. The reference is fixed in contract
  D11; if the bare spawn were the intended reference, the asserted bound
  would lack the margin described below and the row would be Partial.
- **NFR-005.** The timed requests are classification round trips for the
  ordinary local command `cargo build` on one connection to the real daemon.
  Three untimed runs of built `arcctl classify --json "cargo build"` against
  the same daemon come first and prove the path.
- **Margins.** An elapsed-time bound is kept only at five times the worst
  value of five consecutive runs made while another test binary ran. Those
  runs are lane A's and were not repeated here: worst difference 5.4 ms for
  NFR-003 (9.3 times), worst P95 0.115 ms for NFR-004 (174 times) and
  0.304 ms for NFR-005 (164 times). In the same loaded runs lane A saw an
  absolute hook P95 of 34.3 ms and a bare-spawn difference of 27.2 ms: both
  below 50 ms, neither with a fivefold margin, and neither asserted. NFR-001
  and NFR-002 are not elapsed-time bounds.

**R-004.** Item 1, the macOS admission fallback, is
`traffic_cli::measurement::two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full`
(macOS-only): macOS gives no hard cap to enforce, and admission holds the
second real `cargo build` at zero launches, with a QUEUED entry, until the
first releases. Item 2, Windows and Linux capability and hard-limit
behaviour, is external and was not run.

**DET-002 and NFR-022.** Both rows hold external items only: PowerShell and
Windows cmd on a Windows host, and the installed daemon and tray after a real
login. They are Blocked on those items. Nothing was run for them and nothing
is claimed.

### Agent Test journey and project fairness

The installed hook, fed a Claude Code PreToolUse payload derived from the
recorded 2.1.327 event, stands for the vendor, and the command it returns is
the one executed. No live vendor session ran.

**AT-TRF-05**, items 1 to 6:
`agent_test_journey::at_trf_05_nested_hook_test_shares_the_root_test_permit`.
With a real daemon and the default TEST window of 1, `bun run test` goes
through the installed hook and is recorded TEST/`BUN_SCRIPT_TEST`, RUNNING,
with one ACTIVE permit (item 1). Its `vitest` stub passes a `cargo test` event
through the installed hook and executes what it returns (item 2). The nested
entry is TEST/`CARGO_TEST` with the root's job ID and no permit row, the
diagnostics read `reuse`/`existing_reservation`, and the nested tool's
environment carries no lineage value, so ancestry attributed it (item 3).
Held permits peak at 1, stderr equals the run without a hook (no QUEUED
notice) and the nested stub starts once (item 4). The permit is ACTIVE while
the root lives after the nested exit and RELEASED after the root exits
(item 5). Each hook reply changes only the command and carries no permission
decision; arguments, working directory, standard input, streams and exit
status equal the direct run (item 6).

**AT-TRF-06**, items 1 to 5:
`agent_test_journey::at_trf_06_installed_hook_cargo_test_fails_open_exactly_once`.
With the daemon stopped, the returned command for `cargo test` is executed
(item 1). Stderr is the three-line `TRACKING_UNAVAILABLE` notice followed by
the stub's bytes, and stdout is the stub's (item 2). The stub runs once with
the same arguments, working directory, standard input, environment and exit
status 17 as a direct run (item 3). No socket appears, the database files
and `runtime.json` are byte-identical afterwards, ARC leaves nothing in its
runtime directory and a bystander process of the same user stays alive
(item 4, shown by absence). A truncated event, an oversized event and a
removed hook executable each produce no decision, and the literal then runs
unchanged (item 5).

**AT-TRF-08**, items 1 to 3:
`project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`.
While a separate Build permit is held, project A queues 100 builds from two
of its directories and project B then queues one; each enqueue is confirmed
QUEUED from SQLite, and the stored keys are three 64-hex digests, one for all
of A (item 1). After the release at most one A build is granted before B; 97
queued A builds are cancelled with zero starts, the rest run once in queue
order, and all permits are released (item 2). B's record reads
`project_fair_turn` in SQLite, in `arcctl job diagnostics --json` as
`last_recorded_reason` beside the unchanged `admit`/`admitted` object, and in
the rendered `Last recorded decision:` line; the passed-over A build reads
`class_window` (item 3). The daemon reports zero connection, request and
database rejections.

Also passing and named, outside the item counts: `arc-cli`
`agent_hooks_test_literals::built_hook_rewrites_exactly_cargo_test_and_bun_run_test_for_both_vendors`,
`built_hook_keeps_the_existing_rewrites_beside_the_test_literals` and
`hook_exec_accepts_exactly_the_two_test_argv_forms`; `arc-storage`
`jobs::traffic::tests::project_key::null_project_keys_keep_sequence_order`
and `fair_head::a_keyless_entry_passes_nothing_and_is_passed_by_nothing` (a
request without a project key is ordered as before); `arc-ipc`
`traffic::fairness::tests::v1_projection_serializes_only_existing_vocabulary`.

### Row outcomes

| Row | Status | Remaining item |
| --- | --- | --- |
| NFR-001 | Complete | None in the numbered HOST list. |
| NFR-002 | Blocked | External result on each other required platform (item 2). |
| NFR-003 | Complete | None in the numbered HOST list, with the reference of contract D11. |
| NFR-004 | Complete | None in the numbered HOST list. |
| NFR-005 | Complete | None in the numbered HOST list. |
| R-004 | Blocked | External Windows and Linux capability and hard-limit behaviour (item 2). |
| DET-002 | Blocked | External PowerShell and Windows cmd cases (items 1 and 2); no HOST item. |
| NFR-022 | Blocked | External installed daemon and tray health after login (items 1 and 2); no HOST item. |
| AT-TRF-05 | Complete | None in the numbered HOST list. |
| AT-TRF-06 | Complete | None in the numbered HOST list. |
| AT-TRF-08 | Complete | None in the numbered HOST list. |

Phase 0 is now 22 Complete, 1 Partial, 0 Pending and 17 Blocked of 40; R-018 is the remaining Partial row and was not selected.
Phase 1 was then 19 Complete, 39 Partial, 12 Pending and 1 Blocked of 71. It was
13, 46, 12 and 0: the three acceptance rows above, TRF-001, TRF-006 and
AT-MTR-01 moved Partial → Complete and R-003 moved Partial → Blocked, each
for the reason given under
[Remaining Phase 1 inventories](#remaining-phase-1-inventories). Phases 2, 3,
4 and 5 are unchanged: 4/8/30/1 of 43, 0/5/103/0 of 108, 0/15/29/0 of 44 and
0/1/9/0 of 10 in the same order. See
[traceability](traceability.md#phase-1-entry-integration-evidence). These are
row counts; no phase is declared finished.

Not claimed by any row: a live vendor session, a queued wait measured against
a vendor's tool timeout, any EXTERNAL item, a real Bun, Vitest or Cargo
toolchain in the two journeys, or a long-run idle average. No customer or
revenue effect is claimed.

### Integration checks and boundary

This integration inspected Actor snapshot
`f23f16a46d40edb1a42e09738004e847c2439087`, tree
`03b3c4de923eab9bb86e8855c35d5980a6181c63`, which holds the contract seam and
the three lane deliveries; the accepted committed baseline is
`393f2a3f5fc9eec4a33c6ed1c6867dffa0a86a54`, tree
`f425c30b91ae9700a108b04b62dd5a1b7ed86c6b`. The integration edits are
uncommitted on that snapshot. These are focused local checks using
`oma-backend`, not the runner's final verification. The independent QA report
(`.arc-verify/phase-1-entry/qa.md`) is written separately for the snapshot it
reviewed and is not cited here.

- Passed on the final source: `cargo fmt --all -- --check`; `cargo clippy -p`
  with `--all-targets -- -D warnings` for each of the ten crates under
  `crates/`, and the same for the whole workspace; `cargo test -p` for
  `arc-ipc`, `arc-policy`, `arc-traffic`, `arc-storage`, `arc-detector`,
  `arc-cli` and `arc-daemon`, every target except the SwiftPM-backed
  `traffic_native_tools`: 78 test binaries, 2,294 tests, none failed and none
  ignored.
- One repair, in shared test support. Cause, reproduced: a failed test keeps
  its fixture directory `b<pid>-<n>` in the per-user runtime root (580 were
  present), and a later test process that reuses the pid fails with
  `AlreadyExists` when it creates the same name; this is the failure
  `registered_python_lifecycle_and_compatibility` showed once in the runner's
  earlier full run and not when run alone. Fix:
  `crates/arc-daemon/tests/support/native_root.rs` takes the next counter
  value when the name exists. Regression test:
  `traffic_python_tests::native_fixture_root_skips_a_leftover_directory_under_a_reused_pid`,
  which failed with that error before the fix. `startup.rs` builds its
  `d<pid>-<n>` directory the same way and was left unchanged: it removes the
  directory on failure too.
- No test failed in a crate run and passed alone in these checks.
- Wall time of the new test binaries in the `arc-daemon` crate run:
  `agent_test_journey` 4.21 s, `phase0_targets` 34.85 s (45.62 s in the
  separate `--nocapture` run) and `project_fairness` 9.71 s; `arc-cli`
  `agent_hooks_test_literals` 0.54 s. None exceeds 60 s. `managed_exec` took
  130.46 s for 181 tests, as before this cycle. The test binaries of the seven
  crates summed to 375 s, compilation excluded. The workspace run was not made
  here, so against the 900 s budget of
  `.arc-verify/test-performance/contract.md` this establishes only that 525 s
  remain for what was not measured: the `arc-core`, `arc-meter`,
  `arc-platform` and `arc-desktop` targets and the SwiftPM-backed targets.
- Desktop: every file under `apps/desktop` equals the base tree except one
  Rust test, `src-tauri/tests/memory_pressure/native_reserved.rs`, where the
  contract task added the new optional request field. No TypeScript, generated
  binding or wire fixture differs, and no Bun test file was added.
- `docs/managed-exec.md` said local commands enter a FIFO queue. It now states
  the order lane C delivered (first in, first out within a project, fair
  across projects within a class, arrival order without a key), the project
  key, the two files beside the socket and the poll cadence.
- Not run here, by assignment: the workspace test command, coverage, the
  architecture harness, any browser or screen check, the SwiftPM-backed
  targets and the `arc-desktop` tests. Tests of `arc-desktop` named in the
  Phase 1 lists were read, not run.

Gaps that the row statuses do not cover:

- `Sandbox::shell` runs commands through `/bin/sh`, which drops the injected
  interface inventory; the two journeys were not shown to read no network
  interface on that path.
- A script body of bare `vitest`, started from an interactive terminal,
  watches and holds its TEST permit until it exits. Under an agent's shell
  tool it runs once. Only the stub was exercised.
- A waiter behind the queue head learns that it became the head at its next
  poll, up to 2.56 s later. Under a memory hold every waiter keeps the 40 ms
  cadence, so the saturation repaired for the class-window wait can recur at
  depth; that case has no test.
- Fair turns count a project by its earliest queued entry of any class, and a
  directory outside any repository is its own project. Both are recorded as
  open questions in contract D1 and D5.
- The measurement record of the `bounded` test no longer carries the `rustc`,
  `cargo` and `local_head` host keys. Readers of those keys could not be
  searched for, because the code-search server was unavailable; the two
  evidence readers that were read do not use them.
- `managed_exec` still exceeds the 60-second rule, as recorded in the
  previous cycle.

Unmet prerequisite: the working `av.yaml` returns `Operation not permitted`
from this workspace, so the runner configuration in effect is not established
here. This document does not claim mission completion; the runner's four
commands and the final review decide that.

## Phase 1 resilience: assessment

This cycle closed ten rows of the
[Phase 1 inventories](#remaining-phase-1-inventories): TRF-009, AT-TRF-10 and
NFR-009 (Traffic resilience), MET-001, MET-006, MET-008, MET-024 and MET-025
(Meter readings), and AT-TRF-09 and ADR-014 (hook event identity). The
decisions, fixed test names and file ownership are in the
[cycle contract](../../.arc-verify/phase-1-resilience/contract.md). Each named
test is an `arc-daemon` target that starts built `arcctl` (or the hook as
`arcctl hooks install` writes it) and the real daemon with a cleared
environment, a temporary HOME and explicit paths, with offline Cargo stubs.

### Row outcomes

| Row | Before | Now | Test for the open item |
| --- | --- | --- | --- |
| TRF-009 | Partial | Complete | Item 4: `traffic_resilience::restart::trf_009_schema_migrating_restart_keeps_the_active_permit_and_running_job` |
| AT-TRF-10 | Partial | Complete | Item 3: `traffic_resilience::restart::at_trf_10_forced_daemon_kill_keeps_one_active_permit_and_one_start` |
| NFR-009 | Partial | Complete | Item 2: `traffic_resilience::faults::nfr_009_seeded_fault_interleavings_never_duplicate_or_lose_a_permit` |
| AT-TRF-09 | Partial | Complete | Item 1: `hook_event_identity::at_trf_09_redelivered_claude_event_creates_one_job_and_one_permit`, `hook_event_identity::at_trf_09_redelivered_cursor_event_creates_one_job_and_one_permit` |
| ADR-014 | Partial | Complete | Item 2: the AT-TRF-09 pair |
| MET-001 | Pending | Complete | Item 1: `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings` |
| MET-006 | Pending | Complete | Item 1: the same test |
| MET-008 | Pending | Complete | Item 1: the same test |
| MET-024 | Partial | Complete | Item 2: `meter_readings::met_daemon_cpu_seconds_and_peak_memory_agree_with_os_readings` |
| MET-025 | Partial | Complete | Item 2: the same test |
| MTR-001 | Partial | Partial | Item 2 now names the MET-001 test. Remaining: 3. |

Phase 1 is now 29 Complete, 32 Partial, 9 Pending and 1 Blocked of 71; it was
19, 39, 12 and 1. Phase 0 is unchanged at 22 Complete, 1 Partial, 0 Pending
and 17 Blocked of 40, and Phases 2 to 5 are unchanged. See
[traceability](traceability.md#phase-1-resilience-integration-evidence).
These are row counts; no phase is declared finished, and no customer,
retention or revenue effect is claimed.

### Meter tolerances and deviations

Actor-measured, 5 runs, one macOS arm64 host, debug build (8 logical CPUs,
16 GiB), while the `arc-storage` test binaries ran in a loop as load; the
worst deviation is over two such series. A tolerance is kept only at five
times the worst deviation or more. Every run prints each figure on stderr as
a `meter-readings-<value>` line. These are measurements of one host and a
fixture workload, not benchmarks.

| Value | Tolerance | Worst deviation | Observed range |
| --- | --- | --- | --- |
| `host.cpu.utilization` | 8 ticks per logical CPU | 0 ticks | 59.3% to 97.8% |
| `host.memory.available_bytes` | 64 MiB | 1,982,464 bytes | 2.95 to 3.24 GB |
| `host.swap.used_bytes` | 16 MiB | 0 bytes | 11.163 to 11.172 GB |
| `arc.daemon.cpu.core_seconds` | 10,000 ns | 0 ns | 0.054 to 0.070 core·s |
| `arc.daemon.memory.peak_bytes` | none: rss <= peak <= OS lifetime peak, non-decreasing | 0 bytes | 8.44 to 12.34 MB |

The CPU and core-seconds tolerances are rounding bounds, not empirical ones.
In the Actor's runs swap did not change inside a window, the reported peak
equalled RSS in every snapshot and the daemon sampled at 1 s under host
memory pressure. This integration's single run of the target (17.49 s, every
deviation 0) printed: CPU 99.91% over a 2,012 ms interval (window 99.68%),
available memory 3.32 and 3.41 GB inside OS readings of 3.16 to 3.50 GB, swap
10.44 to 10.45 GB with an 8 MiB step inside one window, daemon core-seconds
0.082 and 0.099 inside `proc_pidinfo` brackets, and a peak of 12,369,920
bytes, 2,195,456 above RSS in three snapshots and 32,768 below the OS
lifetime peak. One run; the tolerances rest on the Actor's five.

### Decisions and follow-ups

- **Follow-up 1, unrecorded attach: not a defect.** Rule: it is a defect if,
  with a healthy daemon and a child that exited normally, stderr shows
  `TRACKING_UNCERTAIN` or `arcctl job status <ID>` shows `outcome unknown`.
  `traffic_resilience::attach::short_lived_child_attach_is_reported_truthfully`
  runs eight normally exiting children (two held until the process table shows
  them gone, exit 0 and 17; four unheld; two queued behind a held permit): no
  `TRACKING_UNCERTAIN`, and status shows succeeded or failed with the right
  exit code. `child_pid` was recorded in all eight (printed, not asserted);
  the NULL seen in cycle 33 was not reproduced. `project_fairness.rs` now
  derives start order from `traffic_entries` grant times.
- **Follow-up 2, turn-lock bound.** A waiter waits at most 64 slices (2.56 s)
  for `.traffic-wait-turn`, then polls without it, so it polls at the latest
  about 5.1 s after its previous reply:
  arc-cli `exec::traffic::cadence::tests::held_turn_lock_cannot_stop_a_waiter`,
  with the injected sleep. No stderr text was added.
- **Named follow-up:** an `arcctl job diagnostics` line for duplicate
  deliveries (for example `Duplicate deliveries: 1 (ran without a permit)`).
  Today the count is in SQLite only (`HOOK_EVENT_DUPLICATE` audit rows).
- Other follow-ups: TRF-009 steps back one migration (8 to 7) with an active
  permit; the step to 6 runs only in the seam test with a finished job.
  Including `managed_exec/fault.rs` runs its three unit tests twice in a
  workspace run. `project_fairness.rs` is at 495 of 500 lines. The
  `meter_readings` OS readers use Mach calls and compile on macOS only. Copies
  of the hook compiled by path into other crates' tests use a stand-in digest
  that returns no key, so only `arcctl` and its own tests cover keyed
  rewrites. The NFR-009 monitor accepts a released permit granted again at a
  higher generation, as the product's permit upsert does; the per-job
  single-start check is the backstop.

### Untested EXTERNAL observations

- Whether the keyed command text, which differs per tool call, changes a
  vendor's approval prompts (for example an exact-match allow rule). The
  recorded Claude Code payload ran with `bypassPermissions`; no prompt was
  observed either way. Smallest later check: one live Claude Code session in
  default permission mode, `cargo build` twice with the hook at `f4dfeb2` and
  twice with the keyed hook, counting approval prompts per command.
- A live vendor redelivery of one PreToolUse event. The tests feed the
  recorded payloads to the installed hook twice.

### Integration checks

This integration inspected Actor snapshot
`a179faf55da63e5c831e98f2c3cdfc5790cf0ce1`, tree
`14194e44766c9c867f28a59e0631c3fabefade50`, which holds the contract seam and
the three lane deliveries; the accepted committed baseline is
`f4dfeb2e919077188fbddba6a7bc398c7b4f1876`, tree
`a53e9006690617c8b99cbd133cc3ef8261f6db15`. The integration edits are
documentation only and uncommitted on that snapshot. These are focused local
checks using `oma-backend`, not the runner's final verification; the
independent QA report is written separately and is not cited here.

- Passed on the merged tree: `cargo fmt --all -- --check`; `cargo clippy
  --workspace --all-targets -- -D warnings` (src-tauri included); `cargo test
  -p arc-cli -p arc-ipc -p arc-storage -p arc-meter -p arc-platform`, 40 test
  binaries, after the `arc-cli` `governor` target was re-run (below); and
  `cargo test -p arc-daemon` for its binaries and every test target except
  the SwiftPM-backed `traffic_native_tools`, 24 binaries and 1,427 tests. No
  test failed, none is ignored.
- `arc-cli --test governor` failed 9 tests in the first crate run with
  "missing `target/debug/arc-pressure-daemon-fixture`": that run started
  before any `arc-daemon` binary was built. After the `arc-daemon` run built
  it, the target passed 34 of 34. This is a build-order prerequisite of the
  separate per-crate run, not a product defect; a workspace run builds every
  binary first. No file was changed for it.
- Wall time of the new test binaries in the `arc-daemon` run:
  `traffic_resilience` 15.21 s, `meter_readings` 17.49 s and
  `hook_event_identity` 5.05 s; `project_fairness` 10.81 s. None exceeds
  60 s. `managed_exec` took 132.03 s for 181 tests, as before this cycle.
- The two traceability Bun files and `scripts/harness/traffic-targets.test.ts`
  pass (37 tests).
- No integration repair was needed. `docs/managed-exec.md` now states the
  redelivered-event behaviour, the duplicate's CPU, copied managed commands,
  survival of a daemon upgrade and forced kill, the turn-lock bound and the
  first-sample CPU reading.
- Not run here, by assignment: the workspace test command, coverage, the
  architecture harness, the SwiftPM-backed targets and any browser or screen
  check. The `av.yaml` of this workspace returns `Operation not permitted`,
  so the runner configuration in effect is not established here.

## Phase 1 meter and policy: assessment

This cycle closed 22 rows of the
[Phase 1 inventories](#remaining-phase-1-inventories) and moved MTR-003 to
Blocked, in three lanes: job process metering (MTR-002, MTR-003, MTR-009,
DET-012, MET-002, MET-003, MET-004, MET-005, MET-009 and MET-010), usage
summaries (MTR-004, MTR-008, MTR-018, MET-013, MET-015, MET-017 and MET-026)
and Traffic policy and retention (DEC-013, POL-001, TRF-015, POL-004, MTR-014
and NFR-023). The decisions, fixed test names and file ownership are in the
[cycle contract](../../.arc-verify/phase-1-meter-policy/contract.md); the
behaviour is described in [managed execution](../managed-exec.md). Each named
test is an `arc-daemon` target that starts built `arcctl` (or the hook as
`arcctl hooks install` writes it) and a real daemon with a cleared
environment, a temporary HOME and explicit paths, with offline stubs and, for
lane A, a compiled process-tree fixture. Correctness comes from daemon state,
never from elapsed time.

### Row outcomes

| Row | Before | Now | Test for the open item |
| --- | --- | --- | --- |
| MTR-002 | Partial | Complete | Item 2: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` |
| MTR-003 | Partial | Blocked | Item 2: the same test; only EXTERNAL item 3 remains |
| MTR-009 | Pending | Complete | Items 1 and 2: the same test |
| DET-012 | Partial | Complete | Item 2: the same test |
| MET-002 | Partial | Complete | Item 2: the same test |
| MET-003 | Partial | Complete | Item 2: the same test |
| MET-004 | Partial | Complete | Item 2: the same test |
| MET-005 | Pending | Complete | Item 1: the same test |
| MET-009 | Pending | Complete | Item 1: the same test |
| MET-010 | Pending | Complete | Item 1: the same test |
| MTR-004 | Partial | Complete | Items 1 and 2: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` |
| MTR-008 | Partial | Complete | Item 2: the same test |
| MTR-018 | Partial | Complete | Item 3: the same test |
| MET-013 | Partial | Complete | Item 2: the same test |
| MET-015 | Partial | Complete | Item 2: the same test |
| MET-026 | Pending | Complete | Item 1: the same test |
| MET-017 | Partial | Complete | Item 2: `usage_summary::met_017_snapshot_reports_traffic_queue_depth_while_build_permit_is_held` |
| DEC-013 | Partial | Complete | Item 4: `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit` |
| POL-001 | Partial | Complete | Item 2: the same test |
| TRF-015 | Partial | Complete | Item 3: `traffic_policy::trf_015_job_diagnostics_reads_every_decision_in_order_and_schedule`, with the DEC-013 test for the start-rate schedule |
| POL-004 | Partial | Complete | Item 3: `traffic_policy::pol_004_every_policy_change_writes_before_and_after_audit` |
| MTR-014 | Pending | Complete | Items 1 and 2: `traffic_policy::mtr_014_raw_samples_roll_up_then_delete_and_rows_stay_bounded` |
| NFR-023 | Pending | Complete | Item 1: the same test |

Completion counts per phase after this cycle: Phase 1 is 51 Complete, 16
Partial, 2 Pending and 2 Blocked of 71; it was 29, 32, 9 and 1. Phase 0 is
unchanged at 22 Complete, 1 Partial, 0 Pending and 17 Blocked of 40. Phase 2
is 4, 8, 30 and 1 of 43; Phase 3 0, 5, 103 and 0 of 108; Phase 4 0, 15, 29
and 0 of 44; Phase 5 0, 1, 9 and 0 of 10, all unchanged. See
[traceability](traceability.md#phase-1-meter-and-policy-integration-evidence).
These are row counts; no phase is declared finished, and no customer,
retention or revenue effect is claimed.

### Bases and boundaries

- Process-tree values are Estimated (attribution C) and are reported beside
  the waited rusage, never in place of it. A descendant that starts and exits
  between two Meter passes is not seen, so sampled reports stay `partial` with
  `unobserved_descendants`. The tree is macOS only (MTR-003 item 3).
- The recycled-identity control writes `job_lifecycle.child_start_token`
  directly while its job runs; that is the fixture's injection point for a
  reused PID. The outside control is a real process in no job's tree.
- `job.duration_ms` and CPU in usage summaries come from the job Meter report,
  which the wrapper sends best effort within 500 ms. The MTR-004 test compares
  every recorded report and requires at least one; a missing one reads `null`
  with `no_recorded_report`. One early lane run lost one report; the cause was
  not identified.
- `arc.hook.overhead_ms` is the hook process's own time, not the NFR-003
  end-to-end figure. No live vendor session ran; the hook received recorded
  Claude Code and Cursor payloads.
- The start-rate default (120 per minute, burst 120) is conservative relative
  to the class window of one: it never adds concurrency. No learned value
  exists at this snapshot. Class windows, per-class estimates and the memory
  budget have no setting; the CPU budget and start-rate settings change only
  at daemon startup, the switches at run time, and every one of those changes
  is audited.
- Rollup is exercised with seeded batches across daemon restarts, not a
  long-run soak. An hour or day bucket that spans two rollup passes counts a
  job once per pass.

### Integration checks

The accepted committed baseline is
`9e293033803e9bf2763dd17fec337315c8bedc5b`, tree
`3b79428fbad10bcb6c1da4113e3b0f3989d32c82`. This integration first inspected
snapshot `08584cd0f1fc00925dd45ce3c36ab8bdf20bda40`, tree
`091e7058a3f61ded6350ccc04e48b6ffe72c7807`, which holds the contract seam and
the three lane deliveries, and was updated on snapshot
`4e2cacfc726cb290bdbfe1ec1eaf980d432aa590`, tree
`cc901c2f098bc7387edfa30b825b9917f17a4eff`, and last on snapshot
`fd3f049e642bca2089ea7c502230cf0e4eb497b0`, tree
`7a7e3e009e9f2df8b8c60e29423cb10b06ecd59b`; its edits are uncommitted on that
snapshot. These
are focused local checks using `oma-backend`, `oma-debug` and `oma-docs`, not
the runner's final verification; the independent QA report is written
separately and is not cited here.

- Passed on the merged tree: `cargo fmt --all -- --check`; `cargo clippy
  --workspace --all-targets -- -D warnings`; `cargo test -p arc-cli -p arc-ipc
  -p arc-meter -p arc-platform -p arc-policy -p arc-storage -p arc-traffic`;
  `cargo test -p arc-daemon` for its binaries and every target except the
  SwiftPM-backed `traffic_native_tools`; and `cargo test -p arc-desktop` for
  every target except its `traffic_native_tools`. No test is ignored.
- Repair: `hook_event_identity::at_trf_09_redelivered_claude_event_creates_one_job_and_one_permit`
  failed once in the `arc-daemon` crate run because it compared the two
  returned commands byte for byte and their measured `--arc-hook-overhead-ms`
  differed (0 and 1 ms). It now compares the event keys and the commands
  without the overhead value; the target then passed 7 of 7 in six
  consecutive runs.
- QA repair (lane A test): the process-tree fixture's grandchild now reads
  its 4 MiB output back uncached and touches its 48 MiB on every pass, and
  `mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`
  asserts a grandchild RSS reading and the peak of at least the 48 MiB held
  and read bytes of at least the 4 MiB read back, so a reader stuck at zero
  fails. That test passed in the runner's full `cargo test --workspace
  --no-fail-fast` run of 2026-11-22T11:43Z, but that integration check failed
  its final gates (duration, traceability, coverage, harness): the full run
  failed two fixture tests that then passed alone, and both coverage
  collections stopped at a failing target, so every crate's coverage was
  unavailable. The repairs follow; a later runner check decides the gates.
- Repair (fixture cleanup, `arc-cli --test governor`):
  `owned_tree_initial_capture_failure_cleans_a_separately_grouped_descendant`
  and `owned_tree_unwind_during_initial_capture_still_cleans_the_descendant`
  failed with "fixture identity unavailable" (full run; alone, attempt 1;
  coverage collection 2). Cause: cleanup stopped the fixture's forked child
  while it exec'd the registration helper; macOS accepts that stop for the
  old PID generation and drops it once the exec completes (82 of 100
  reproductions), so the freeze loop spun until the helper's own 30 s
  timeout. The helper's exit then showed Darwin's live-to-zombie window,
  which `process_identity::probe` reports as indeterminate. The fixture now
  re-stops the same kernel process at its new generation and re-observes an
  indeterminate probe while the PID still exists. No product code changed.
  A new deterministic regression test,
  `owned_tree_restops_a_process_whose_stop_was_lost_to_an_exec`, was added.
  The two tests passed 150 of 150 consecutive loops beside six CPU-bound
  processes (before: 1 failure in 40 to 70 loops), and the target passed 35
  of 35.
- Repair (test reads): `arc-platform` `process_tree::tests::ppid_descendants_are_read_with_their_identity_and_usage`
  (full run fail, alone pass) read the tree while its child had just exec'd,
  when the kernel truthfully reports 0 resident bytes (8% of early reads); it
  now waits for both processes to be resident in the read it asserts on.
  It then passed 100 of 100 runs under the same load. `traffic_resilience`
  `attach::short_lived_child_attach_is_reported_truthfully` (scoped check
  11:27Z, failed in the full run and passed alone) saw `Indeterminate` in the
  same exit window; it now waits for the probe to settle before asserting
  `VerifiedMatch`. The target then passed 8 of 8 three times.
- Repair (fail-fast witness): `arc-daemon --test traffic_native_tools`
  failed in two consecutive checks and passed alone each time: coverage
  collection 1 (12:04Z, test output removed with the run directory) and
  `cmake_ordered_pairs` in the full run of 12:59Z, panicking at
  `traffic_native_tools/witnesses.rs:138`. In the kept fixture
  (`ctest_then_cargo-test`) the first project's ctest held its Test permit,
  and the second project's `cargo test` wrapper printed `TRACKING_UNCERTAIN`
  and launched instead of queueing. Its enqueue was not confirmed within
  the wrapper's 1800 ms preparation budget, so it started untracked as
  designed (fail-open), and the witness waited its full 60 s for a QUEUED
  state that could no longer arrive. This mission's daemon work is not the
  cause. With temporary timing instrumentation, under eight CPU-bound
  processes and a write-and-sync loop, the largest lane A sample
  transaction took 3.8 ms and the largest writer operation of any kind took
  15 ms. The wrapper still had at least 1,476 ms of its budget left when
  admission returned, and 10 loaded runs reproduced no fail-open. The two
  earlier full runs with every lane's code took 137 s and 149 s for this
  binary. In the 12:59Z run every binary was slower (1,373.8 s inside test
  binaries, against 899.5 s at 11:43Z), and the failing case's own
  admission observation recorded memory pressure `warning` with about
  12 GB of swap in use. That fits a host stall of more than about 1.5 s.
  The fix is test-only: the queued witness now fails as soon as the second
  wrapper prints `TRACKING_UNCERTAIN` or records a launch, naming the case,
  so one stall costs seconds rather than the 60 s watchdog. The QUEUED
  assertion is unchanged, and no product code changed. The same run's
  `traffic_resilience` `attach::short_lived_child_attach_is_reported_truthfully`
  failure ("process identity unavailable" at `attach.rs:94`) was the capture
  itself landing in the same Darwin exit window; the test now retries the
  capture of the unreaped child, whose PID cannot be reused. Under the same
  load, after the fix, the attach test passed 3 of 3 and
  `cmake_ordered_pairs` 3 of 3, and `traffic_resilience` passed 8 of 8 alone.
- Repair (pipe-free children): `traffic_native_tools` failed a third
  consecutive check at 14:11Z, again passing alone. There
  `suite::go::owned::tests::go_owned_child_counts_are_isolated_between_parallel_cases`
  waited its full 60 s watchdog ("first case never reaped its child") and
  pushed the workspace run to 1,205.8 s against the 1,200 s limit. Cause: its
  two cases each started `/bin/cat` children that exit only at EOF on piped
  stdin, and case 1 is released only after case 0 is reaped. On macOS std
  creates a pipe with `pipe()` and sets close-on-exec afterwards, so a fork in
  that window (the cases spawn concurrently, through `pre_exec`) can leave
  case 0's stdin write end open in case 1's `cat`, which then waits for its
  own release: a deadlock that only the watchdog breaks. The children are now
  `/usr/bin/true` with null stdin, stdout and stderr, so no case's reaping
  depends on a pipe another process may hold. The started and cleaned count
  assertions, both release steps and the 60 s watchdogs are unchanged; no
  product code changed. Audit of the target's other piped-stdin waits
  (`direct`, the Go parity runs, the root `sh` fixtures that read one line):
  each is closed by its own writer and none is gated on another case's
  release, so a leaked descriptor can delay them only until that holder
  exits. This repair compiles and is clippy-clean; it was not run here, and
  the runner's check decides it.
- Added check: `db_worker::resource_samples::tests::written_samples_roll_up_to_their_growth_then_are_deleted`
  rolls rows written by lane A's sample writer up through lane C's rollup and
  checks the CPU, write and peak sums, confirming both lanes use the same
  cumulative encoding.
- `arc-cli --test governor` failed 9 tests in the first crate run with
  "missing `target/debug/arc-pressure-daemon-fixture`", a build-order
  prerequisite of the separate per-crate run; once the `arc-daemon` run built
  it, the target passed 34 of 34. No file changed for it.
- Wall time of the new test binaries: `job_process_meter` 5.80 s,
  `usage_summary` 3.23 s and `traffic_policy` 21.70 s; `hook_event_identity`
  5.93 s. None exceeds 60 s.
- The traceability checker reports the matrix valid with the counts above.
- Not run here, by assignment: the workspace test command, coverage, the
  architecture harness, the SwiftPM-backed targets, the desktop Bun checks and
  any browser or screen check.

## Phase 1 hook, disk and writer integration

The accepted baseline is commit `257e4ad1c05956727900296ecae87df693b41842`
(tree `e68c481795bb551c20703dfb309ac3274e4aae45`). This integration inspected
snapshot commit `45dbbec198be1ac5cc817d1c8661a5a0498f5cd0` (tree
`6d75d8008cfa68e60c3baec6d848a008ff448e20`), which contains the lane overlay;
the integration migration, tests and record edits are worktree changes on that
snapshot. The lane overlay is not claimed as part of the accepted baseline.

AT-TRF-01: Complete; item 2: agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot

MTR-001: Complete; item 3: meter_readings::mtr_001_disk_pressure_during_real_write_workload

R-014: Complete; item 2: traffic_policy::r_014_slow_consumer_coalesces_latest_and_retains_audit; item 3: traffic_policy::r_014_scheduled_rollups_progress_during_sustained_load

The installed-hook fixture executes both arrival orders against one real daemon,
with offline children. It does not establish a live trusted vendor session. The
disk fixture observed advancing writes across samples and independently
bracketed the sampled root filesystem: the two APFS volumes shared a container.
The later retry reported Normal at 84,787,200,000 available of 494,384,795,648
bytes, with zero observed statfs deviation. The coalescing test observed three
new samples and retained four distinct policy audits; the sustained-load test
rolled 42,000 rows in three passes while admitted requests stayed continuously
outstanding, checked bucket sums and audit retention, and observed client
progress in aggregate. The load test permits `Busy` responses and does not
establish progress by every individual client.

The focused tests passed after additive migration 0012 registered the partial
sweep table and successor index without replacing prior objects or pending data.
The upgrade regression checks both absent and existing objects, retained RSS,
repeated rollup and unchanged migration history. ADR-003 remains Partial for its
separate all-event audit item 2. These local checks and earlier lane receipts do
not establish the current snapshot's runner-owned workspace, Bun, coverage,
traceability, architecture or prewarmed-duration gates. Independent QA is a
separate concurrent delivery. Phase 1 is 64 Complete, 5 Partial, 0 Pending and
2 Blocked of 71.

### Verification retry: CMake queue notice

The later runner verification reported `registered_cmake_ordered_pairs` failing
in two workspace runs at its queue-wait loop. A retained fixture from one
failure records the second CTest job as `QUEUED`, the first permit as active,
and an empty second-job stderr file. The supplied failure output does not show
why that notice was absent. The same registered test passed alone in 8.95 s
before the repair and in 7.44 s afterward with the updated CLI, an isolated
temporary HOME, explicit paths and offline CMake/Cargo fixtures.

The governed admission path discarded a confirmed non-write from its notice
helper and never retried it. It now uses the existing bounded retry policy:
retry a confirmed non-write while still queued, but never retry a completed or
uncertain write. When its marker is available, the helper records write intent
before touching stderr, so a reaped helper that never reached the write can be
distinguished from a partial or otherwise uncertain write. The queue and permit
assertions were retained.
The exact cause of the runner's absent notice is not established by the
retained fixture, so a new runner check remains necessary.

Focused retry checks:

- `cargo test --offline -p arc-cli --bin arcctl exec::governor::admission::tests::governed_queue_notice_retries_only_a_confirmed_non_write -- --exact` — one passed; the new test failed before the repair with one attempt instead of two.
- `cargo test --offline -p arc-cli --bin arcctl exec::preparation::tests::` — ten passed, including synchronized helper termination before and after write intent, exact stderr bytes and closed-stderr handling.
- `cargo test --offline -p arc-daemon --test agent_test_journey at_trf_01_codex_claude_installed_hooks_share_one_build_slot -- --exact` — one passed against the updated CLI.
- `cargo test --offline -p arc-daemon --test meter_readings mtr_001_disk_pressure_during_real_write_workload -- --exact` — one passed; writes advanced across samples 4 and 6 and the observed judgment was Normal.
- `cargo test --offline -p arc-daemon --test traffic_policy r_014_ -- --nocapture` — three passed, including both R-014 tests; the sustained run rolled all 42,000 rows in three continuously loaded passes.
- `cargo test --offline -p arc-storage --lib rollup_sweeps_upgrade_handles_absent_and_existing_objects_without_losing_pending_data` — one passed; `cargo test --offline -p arc-storage --lib rollup::tests::` — nine passed.
- `cargo test --offline -p arc-cli --test binary arcctl_binary_is_built_next_to_the_test_harness -- --exact` — one passed and provisioned the updated CLI. Scoped Clippy and rustfmt passed. A separate invocation using the short test name with `--exact` matched zero tests and is not evidence.

The later integration runner passed the four named tests and the workspace run
in 969.548 s, below the 1,200 s limit. It also passed the specified Bun tests,
traceability and architecture checks; coverage exceeded 80% in each of the
eleven reported crates. Subsequent framework verification recorded passing
formatting, Clippy, workspace and Bun commands. That verification recorded one
earlier `registered_go_execution_semantics` failure (`NOT_STARTED`) followed by
a pass on the unchanged inputs, and classified it as nondeterministic under the
mission policy. The independent QA report remains frozen for its earlier
snapshot; the [ownership contract](../../.arc-verify/phase-1-hook-disk-writer/contract.md#correction-to-the-frozen-qa-snapshot)
records a correction to its load-test description. Independent acceptance of
the combined evidence must be recorded against the reviewed snapshot and both
artifact hashes. These later record edits still need the runner's delivery check.

The later framework verification failed its workspace test command twice;
its reported failures included
`native_process_attribution_separates_proven_estimated_and_unattributed` and
`registered_go_ordered_pairs`. Formatting, Clippy and the specified Bun command
passed in that verification. The earlier 969.548-second pass is historical
evidence, not a passing receipt for this repair.

The retained attribution fixture shows a counted Claude descendant without its
first self-observer record: the scanner had read the child before the observer
connected. An opt-in, owner-scoped fixture barrier now holds further real scans
after the initial baseline until newly started fixture observers connect. The
test checks that the baseline frontier did not advance before release and
retains the original first-sighting and CPU assertions. Queue
notices now retry up to eight confirmed non-writes with bounded backoff, while
completed or uncertain writes are never retried. Six focused notice tests
passed. The retained Go fixture shows a queued second job and an empty stderr,
but does not establish why that particular notice was absent. A Go-only rerun
also exposed `mise` Rust shims trying a denied installation; the fixture now
selects rustc, rustdoc and cargo-clippy from its provisioned Cargo toolchain
while keeping the native observer first on PATH. The focused
`arc-desktop --test traffic_native_tools registered_go_ordered_pairs` rerun
passed with those settings and the existing shell PATH, and the provisioned
test binary passed again from a cleared environment with a temporary HOME and
forwarded `LLVM_PROFILE_FILE` when present. The runner must verify the final
repaired tree before mission completion is claimed.

On the repair input, the installed Claude/Codex hook journey and both R-014
tests passed again; the sustained-load run rolled all 42,000 rows over three
continuously loaded passes. The real-write disk test also passed: available
space was 77,414,400,000 of 494,384,795,648 bytes, its native comparison
deviation was zero, and the observed judgment was Normal.

Focused repair checks also passed:

- `cargo test --offline -p arc-daemon --test process_attribution native_process_attribution_separates_proven_estimated_and_unattributed -- --exact --nocapture` — one test after moving the barrier helper.
- `cargo test --offline -p arc-cli --bin arcctl exec::traffic::admission_tests:: -- --nocapture` — six tests, including repeated confirmed failures and the uncertain-write control.
- `cargo test --offline -p arc-desktop --test traffic_native_tools registered_go_ordered_pairs -- --exact` — one test after selecting the provisioned toolchain.
- `cargo test --offline -p arc-storage --lib rollup -- --nocapture` — ten tests, including upgrades with absent and already-existing sweep objects and retained pending data.
- Scoped Clippy with `-D warnings` passed for the `arcctl` binary, the `arc-daemon` binary and process-attribution test, and the desktop native-tools test target.

A direct count of the primary Phase 1 tables found 71 distinct rows: 64
Complete, five Partial, zero Pending and two Blocked. ADR-003 remains Partial.

Integration checks used `CARGO_NET_OFFLINE=true` and `AV_WORKSPACE_SCRATCH=target/debug/incremental`:

- `cargo test -p arc-daemon --test agent_test_journey at_trf_01_codex_claude_installed_hooks_share_one_build_slot -- --exact --nocapture` — passed, one test.
- `cargo test -p arc-daemon --test meter_readings mtr_001_disk_pressure_during_real_write_workload -- --exact --nocapture` — passed, one test.
- `cargo test -p arc-daemon --test traffic_policy r_014_ -- --nocapture` — passed, three tests including both R-014 items.
- `cargo test -p arc-daemon --test traffic_resilience schema_twelve_step_back_preserves_jobs_and_upgrades_again -- --nocapture` — passed, one test without the older nested-build fixture.
- `cargo test -p arc-storage --tests` — passed, including 185 library tests and the migration, rollup and retention fixtures. Two preceding attempts exposed outdated table inventories in `managed_exec_migration` and `nfr010`; both expectations were corrected and the full scoped retry passed.
- `cargo test -p arc-daemon --bin arc-daemon db_worker::tests:: -- --nocapture` — passed, 15 tests; the separate `detects_an_idle_gap_even_when_both_snapshots_are_busy` tracker regression also passed.
- `cargo test -p arc-cli --test binary shared_hook_dispatch_and_exec_preserve_literal_child_behavior -- --exact` and `cargo test -p arc-cli --bin arcctl codex_vocabulary_is_gated_for_older_peers -- --nocapture` — passed, one test each. An earlier `cargo test -p arc-cli --test binary codex` matched zero tests and is not execution evidence.
- Scoped Clippy passed for `arc-storage --tests` and for the affected `arc-daemon` binary and test targets with `-D warnings`; scoped rustfmt and `git diff --check` passed. A direct count of the matrix found 316 unique primary rows and the Phase 1 counts above.

The corrected tracked ownership contract is below 8,000 bytes. A comparison of the
86 lane-overlay paths against its scopes found exactly one owner for every path:
66 Lane A, four Lane B and 16 Lane C. The comparison is against the accepted
baseline and this task's initial snapshot, not the later integration edits.
Skills used: `oma-backend`, `oma-db`, `oma-debug` and OpenAI Docs (the [official hook reference](https://learn.chatgpt.com/docs/hooks)).

The current integration attempt repeated the ownership comparison against the
86 paths in QA snapshot `63e554fd39de354b149078cb36d42fd4a22d1051` with the
same result. The provisioned storage test binary from the runner workspace
passed the migration upgrade regression and nine rollup tests with a cleared
environment and temporary HOME. The earlier runner receipt records all four
named production-path tests passing in a 914.256-second workspace run. Its
first coverage collection failed in the desktop native-tools target; the
subsequent collection passed all eleven crate floors. The later framework
verification recorded an earlier attribution-test failure followed by a pass
on unchanged inputs. These receipts predate this attempt's record edits.

A separate read-only reviewer accepted the frozen QA report and its correction
for that snapshot. The concurrent mission QA task must record its own decision;
the read-only review alone does not establish an entry in the mission review.

Integration-owned changed paths (relative to the snapshot above):

- `.arc-verify/phase-1-hook-disk-writer/contract.md`
- `crates/arc-cli/src/exec/governor.rs`
- `crates/arc-cli/src/exec/governor/admission.rs`
- `crates/arc-cli/src/exec/governor/admission/tests.rs`
- `crates/arc-cli/src/exec/preparation.rs`
- `crates/arc-cli/src/exec/preparation/notice_marker.rs`
- `crates/arc-cli/src/exec/preparation/tests.rs`
- `crates/arc-cli/src/exec/traffic.rs`
- `crates/arc-cli/src/exec/traffic/notice.rs`
- `crates/arc-daemon/src/database_failure_tests.rs`
- `crates/arc-daemon/src/db_worker/tests.rs`
- `crates/arc-daemon/src/server_tests.rs`
- `crates/arc-daemon/tests/classification.rs`
- `crates/arc-daemon/tests/resident/lifecycle.rs`
- `crates/arc-daemon/tests/resident/schema.rs`
- `crates/arc-daemon/tests/startup.rs`
- `crates/arc-daemon/tests/support/measurements.rs`
- `crates/arc-daemon/tests/support/runtime.rs`
- `crates/arc-daemon/tests/traffic_resilience/schema_step_back.rs`
- `crates/arc-storage/migrations/0012_rollup_sweeps.sql`
- `crates/arc-storage/src/job_meter/tests/migration.rs`
- `crates/arc-storage/src/jobs/tests/migration.rs`
- `crates/arc-storage/src/jobs/traffic/tests/event_key.rs`
- `crates/arc-storage/src/jobs/traffic/tests/project_key.rs`
- `crates/arc-storage/src/migration.rs`
- `crates/arc-storage/src/migration/tests.rs`
- `crates/arc-storage/src/migration/tests/acceptance.rs`
- `crates/arc-storage/src/migration/tests/rollup_sweeps.rs`
- `crates/arc-storage/src/rollup.rs`
- `crates/arc-storage/tests/governor_migration.rs`
- `crates/arc-storage/tests/job_meter_native_retention.rs`
- `crates/arc-storage/tests/managed_exec_migration.rs`
- `crates/arc-storage/tests/memory_pressure.rs`
- `crates/arc-storage/tests/nfr010.rs`
- `docs/managed-exec.md`
- `docs/requirements/closing.md`
- `docs/requirements/traceability.md`

## Phase 1 fairness and savings integration assessment

## Cycle-38 recovery, current check

The accepted baseline is commit `d81a1b7c387d932a4910efecc5dd547b536ceb83`,
tree `82f6f2c25121bd1db438542aa8537d7d4b84d793`. The present recovery inspects
Actor snapshot commit `810d4c6e201201fe23f51f45f95869877fb51865`, tree
`54f212eea5811e030462ee9e117b2347b9ce0ee2`; its delivery and record edits
are uncommitted on that snapshot. An earlier recovery inspected snapshot
`dd245c93a613fad372d8bccfbe08b77d1f7a46b3`, tree
`19c7e8d4446e9b57dc0368c5bc980483a2d24d90`; the preceding lock-failure
attempt inspected `eec9b18ed8591f61b874d03ce9ab62659288f527`, tree
`ee551c6ed447947b177029b59fdb8d2518be0e47`. These snapshot overlays are not
part of the accepted baseline. The independent QA report remains scoped to
its earlier snapshot.

The cycle-38 operator ruling retains the enqueue-time vendor bound except
when an unattributed same-project FIFO barrier and an intervening project turn
require another earlier-vendor grant. The mixed queue test asserts the order
`[0, 2, 1, 3]` and counts both Cursor grants. The direct 100-to-one tests and
the separate unknown-barrier enqueue-count test remain in place. The ruling
also removes the nine named kernel-race and orphan-cleanup controls from the
DEC-010 scope. Their underlying launch, signal and orphan-ownership issues
are not claimed fixed. The retained orphan fixture's foreign-child guard was
kept; pre-cancellation orphan identity assertions no longer apply to the two
removed orphan fixtures. Best-effort supervision, watchdogs and the remaining
controls are retained.

The supported runner's post-ruling workspace run on input digest
`0e4f5deae45cff514e5a981d9df1dc3d92e3ce84b47ea39bbb16dba1531aa85f`
passed the six named item tests:

- `project_fairness::phase1_fairness::trf_013_item_2_vendor_bound`,
  `trf_013_item_3_verified_foreground`, `trf_013_item_4_aging`, and
  `trf_013_item_5_backfill`; all 16 project-fairness tests passed in 38.33 s,
  including the mixed-attribution and unknown-signal controls.
- `usage_summary::phase1_vendor_resources::dec_010_item_2_vendor_cost` and
  `managed_exec::phase1_savings::usage_summary::phase1_savings::dec_010_item_3_estimate`.
  The registered vendor and savings daemon-bridge tests passed, as did the
  dashboard cases for a negative Estimated comparison, separate Measured
  reclaim, missing baseline and old peer. All three native-attribution tests,
  including `native_process_attribution_separates_proven_estimated_and_unattributed`,
  passed in 49.23 s.

The same full Rust run exited 101 after 976.001 s: `go_execution_semantics`
failed with empty observed stdout, then the `traffic_native_tools` target
passed all 128 tests in isolation. The full Bun run exited 1 with 385 passes
and one failure: the harness-equivalence fixture could not open its temporary
`oracle.stdout.txt` (ENOENT). Its two-test file passed in isolation. Those
isolated passes do not make either full run clean. The subsequent harness
rejected the coverage receipt with `MANAGED_EXEC_EVIDENCE: test harness missing
successful summary` because nested libtest output was interleaved in its
parent's output. These failures and the rejected receipt are historical;
the later runner check is recorded below.

The preceding recovery redirected stdout from both nested libtest spawn paths to null,
while preserving inherited stderr, exit assertions, cleanup, watchdogs and
`LLVM_PROFILE_FILE` forwarding. Before the change, the focused selection
passed seven tests but printed nested headers and summaries. After the change,
`cargo test --offline -p arc-cli --bin arcctl meter::savings::supervise::regression_tests -- --nocapture`
passed seven tests in 0.19 s, with one parent `running 7 tests` header and one
parent successful summary and no nested headers or summaries. The Python
launcher printed a denied `xcrun` cache message on stderr during a passing
control. `rustfmt --check --edition 2021 --config skip_children=true
crates/arc-cli/src/meter/savings/supervise_regression_tests.rs` and the scoped
`git diff --check` passed; a read-only inventory count matched the phase totals
in traceability. That recovery used `oma-backend` and `oma-debug` and added no
test binary.

The later task-5 runner check, reported with run
`962d12ee-b2e3-46dd-9839-6bcbf35c785b`, passed all four unchanged contract
commands, coverage and the architecture harness on its tested input. Its
workspace test run took 798.5 s, within the prewarmed 1,200-second budget.
That pass does not cover this subsequent delivery. The runner must validate
the delivered input with the unchanged commands, coverage, traceability,
architecture and duration gates. The independent reviewer must also verify
the five previously missing delivery paths in the integrated Git index.

In the present Actor workspace, `cargo build --offline -p arc-cli --bin arcctl
--bin arc-exec-fixture -p arc-daemon --bin arc-daemon` passed. The following
focused checks ran against the snapshot plus this delivery's comment and
record edits; they are not the later runner check:

- `cargo test --offline -p arc-daemon --test project_fairness phase1_fairness -- --test-threads=1 --nocapture` selected 14: the seam passed and 13 failed opening the shared fixture lock with `Operation not permitted` at `tests/support/mod.rs:39`, before the real-daemon fixtures ran.
- `cargo test --offline -p arc-daemon --test usage_summary phase1_vendor_resources::dec_010_item_2_vendor_cost -- --exact --nocapture` selected one and failed at the same lock. `cargo test --offline -p arc-daemon --test managed_exec phase1_savings::usage_summary::phase1_savings -- --test-threads=1 --nocapture` selected eight: the foreign-child guard passed and seven failed at that lock, including the estimate and terminal controls.
- `cargo test --offline -p arc-daemon --test process_attribution -- --test-threads=1 --nocapture` selected three and all failed opening the fixture lock at `tests/process_attribution/serial.rs:28`; its reported 0.00 s did not reach the same-PID observation.
- `cargo test --offline -p arc-cli --bin arcctl meter::savings::supervise -- --test-threads=1 --nocapture` passed 26 in 2.56 s, including the retained blocked-signal, group and observer-only signal, terminal-candidate, observer-death and stop/resume controls. The host Python launcher printed denied `xcrun` cache messages during passing tests.
- `cargo test --offline -p arc-storage --lib scheduling -- --test-threads=1 --nocapture` passed 28 in 3.10 s; `cargo test --offline -p arc-storage --lib savings -- --test-threads=1 --nocapture` passed two; `cargo test --offline -p arc-ipc --lib meter::savings -- --test-threads=1 --nocapture` passed one. The IPC compilation printed `ts-rs` attribute parsing warnings.

No fixture isolation was changed to bypass the lock denial. No test binary was
added. The operator-excluded supervision tests were not restored or treated as
fixed. Scoped `rustfmt --check --edition 2021 --config skip_children=true` on
the four changed Rust files and `git diff --check` on the seven delivery paths
passed. A comparison with the Actor snapshot confirmed that the five source
files differ only by their added comments. A read-only count of the 316 unique
primary rows matched the phase counts in traceability. This recovery used
`oma-backend`, `oma-debug`, `oma-db` and `oma-frontend`. The runner and
independent reviewer retain the checks described above.

The earlier Actor's post-ruling real-daemon checks could not establish the
selected cases in that Actor environment. `project_fairness phase1_fairness` selected 14 tests: the
seam passed and 13 failed before their fixtures because the shared per-user
lock open returned `Operation not permitted`. The mixed-order case failed
again alone at the same lock. The vendor-cost test failed at the same lock
(0/1). The savings selection passed the retained foreign-child guard but
seven tests, including the estimate, failed at that lock (1/8); the estimate
failed again alone there. The native process-attribution target selected three
tests, including the real same-PID replacement, and all failed opening the
same lock before any observation. The existing attribution fixture's
240-second reuse deadline starts after the first identity is observed; at that
time, its allocator timing and a successful run were unverified.

In that earlier attempt, the retained CLI supervision selection passed 26 tests. It includes the
pre-decision blocked-signal control, single group and observer-only SIGINT and
SIGQUIT, terminal spawn candidate, observer death, stop/resume, exactly-once,
watchdog and surviving identity controls. Storage scheduling passed 28 tests;
storage savings passed two; the IPC savings validation passed one. These do
not substitute for the named daemon-path tests. The lock is
`/var/folders/r9/0qvpcx794n385zwgzwfvt55h0000gn/T/arc-fixtures-501.lock`;
`runtime_root()` deliberately uses the macOS per-user runtime directory. No
fixture or product isolation was changed to bypass the denial.

Focused commands in that earlier attempt (`--offline` used the existing toolchain):

- `cargo build --offline -p arc-cli --bin arcctl --bin arc-exec-fixture -p arc-daemon --bin arc-daemon` — passed.
- `cargo test --offline -p arc-daemon --test project_fairness phase1_fairness -- --test-threads=1 --nocapture` — 1 passed, 13 failed at the lock; `cargo test --offline -p arc-daemon --test project_fairness phase1_fairness::trf_013_unknown_fifo_vendor_and_project_bounds_compose -- --exact --nocapture` — 0 passed, 1 failed at the lock.
- `cargo test --offline -p arc-daemon --test usage_summary phase1_vendor_resources::dec_010_item_2_vendor_cost -- --exact --nocapture` — 0 passed, 1 failed at the lock.
- `cargo test --offline -p arc-daemon --test managed_exec phase1_savings::usage_summary::phase1_savings -- --test-threads=1 --nocapture` — 1 passed, 7 failed at the lock; `cargo test --offline -p arc-daemon --test managed_exec phase1_savings::usage_summary::phase1_savings::dec_010_item_3_estimate -- --exact --nocapture` — 0 passed, 1 failed at the lock.
- `cargo test --offline -p arc-daemon --test process_attribution -- --test-threads=1 --nocapture` — 0 passed, 3 failed at the lock; the test binary reported 0.00 s without reaching the observation.
- `cargo test --offline -p arc-cli --bin arcctl meter::savings::supervise -- --test-threads=1 --nocapture` — 26 passed in 2.44 s after dead test-only launch-hook cleanup. The host's Python launcher printed denied `xcrun` cache messages during passing controls.
- `cargo test --offline -p arc-storage --lib scheduling -- --test-threads=1 --nocapture` — 28 passed; `cargo test --offline -p arc-storage --lib savings -- --test-threads=1 --nocapture` — 2 passed; `cargo test --offline -p arc-ipc --lib meter::savings -- --test-threads=1 --nocapture` — 1 passed.
- `cargo clippy --offline -p arc-cli --bin arcctl --tests -- -D warnings` and `cargo clippy --offline -p arc-daemon --test project_fairness --test managed_exec --test process_attribution -- -D warnings` — passed.
- `rustfmt --check --edition 2021 --config skip_children=true crates/arc-cli/src/meter/savings/launch.rs crates/arc-cli/src/meter/savings/watch.rs crates/arc-cli/src/meter/savings/watch_launch.rs crates/arc-cli/src/meter/savings/supervise_blocked_signal_tests.rs crates/arc-cli/src/meter/savings/supervise_foreground_signal_tests.rs crates/arc-cli/src/meter/savings/supervise_interleavings_tests.rs crates/arc-cli/src/meter/savings/tree_tests.rs crates/arc-daemon/tests/project_fairness/phase1_fairness/composition.rs crates/arc-daemon/tests/usage_summary/phase1_savings/cancellation/orphan.rs crates/arc-daemon/tests/usage_summary/phase1_savings/cancellation/terminal.rs` and `git diff --check -- . ':!av.yaml'` — passed. An earlier scoped rustfmt check found one wrapping difference in `composition.rs`; it was formatted before the final check.
- `cargo test --offline -p arc-cli --bin arcctl -- --list` — listed 318 tests, ran none.

That Actor added no new test binary and used `oma-backend`, `oma-debug`,
`oma-db` and `oma-frontend`. The Actor did not run the runner-owned commands,
desktop checks, coverage, traceability or harness.

**TRF-013: Complete.** **DEC-010: Complete.** The six selected items have
named post-ruling production-path passes above; earlier assessments below are
historical. Phase 1 is 66 Complete, 3 Partial, 0 Pending and 2 Blocked of 71.
The later runner passed its gates on the input described above; validation of
this subsequent delivery remains for the runner.

### Earlier integration attempts

Accepted source baseline: commit `d81a1b7c387d932a4910efecc5dd547b536ceb83`,
tree `82f6f2c25121bd1db438542aa8537d7d4b84d793`. The first integration delivery
started from isolated snapshot `07b398fade981003a838387e31fb079215c78ebc`, tree
`1bcac11038cb42729f7795c365a096f5d14ef9d2`, and its edits were uncommitted on
that snapshot. The resumed task-5 input is snapshot
`3b3da88301447982cc367ca809963eaf31144bef`, tree
`5942d6f21e7383bd5fef99df12ed4bc627359108`, containing that integration and
the separate QA snapshot; that attempt's edits were uncommitted on it. Neither
overlay is part of the accepted baseline. The [lane contract](../../.arc-verify/phase-1-fairness-savings/contract.md)
retains its interfaces and corrects the savings test ownership and registered
fixture path. The independent QA snapshot is a separate delivery.

**TRF-013: Partial, remaining 2.** The first integration delivery reported the
full focused `project_fairness` target passed all 16 tests, including `trf_013_item_2_vendor_bound`,
`trf_013_item_3_verified_foreground`, `trf_013_item_4_aging`, and
`trf_013_item_5_backfill`. The first test covers 100 known-vendor jobs against
one other vendor in the same and different projects; that passing fixture does
not establish the requested enqueue-time bound in every mixed queue. The
regression `trf_013_vendor_bound_counts_grants_before_unknown_barrier_clears`
counts earlier-vendor grants from enqueue even before an unknown entry clears.
The scheduler now uses that enqueue-time count whenever FIFO and project turns
allow it. The production-path counterexample
`trf_013_unknown_fifo_vendor_and_project_bounds_compose` queues Cursor@A,
unknown@A, Cursor@B and Claude@A behind a held permit, observes all four queued,
and then observes grant order `[0, 2, 1, 3]`: two Cursor jobs after Claude
queued. A's unknown FIFO requires Cursor@A and unknown@A before Claude; the
project bound requires Cursor@B before A's second grant. No order can satisfy
those constraints and the requested at-most-one Cursor grant simultaneously.
The scheduler preserves project turns, unknown FIFO and progress in that
conflict; the mission guarantee is not redefined as an admissibility-time bound.

The foreground fallback regression
`trf_013_unknown_signal_barrier_before_foreground_other_project_turn` uses a
real controlling-terminal comparison and the observed queue: held TEST/LINT,
unknown BUILD in A, foreground Cursor TEST in A, and background Claude BUILD
in B after A's prior BUILD turn. Before the fix its foreground entry became
RESERVED after TEST released; after the fix it stays QUEUED with zero starts
until B's turn and the unknown entry complete. The fixture checks decisions,
starts, releases and budget use. A foreground candidate may pass an unknown
vendor entry in its project only when that entry is itself verified background.
The 28 storage scheduling tests also passed, including their bound and legacy
compatibility regressions.

**DEC-010: Partial, remaining 3.** The production-path
`usage_summary::phase1_vendor_resources::dec_010_item_2_vendor_cost` passed in
the first integration delivery. It uses installed hook fixtures, local jobs and a real daemon;
the prior task-3 scoped runner also passed its named vendor and bridge tests and
385 Bun cases. The registered vendor presentation uses quality labels and
excludes remote work; the controller now supplies its own clock and schedules
vendor expiry. The new deterministic expiry case is registered in the existing
Meter test file and awaits the runner's desktop check.

The production-path
`managed_exec::phase1_savings::usage_summary::phase1_savings::dec_010_item_3_estimate`
passed in the first delivery and the resumed attempt, including matched, mismatched, missing and negative estimate
controls. It does not cover all the outstanding execution supervision defects:
the task-4 runner previously observed the blocked pre-launch cancellation,
orphan cleanup and duplicate foreground-signal regressions failing in the full
scoped run and isolated reruns. Resumed task-5 owns the repair; independent
task-6 owns the frozen QA report. Item 3 remains open until repair and
integration evidence are available. A passing estimate fixture is not proof
that those independent regressions are fixed.

Focused commands reported by the first task-5 delivery on its snapshot and
then-uncommitted edits:

- `cargo build --offline -p arc-cli --bin arcctl --bin arc-exec-fixture` — passed.
- `cargo test --offline -p arc-daemon --test project_fairness -- --nocapture` — 16 passed, 101.57 seconds; no new test binary. The strengthened foreground regression subsequently passed alone.
- `cargo test --offline -p arc-storage scheduling -- --nocapture` — 28 library tests passed; other targets had zero matching tests.
- `cargo test --offline -p arc-daemon --test usage_summary phase1_vendor_resources::dec_010_item_2_vendor_cost -- --exact --nocapture` — one passed.
- `cargo test --offline -p arc-daemon --test managed_exec phase1_savings::usage_summary::phase1_savings::dec_010_item_3_estimate -- --exact --nocapture` — one passed.
- `cargo clippy --offline -p arc-storage --lib -- -D warnings` and `cargo clippy --offline -p arc-daemon --test project_fairness -- -D warnings` — passed. Scoped `rustfmt --check` and `git diff --check` passed.

Resumed task-5 checks and investigation on snapshot `3b3da883` plus that
attempt's edits:

- `cargo build --offline -p arc-cli --bin arcctl --bin arc-exec-fixture` — passed.
- `cargo test --offline -p arc-daemon --test project_fairness phase1_fairness -- --test-threads=1 --nocapture` — initially 13 passed, one failed: `trf_013_item_2_vendor_bound` observed a successful, `COMPLETED` earlier job without an attached child PID. The same case passed alone before the repair and again after it: `cargo test --offline -p arc-daemon --test project_fairness phase1_fairness::trf_013_item_2_vendor_bound -- --exact --nocapture` (21.03 and 26.42 seconds respectively). After the fixture repair, the original filtered command passed all 14 tests in 33.98 seconds. The unheld offline child could exit before identity attachment; the fixture now holds each granted earlier child until attachment is observed, checks the original bound and releases it. The production cause of the earlier missing attachment was not independently established. No test binary was added. The mixed-attribution counterexample still observed `[0, 2, 1, 3]` and exactly two Cursor grants after Claude queued.
- `cargo test --offline -p arc-daemon --test usage_summary phase1_vendor_resources::dec_010_item_2_vendor_cost -- --exact --nocapture` — one passed.
- `cargo test --offline -p arc-daemon --test managed_exec -- dec_010_item_3_estimate foreground_target_and_group_signals_cancel_the_owned_tree_in_both_modes observation_preserves_controlling_terminal_and_foreground_group_in_both_modes observer_group_stop_and_continue_reach_the_noninteractive_workload cancellation_continues_a_stopped_workload_when_only_observer_resumes detached_descendant_guard_cleans_up_on_unwind_and_watchdog_callback observed_workload_preserves_native_broken_pipe_outcome --test-threads=1 --nocapture` — seven passed, including the estimate and both modes' terminal, signal, stop/resume and detached-child controls.
- `cargo test --offline -p arc-daemon --test managed_exec -- cancelled_shared_terminal_does_not_leave_descriptor_closing_orphan cancelled_tree_includes_orphan_whose_creator_and_descriptors_are_gone --test-threads=1 --nocapture` — both failed. The shared-terminal control saw surviving orphans in both modes, then its fixture guard signalled them and observed their disappearance. The second failed at its first off-mode terminal case; its unwind guard signals the captured matching identity, but that failure path did not independently confirm disappearance.
- The initial `cargo test --offline -p arc-cli --bin arcctl blocked_inherited_signal_after_last_check_cannot_start_workload -- --exact --nocapture` selected zero tests because the exact name omitted the module path; it is not passing evidence.
- `cargo test --offline -p arc-cli --bin arcctl -- blocked_inherited_signal_after_last_check_cannot_start_workload foreground_group_sigint_reaches_workload_once foreground_group_sigquit_reaches_workload_once observer_only_sigint_reaches_foreground_once observer_only_sigquit_reaches_foreground_once signal_after_final_acknowledgement_preserves_success_and_descendant captured_identity_is_killed_on_unwind_without_signalling_another_child --test-threads=1 --nocapture` — four passed and three failed: the blocked inherited-signal workload started after cancellation was recorded, and group SIGINT and SIGQUIT each reached the workload twice. Both observer-only controls and both late-signal/guard controls passed. The late-signal fixture now installs its identity guard immediately upon capture, before its assertion and pipe release.
- `cargo test --offline -p arc-cli --bin arcctl -- group_stop observer_death_during_signal_handoff cancellation_after_exit_drain cancellation_reaches_exec_boundary elapsed_interval_includes_post_spawn_setup inherited_ignored_sigchld successful_observation_preserves_a_background_descendant launch_boundary_cancels_before_exec pending_cancellation_with_failed_cleanup cleanup_reports_kill_failure unrelated_younger_process_joining_group --test-threads=1 --nocapture` — 13 passed.
- `cargo clippy --offline -p arc-daemon --test project_fairness -- -D warnings`, `cargo clippy --offline -p arc-cli --bin arcctl --tests -- -D warnings`, and scoped `rustfmt --check --config skip_children=true --edition 2021` on the two modified Rust files — passed.

The separate supervisor already runs while the observer is stopped, but its
process scans cannot establish the descendant's ownership when both its
unobserved creator and inherited marker are gone. On this macOS host, a
temporary controlled `EVFILT_PROC` probe observed `NOTE_FORK` with the creator
as `ident` and `data=0`; the installed SDK's `sys/event.h` also says that the
child PID is not passed through in the event. The SDK defines `NOTE_TRACK`, but
documents that it has not been supported since macOS 10.5. Apple's [XNU event header](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/event.h)
describes the same event boundary; that online source is not asserted to be the
exact running kernel revision. A tracker that only polls or observes this fork
event therefore has not demonstrated the required ownership. The local
`ptrace(2)` manual describes an exec stop before the first instruction, but
also says `PT_TRACE_ME` suppresses set-ID bits and changes tracing/signal
behavior; its documented contract does not establish recursive ownership of
unobserved descendants. It is not an established compatible repair here.

A separate temporary `SA_SIGINFO` host probe sent direct and process-group
SIGINT and SIGQUIT from the same process. Both forms reported the same code,
sender and UID for each signal, so those observed fields do not identify
whether this workload already received the group signal. The first version of
the probe exited 4 with an interruptible control read; the corrected
`SA_RESTART` version completed. This does not prove that all possible launch
designs fail. No safe, compatible design was established in this attempt, so
the blocked-launch, orphan ownership and duplicate-group-signal findings remain
open rather than being hidden by a later state check or weaker assertion.

### Resumed task-5 attempt 13

This attempt's isolated input is commit `5f59f51f324b35e067b7431b88b7a504b6492af4`,
tree `00300888c221c7cec938125ff9dabddda160fe00`; its integration and QA files
are snapshot content, not part of baseline `d81a1b7c`. The edits described
here are uncommitted on that input. The QA report is preserved unchanged.

The real-daemon mixed-queue test now checks the enqueue-time vendor count for
every known-vendor waiter in its feasible unknown-barrier scenario. The
foreground fallback test uses the existing `queued` launch checkpoint to hold
the real wrapper until the held TEST permit is released. Its old wait for a
new decision row could time out because `arc-storage/src/policy.rs` coalesces
identical transitions. The failed run's retained SQLite database showed a
`class_window` foreground decision before the fixture sampled its rowid;
another identical decision need not insert a row. The checkpoint retains the
post-release wait, start, permit and budget assertions, and makes the observed
transition meaningful.

Focused checks on this snapshot and these edits:

- `cargo build --offline -p arc-cli --bin arcctl --bin arc-exec-fixture` passed.
- `cargo test --offline -p arc-daemon --test project_fairness phase1_fairness -- --test-threads=1 --nocapture` initially had 13 passes and the foreground fallback timed out; that test passed alone. After the checkpoint correction the same command passed all 14 tests in 31.62 seconds. The counterexample again observed `[0, 2, 1, 3]` and two Cursor grants. No test binary was added.
- A negative control temporarily restored the earlier foreground ordering in `crates/arc-storage/src/jobs/traffic/scheduling.rs`, then ran `cargo test --offline -p arc-daemon --test project_fairness phase1_fairness::trf_013_unknown_signal_barrier_before_foreground_other_project_turn -- --exact --nocapture`. It failed the queue assertion (`RESERVED` versus `QUEUED`); the source was restored and the same test then passed. This is a regression control, not a delivery of the mutated source.
- `cargo test --offline -p arc-daemon --test usage_summary phase1_vendor_resources::dec_010_item_2_vendor_cost -- --exact --nocapture` passed one test.
- `cargo test --offline -p arc-storage scheduling -- --nocapture` passed 28 library tests; other test targets selected zero tests. `cargo clippy --offline -p arc-daemon --test project_fairness -- -D warnings` passed. Scoped `rustfmt --check --edition 2021 --config skip_children=true` on the changed Rust fixtures and `git diff --check` passed.
- `cargo test --offline -p arc-cli --bin arcctl -- blocked_inherited_signal_after_last_check_cannot_start_workload foreground_group_sigint_reaches_workload_once foreground_group_sigquit_reaches_workload_once observer_only_sigint_reaches_foreground_once observer_only_sigquit_reaches_foreground_once --test-threads=1 --nocapture` selected five: the blocked launch and both foreground-group tests failed; both observer-only tests passed. The first failure executed the workload after recorded cancellation; the group controls recorded two handler calls each.
- `cargo test --offline -p arc-daemon --test managed_exec -- dec_010_item_3_estimate cancelled_shared_terminal_does_not_leave_descriptor_closing_orphan cancelled_tree_includes_orphan_whose_creator_and_descriptors_are_gone foreground_target_and_group_signals_cancel_the_owned_tree_in_both_modes observation_preserves_controlling_terminal_and_foreground_group_in_both_modes observer_group_stop_and_continue_reach_the_noninteractive_workload cancellation_continues_a_stopped_workload_when_only_observer_resumes detached_descendant_guard_cleans_up_on_unwind_and_watchdog_callback observed_workload_preserves_native_broken_pipe_outcome --test-threads=1 --nocapture` selected nine: six passed, including the estimate and terminal tests; both orphan controls failed, and the group stop/resume test timed out. `cargo test --offline -p arc-daemon --test managed_exec observer_group_stop_and_continue_reach_the_noninteractive_workload -- --nocapture` then passed that one test. Under the mission's nondeterminism rule, this single timeout followed by a passing isolated rerun is recorded rather than independently blocking.
- `cargo test --offline -p arc-cli --bin arcctl -- group_stop observer_death_during_signal_handoff cancellation_after_exit_drain cancellation_reaches_exec_boundary elapsed_interval_includes_post_spawn_setup inherited_ignored_sigchld successful_observation_preserves_a_background_descendant launch_boundary_cancels_before_exec pending_cancellation_with_failed_cleanup cleanup_reports_kill_failure unrelated_younger_process_joining_group signal_after_final_acknowledgement_preserves_success_and_descendant captured_identity_is_killed_on_unwind_without_signalling_another_child --test-threads=1 --nocapture` passed 15 tests. The late-signal fixture guards the survivor immediately after identity capture.

After that handoff, the operator's pre-delivery check stopped at its file-length
gate: `foreground.rs` had 506 lines. The same unknown-barrier scenario now lives
in the non-ignored `foreground/unknown_barrier.rs` child module, with its test
registration and assertions retained. The files have 365 and 149 lines,
respectively; no test binary was added. The first scoped test compile reported
E0583 because this explicitly located parent module needed an explicit child
path; adding that path fixed the compile. On the repair,
`CARGO_NET_OFFLINE=true cargo test --offline -p arc-daemon --test project_fairness phase1_fairness -- --test-threads=1 --nocapture`
passed all 14 selected tests in 34.19 seconds, again observing the mixed-vendor
counterexample `[0, 2, 1, 3]`. `CARGO_NET_OFFLINE=true cargo clippy --offline -p arc-daemon --test project_fairness -- -D warnings`
and `rustfmt --check --edition 2021 --config skip_children=true` on both files
passed. The operator's pre-delivery check stopped before its workspace Clippy
and lane-target steps; a new runner execution is still required. This Actor did
not rerun the runner-owned architecture harness.

The existing managed-execution path suppresses forwarding of terminal signals
in a shared job and its post-fork pending state is not the savings supervisor's
shared cancellation state; reusing it alone does not establish the required
observer-only forwarding or blocked-mask cancellation boundary. On macOS 27.2.1,
a separate C probe of `POSIX_SPAWN_START_SUSPENDED` observed that the child did
not run user code before resume, retained its process group and inherited a
blocked SIGINT on normal resume; a stopped child killed before resume did not
run. That probe does not establish synchronization when cancellation races
with `SIGCONT`, terminal/group behavior, observer death or descendant ownership.
The documented [descendant-scoped Endpoint Security client](https://developer.apple.com/documentation/endpointsecurity/es_new_descendants_client%28_%3A_%3A%29)
requires an entitlement and restricts set-ID execs. The freshly built `arcctl`
showed no entitlements with `codesign -d --entitlements :-`; no entitlement or
privileged service was assumed. Polling, the closable marker and the unsupported
`NOTE_TRACK` remain insufficient for the unobserved creator interleaving.
No compatible complete ownership, cancellation and signal mechanism was
demonstrated, so DEC-010 item 3 remains Partial and the three supervision
findings remain unresolved.

The runner reported `privacy::required_loopback_endpoint_nonexecution_and_privacy`
failed in a full run and passed on isolated rerun. Under this mission's
nondeterminism rule that single full-run failure is recorded, not treated as a
blocker by itself. This integration did not run the runner's four immutable
commands, desktop checks, coverage, traceability gate, architecture harness or
prewarmed 1,200-second workspace-test budget. Their outcomes remain pending.

Current primary row counts (Complete / Partial / Pending / Blocked): Phase 0
22 / 1 / 0 / 17; Phase 1 64 / 5 / 0 / 2 of 71; Phase 2 4 / 8 / 30 / 1;
Phase 3 0 / 5 / 103 / 0; Phase 4 0 / 15 / 29 / 0; Phase 5 0 / 1 / 9 / 0.
These are current row outcomes, not claimed runner results. Skills applied:
`oma-backend`, `oma-db`, `oma-debug`, and `oma-frontend`. Serena was unavailable;
only scoped reads of already located paths were used. Git reports
`av.yaml: Operation not permitted`, so complete worktree cleanliness is not
claimed.

### Resumed task-5 attempt 14

This attempt's isolated input is commit `4d13c7c0edd2e0d027224db8823835014b7e0a0f`,
tree `9b329208354a861d8c02f06dfb6a888cc8398a7c`; it contains the earlier
integration and QA snapshot content, which is not part of baseline `d81a1b7c`.
The edits described here are uncommitted on that input. The QA report is
preserved unchanged.

**Launch decision control, limited.** The gated root makes its launch decision
with one compare-and-swap on the shared word in which the observer's handler
records the first cancellation (`signals.rs` `begin_exec`). It runs after the
`before_exec` fixture barrier, immediately before the caller's mask is restored
and the program is executed. A cancellation recorded before the decision makes
the root end itself with that signal's default action, whatever the inherited
mask. A cancellation after the decision can still be recorded before exec;
when its signal is inherited blocked the workload may execute before the
supervisor can stop it. The handler no longer signals the root.
`POSIX_SPAWN_START_SUSPENDED` with `POSIX_SPAWN_SETSIGMASK` was assessed and not
used: a suspended child still leaves the resume-or-kill decision racing a
cancellation; the shared-word decision does not close that later window.

**Group signals, limited.** The sentinel in the observer's group catches
the forwarded signals and counts them in shared memory, and echoes each ping
after any pending handler has run. When the observer publishes a signal, the
supervisor pings the sentinel and uses its count to classify an observer
delivery. Single-signal group and observer-only controls passed, but this count
does not associate each observer delivery with a particular group delivery.
Repeated group and mixed observer-only/group interleavings can cause a duplicate
or associate the witness with the wrong delivery. Current group membership
also does not establish the root's membership when a signal was delivered.
No undocumented XNU member iteration order establishes these guarantees. A
stopped or ended sentinel falls back to forwarding.

**Descriptor-closing orphan ownership, unresolved.** A host probe forked a
child that re-executed through `posix_spawn(POSIX_SPAWN_SETEXEC)` with the
undocumented responsibility-disclaim attribute. While the root was alive,
`responsibility_get_uniqueid_responsible_for_pid` returned the root's kernel
unique ID for a descendant whose creator had exited and whose descriptors
were closed. Once the root was a zombie, the lookup returned the orphan
itself. A disclaimed `/bin/ls` of `~/Desktop`, `~/Documents` and
`~/Downloads` failed with "Operation not permitted", while the same command
without the attribute succeeded. The attribute therefore removes inherited
privacy grants from user workloads and is not adopted. With no compatible
mechanism, both orphan controls still fail, so DEC-010 item 3 remains Partial.
The fixtures now assert a pre-cancellation `VerifiedMatch` control. Only a
verified `Missing` or `Mismatch` counts as termination; an `Indeterminate`
read is retried until the 60-second watchdog and never accepted.

**Native attribution, repaired.** One trip around the sequential PID
allocator took 53.4 s with 16 workers on this host (64.5 s with 8). The
earlier 35 s budget also began before compilation and daemon startup.
The same-PID watchdog (240 s) now starts once the target's first life is
observed. The fixture now moves the allocator to 300 PIDs below the target while
the first life still holds it. Only those PIDs remain once it exits, so the
replacement is read in the next scan. The real replacement, distinct start
identities, consecutive-scan, identity-replacement and cleanup assertions are
unchanged.

**TRF-013 item 2, unchanged.** For Cursor@A(0), unknown@A(1), Cursor@B(2),
Claude@A(3), the unknown FIFO forces 0 before 1 before 3, and the project bound
forces 2 before A's second grant. Both Cursor jobs therefore precede Claude.
An order such as `[2, 1, 3, 0]` satisfies the vendor and project bounds, but
only if later same-project entries pass the unknown and earliest entries, and
only if B is selected first. A greedy turn that grants 0 first cannot recover.
No policy compatible with the unknown FIFO, keyless barriers and legacy
ordering was established, so the counterexample is retained.

Focused checks on this snapshot and these edits:

- `cargo test --offline -p arc-cli --bin arcctl meter::savings`: 24 passed, three consecutive runs. The blocked-launch test and all four group and observer-only SIGINT/SIGQUIT tests are included; the runner had recorded the first three failing.
- `cargo test --offline -p arc-daemon --test managed_exec phase1_savings -- --test-threads=1`: 9 passed and 2 failed (both orphan controls), 9.66 s. The passes include `dec_010_item_3_estimate`, terminal, group-signal, stop/resume, detached-guard and broken-pipe tests.
- `cargo test --offline -p arc-daemon --test process_attribution native_process_attribution_separates_proven_estimated_and_unattributed -- --exact --nocapture`: the first run, with only the watchdog changed, observed reuse, then failed on consecutive scans (37 versus 36). After the fixture change it passed one test in 80.86 s. This existing binary adds no target; its same-PID observation needs at least one allocator cycle on this host.
- `cargo test --offline -p arc-daemon --test project_fairness`: 16 passed, 59.13 s. `cargo test --offline -p arc-daemon --test usage_summary phase1_vendor_resources`: 2 passed.
- `cargo fmt --all -- --check` and `cargo clippy --offline --workspace --all-targets -- -D warnings` passed.

The runner's workspace test, desktop, coverage, traceability, architecture
and 1,200-second budget gates were not run here and remain pending. Counts
are unchanged: Phase 0 22 / 1 / 0 / 17; Phase 1 64 / 5 / 0 / 2 of 71;
Phase 2 4 / 8 / 30 / 1; Phase 3 0 / 5 / 103 / 0; Phase 4 0 / 15 / 29 / 0;
Phase 5 0 / 1 / 9 / 0. Skills applied: `oma-backend`, `oma-db` and
`oma-debug`. Serena was unavailable.

### Resumed task-5 attempt 15

This Actor's input is snapshot commit `8bd00bb0770c9edf8d6b85d6c5a9c38e90023534`,
tree `8fc05bb8a103976241df4844ee6d90715c4a46d0`; the edits and tests below are
uncommitted changes on that snapshot, not part of accepted baseline commit
`d81a1b7c387d932a4910efecc5dd547b536ceb83` (tree
`82f6f2c25121bd1db438542aa8537d7d4b84d793`). The independent QA snapshot is
unchanged. The previous attempt's launch and group-signal claims above are
corrected to describe only their passing controls.

The new post-decision barrier holds the gated root after `begin_exec` and
before restoring its inherited signal mask. The test publishes SIGINT while
the inherited mask blocks it, before releasing the root and while the
supervisor's forwarding loop is held. The workload still writes its first
marker. `blocked_inherited_signal_after_exec_decision_cannot_start_workload`
therefore fails; the older pre-decision control is retained. A logical atomic
decision is not proof of the actual execution boundary.

Controlled foreground fixtures hold the observer's first handler while the
same sender issues another SIGINT or SIGQUIT. Independent pipes record each
sentinel observation and the supervisor's classification, while the workload
records actual handler calls. The four original single-signal controls and two
group-then-observer cases passed. Both repeated-group cases delivered three
calls for two signals; both observer-then-group cases classified the first
observer-only delivery as group and the second group delivery as observer-only.
One group witness cannot establish which concurrent delivery the root received;
XNU member iteration order is not used as proof.

The owned-root regression `group_delivery_is_forwarded_to_an_owned_root_outside_that_group`
failed when the root had already left the signalled group. A trial that forwards
to a root outside the group passed that case but failed
`root_leaving_group_after_delivery_does_not_receive_a_duplicate`: the root
handled the group signal, changed groups, then received a second signal. The
trial was withdrawn; current membership alone is insufficient to identify the
group in which delivery occurred. Both controls are retained. A further real
daemon fixture covers a moved workload in both observation modes; ARC-on's
supervised root is the `arcctl exec` wrapper, so its moved workload is a
descendant rather than a claim that the wrapper changed groups. The selected
`group_cancellation_reaches_a_workload_that_left_the_group_in_both_modes`
case failed after 60.63 s: off mode did not receive cancellation; the fixture
recorded no on-mode failure. The test checks the captured workload identity,
group change, one start and no observation record and guards the processes.

The host's `posix_spawnattr_setflags(3)` documents `POSIX_SPAWN_START_SUSPENDED`
and `POSIX_SPAWN_SETSIGMASK`. A controlled PTY candidate probe starts a stopped
child; its test controller sets a cancellation flag, sends blocked SIGINT and
kills it before resume, observing no workload marker. This flag is not the
production observer's signal handoff. A separate resumed child records one start, the
observer's session, group and terminal foreground group, the blocked mask, an
ignored signal disposition and exit 17. This does not synchronize cancellation
after `SIGCONT` with the first user-space instruction or demonstrate observer
death, repeated signals or descendant ownership. The candidate was not adopted.
The host's `ptrace(2)` manual says `PT_TRACE_ME` suppresses set-ID bits, so
tracing is not an established compatible replacement. Apple's
[descendant-scoped Endpoint Security API](https://developer.apple.com/documentation/endpointsecurity/es_new_descendants_client%28_%3A_%3A%29)
requires an entitlement and restricts non-root set-ID execs. Together with the
earlier responsibility probe's loss of privacy access, the documented fork
event's lack of a child identity and the failing orphan controls, this does not
establish a compatible ownership mechanism. It does not prove that no other
host mechanism exists.

Current focused production-path evidence: `cargo test --offline -p arc-daemon
--test managed_exec phase1_savings -- --test-threads=1 --nocapture` selected 11:
9 passed, including `dec_010_item_3_estimate`, terminal and stop/resume; both
orphan controls failed. The shared-terminal control observed `VerifiedMatch`
survivors in off and on modes, and the other failed its first off-terminal
control. `cargo test --offline -p arc-cli --bin arcctl meter::savings --
--test-threads=1 --nocapture` selected 34: 28 passed and 6 failed in 63.78 s.
The failures are the post-decision launch, two repeated-group, two
observer-then-group and already-moved-root controls described above. The
pre-decision, single-signal, root-moves-after-delivery, suspended-spawn,
stop/resume, observer-death and related controls passed.
`cargo test --offline -p arc-daemon --test usage_summary
phase1_vendor_resources -- --test-threads=1 --nocapture` passed 2 tests.
`cargo test --offline -p arc-daemon --test project_fairness phase1_fairness --
--test-threads=1 --nocapture` passed 14 in 53.49 s, retaining the actual
`[0, 2, 1, 3]` enqueue-time counterexample. The selected native attribution
test observed a real same-PID replacement across consecutive scans and passed
in 45.22 s (48.64 s wall including Cargo overhead): `/usr/bin/time -p cargo
test --offline -p arc-daemon --test process_attribution
native_process_attribution_separates_proven_estimated_and_unattributed --
--exact --nocapture`. It uses the snapshot's revised first-observation deadline
and allocator fixture; no new test binary was added. TRF-013 item 2 and DEC-010
item 3 remain Partial; these focused passes do not establish the runner's gates.

`cargo build --offline -p arc-cli --bin arcctl --bin arc-exec-fixture`,
`cargo clippy --offline -p arc-cli --bin arcctl --tests -- -D warnings`, and
`cargo clippy --offline -p arc-daemon --test managed_exec -- -D warnings`
passed. Scoped `rustfmt --check --edition 2021 --config skip_children=true`
on the changed Rust files and scoped `git diff --check` passed. The first
attempt to run the new post-decision test with `--exact` and only its short
name selected zero tests; it is not passing evidence. The unfiltered-name
rerun and the 34-test run selected it and failed as recorded above. The
runner retains the full workspace, desktop, coverage, traceability,
architecture and prewarmed 1,200-second gates; none was run by this Actor.
The added tests use existing binaries; their 60-second watchdog failures add
time to a failing full run, so the final workspace budget remains unverified.

Current Complete / Partial / Pending / Blocked counts remain: Phase 0
22 / 1 / 0 / 17; Phase 1 64 / 5 / 0 / 2; Phase 2 4 / 8 / 30 / 1;
Phase 3 0 / 5 / 103 / 0; Phase 4 0 / 15 / 29 / 0; Phase 5 0 / 1 / 9 / 0.
Skills used: `oma-backend`, `oma-db`, `oma-frontend` and `oma-debug`.
Serena tools were unavailable in this Actor; the inspection used scoped reads
of already identified paths. Git still reports `av.yaml: Operation not
permitted`, so complete worktree cleanliness is unverified.

### Resumed task-5 attempt 16

The isolated input is snapshot commit `1f2e41fea7ff487f63436d3d93f9fa8162fa6956`
(tree `edd54198f4d4966fd69a8d9ead37ab9560a45c58`). The changes below are
uncommitted on that snapshot, not in accepted baseline commit
`d81a1b7c387d932a4910efecc5dd547b536ceb83` (tree
`82f6f2c25121bd1db438542aa8537d7d4b84d793`). The task-6 QA snapshot and
accepted contract are unchanged.

**Watchdog fixture repair.** The blocked-signal controller now lives in the
outer test process. It captures and guards the supervisor before releasing
`before_sentinel`, then captures and guards the root and sentinel before
releasing `before_go`. The observer receives only its needed pipe ends; the
parent does not clear close-on-exec in its own descriptor table. Each forked
role closes the unused fixture and supervisor pipe ends relevant to this
handoff. The new
`watchdog_cleanup_guards_held_supervisor_root_and_sentinel` test invokes the
same child-guard cleanup used for a watchdog timeout while `before_forward` is
held. It first verifies that the held supervisor survives the observer's
death, then requires Missing or Mismatch for each captured identity and proves
a separately guarded unrelated process remains alive. The passing control does
not wait for the 60-second watchdog. The cancellation still reaches the
inherited-mask fixture via a synchronously handled SIGINT, and a separate
publication acknowledgement precedes releasing the exec barrier.

**Signal-event investigation.** A temporary non-privileged native probe
registered `EVFILT_PROC` `NOTE_SIGNAL | EV_CLEAR` on a verified live root.
The same controller sent direct and group SIGINT and SIGQUIT, waiting for
independent observer and root handler acknowledgements. Direct observer-only
signals produced no root event in the probe's bounded read; group signals
produced an event with `fflags=0x08000000` and `data=0` for either signal.
Two group SIGINTs, two group SIGQUITs, or group SIGINT followed by SIGQUIT
before a read each produced one event, followed by an empty immediate read.
Delayed reads after observer-then-group and group-then-observer signals
likewise produced one indistinguishable event. A root moved out before a group
signal produced no root event in that bounded read; a root moved after a group
signal but before the event read produced the same single event as a stationary
root. This is evidence about these controlled interleavings on this host, not a
claim about all possible deliveries. The event does not identify the signal,
its sender or the corresponding observer delivery and can coalesce; it is not
used to classify forwarding or root ownership. The probe signalled its own
captured processes and reaped its observer; its root no longer matched after
cleanup, although that probe did not distinguish an unavailable identity read
from disappearance.

**Execution and ownership boundary.** A separate `NOTE_EXEC` probe registered
before releasing a child to exec. The child recorded its first controlled
workload action and stopped itself; only then did the controller read the exec
event. Passive receipt therefore did not stop that action or establish a
cancellation-before-execution boundary. Earlier suspended-spawn, tracing,
responsibility and fork-event findings remain as described above: no new
compatible ownership mechanism was established for a descendant whose creator
and marker are gone. Neither probe changes workload permissions or introduces
a production tracing or external-service dependency. The post-decision launch,
repeated/mixed signals, moved-root and descriptor-closing orphan findings
remain open; the retained FIFO/project-turn counterexample still leaves
TRF-013 item 2 Partial. These are not closed by the passing estimate fixture.

Focused checks in this attempt (the 35-test CLI suite ran before the final
watchdog-fixture checks; the affected cases were then rerun):

- `CARGO_NET_OFFLINE=true cargo build --offline -p arc-cli --bin arcctl --bin arc-exec-fixture` passed.
- `CARGO_NET_OFFLINE=true cargo test --offline -p arc-cli --bin arcctl meter::savings -- --test-threads=1 --nocapture` selected 35: 29 passed, including the pre-decision, single-signal, stop/resume, observer-death and watchdog controls; six failed: the post-decision blocked-mask launch, both repeated-group signals, both observer-then-group signals and the already-moved-root control. The same six failures appeared in the immediately preceding run; the moved-root control used its 60-second watchdog.
- `CARGO_NET_OFFLINE=true cargo test --offline -p arc-cli --bin arcctl -- blocked_inherited_signal watchdog_cleanup_guards_held_supervisor_root_and_sentinel --test-threads=1 --nocapture` selected three after the final fixture changes: the watchdog and pre-decision controls passed; the post-decision control failed after the workload wrote its marker.
- `CARGO_NET_OFFLINE=true cargo test --offline -p arc-daemon --test project_fairness phase1_fairness -- --test-threads=1 --nocapture` passed 14, including all four named Traffic tests. Its mixed-attribution control recorded `[0, 2, 1, 3]` and two earlier Cursor grants.
- `CARGO_NET_OFFLINE=true cargo test --offline -p arc-daemon --test usage_summary phase1_vendor_resources -- --test-threads=1 --nocapture` passed two, including `dec_010_item_2_vendor_cost`.
- `CARGO_NET_OFFLINE=true cargo test --offline -p arc-daemon --test managed_exec phase1_savings -- --test-threads=1 --nocapture` selected 12: nine passed, including `dec_010_item_3_estimate` and the controlling-terminal control; both descriptor-closing orphan controls and the moved-workload control failed. The shared-terminal control observed VerifiedMatch survivors in both modes, and the other saw one in its first off-terminal case. The moved-workload control reported off mode. The 120.69-second test run included its watchdog and contention with the shared daemon-fixture lock; it is not a workspace timing result.
- `CARGO_NET_OFFLINE=true /usr/bin/time -p cargo test --offline -p arc-daemon --test process_attribution native_process_attribution_separates_proven_estimated_and_unattributed -- --exact --nocapture` selected and passed one. It reported a real same-PID replacement observed across consecutive native scans; its existing fixture also asserts distinct start identities and a first replacement reading that is not counted. The selected test took 95.61 seconds, including contention for the shared fixture lock, and the command took 97.35 seconds wall time. No test binary was added.
- `CARGO_NET_OFFLINE=true cargo clippy --offline -p arc-cli --bin arcctl --tests -- -D warnings`, scoped `rustfmt --check --edition 2021 --config skip_children=true` on the five changed Rust files, and scoped `git diff --check` passed. These are not the runner's workspace lint or format gates.

**Pre-delivery file-length repair.** The runner's pre-delivery harness reported
`watch.rs` at 505 lines against the 500-line cap. The existing sentinel
witness logic was moved without behavioral changes into the non-ignored
`watch_witness.rs` module: scoped `wc -l` reports 431 and 80 lines,
respectively. The runner-owned harness has not yet been rerun after this split.
`CARGO_NET_OFFLINE=true cargo test --offline -p arc-cli --bin arcctl --
watchdog_cleanup_guards_held_supervisor_root_and_sentinel
observer_only_sigint_reaches_foreground_once
observer_only_sigquit_reaches_foreground_once
foreground_group_sigint_reaches_workload_once
foreground_group_sigquit_reaches_workload_once --test-threads=1 --nocapture`
passed all five selected controls. The focused `blocked_inherited_signal`
selection passed the pre-decision control and failed the post-decision
control: the workload executed after cancellation was recorded. Following an
offline build of `arcctl` and `arc-exec-fixture`, the production-path
`cargo test --offline -p arc-daemon --test managed_exec dec_010_item_3_estimate
-- --test-threads=1 --nocapture` passed one selected test. Scoped CLI Clippy
and scoped rustfmt checks passed. The operator's `lane-targets.ts` exited zero
without running targets because its recorded failures did not belong to the
check this review judged. These checks do not replace the runner's workspace
gates or resolve the remaining signal and ownership findings.

At the end of that earlier attempt, the recorded Complete / Partial / Pending / Blocked counts were:
Phase 0 22 / 1 / 0 / 17; Phase 1 64 / 5 / 0 / 2; Phase 2 4 / 8 / 30 / 1;
Phase 3 0 / 5 / 103 / 0; Phase 4 0 / 15 / 29 / 0; Phase 5 0 / 1 / 9 / 0.
The runner retains all four immutable verification commands and the desktop,
coverage, traceability, harness and 1,200-second gates. No result is claimed
for them. Skills used: `oma-backend`, `oma-db`, `oma-frontend`, and `oma-debug`.
Serena tools were unavailable; source inspection used scoped reads of known
paths. The snapshot ref resolves in the source workspace; the worker ref was
not yet present there during this run. Git still reports `av.yaml: Operation
not permitted`, so complete worktree cleanliness is not established.

## Phase 1 event-audit integration

ADR-003: Complete

The accepted baseline is commit `bdb06de85b7f8ada4ea86d287649a122f419226c`
(tree `93230a63f4e900d42e23b941da2ff9af4830ac77`). This integration inspected
snapshot commit `a7a64e936897a44710a618321f1ed5ce5f7ef8b6` (tree
`c651d67018fc8a77d38a35034e74a3a41027668a`), which holds the frozen
[contract](../../.arc-verify/phase-1-event-audit/contract.md) and the three
lane deliveries. The lane overlay and these record edits are not claimed as
part of the accepted baseline. ADR-003 HOST item 2, formerly the open phrase
"every event class", is now the finite SRS §19.1 list below.

Every test named here passed in the runner's integration check
`2026-11-25T16-59-14-869Z` (`cargo test -p arc-daemon --no-fail-fast`, exit 0,
no failed test) on that delivery tree. `transport_unit` passed 70 tests in
0.82 s and `traffic_policy` 13 in 92.61 s; no test binary was added. Each one
passed again in the runner's `cargo test --workspace --no-fail-fast` run of
check `2026-11-25T17-21-58-298Z` (started 17:23:12 UTC, 966.3 s of a 1,200 s
limit). That run's only failure,
`managed_exec::phase1_savings::...::cancellation::observer_group_stop_and_continue_reach_the_noninteractive_workload`,
is not an audit test and passed when its binary was rerun alone. The
workspace run of check `2026-11-25T18-10-51-342Z` (started 18:11:22 UTC)
passed outright in 903.5 s. The
installed Claude hook's `arc-cli` suites passed in check
`2026-11-25T16-12-00-256Z` (`agent_hooks_claude` 48/48). No `arc-cli` file
changed after that check. Each test starts the built daemon with a cleared
environment and a temporary HOME, offline. Each event is produced by the
product route, not by inserting the expected row.

| Class | Named passing production-path test |
| --- | --- |
| `daemon.started` | `transport_unit::audit_lifecycle::product::daemon_started_is_appended_on_real_daemon_startup` |
| `daemon.stopped` | `transport_unit::audit_lifecycle::product::daemon_stopped_is_appended_before_graceful_shutdown` |
| `adapter.detected` | `transport_unit::audit_lifecycle::product::adapter_detected_follows_installed_claude_session_start` |
| `adapter.unhealthy` | `transport_unit::audit_lifecycle::product::adapter_unhealthy_follows_missing_session_identity` |
| `session.opened` | `transport_unit::audit_lifecycle::product::session_opened_uses_a_redacted_identity_from_the_installed_hook` |
| `session.closed` | `transport_unit::audit_lifecycle::product::session_closed_uses_the_same_redacted_identity_from_the_installed_hook` |
| `job.classified`, `job.queued`, `job.admitted`, `job.completed`, `job.failed` | `transport_unit::audit_job_security::production::job_classified_queued_admitted_completed_and_failed_follow_real_cli_transitions` |
| `security.denied` | `transport_unit::audit_job_security::production::security_denied_for_real_cli_relay_without_observer_proof` |
| `resource.pressure` | `traffic_policy::audit_resource::pressure::controlled_meter_pressure_is_audited_by_the_daemon` |
| `policy.changed` | `traffic_policy::audit_resource::policy_changed_commits_with_switch_and_survives_restart` |
| `gc.candidate.found`, `gc.candidate.protected`, `gc.delete.started`, `gc.delete.completed`, `gc.delete.failed` | `traffic_policy::audit_resource::reaper::reaper_gc_events_follow_protection_refusal_and_observed_process_outcome` |

Prior records stay unchanged across later activity and a daemon restart.
`transport_unit::audit_lifecycle::product::prior_audit_rows_remain_unchanged_after_activity_and_daemon_restart`
compares every earlier row after SessionEnd, a graceful stop, a restart and a
new SessionStart. The job, policy and Reaper tests above each make the same
prefix comparison across a restart. Transaction consistency is covered by
`transport_unit::audit_job_security::storage::audit_and_job_mutations_roll_back_together_and_retries_do_not_duplicate_events`,
arc-storage `policy::change_audit::tests::configuration_audits_roll_back_together_without_an_outer_transaction`
(runner check `2026-11-25T13-40-43-120Z`; that file has not changed since)
and `traffic_policy::audit_resource::reaper::reaper_retries_confirmed_outcome_after_completion_audit_failure`.
Safeguards are covered by the offline hook tests in
`transport_unit::audit_lifecycle::offline`. They show unrelated settings
preserved, repeatable install and uninstall, and fail-open for absent, older or
trickling daemons. `transport_unit::audit_job_security::stalled_audit_writer_does_not_delay_lifecycle_authorization_denial`
covers a stalled audit writer, and
`traffic_policy::audit_resource::reaper::managed_fixture_cleans_up_on_unwind_before_accept_and_registration`
covers fixture cleanup.

Scope limits:

- `resource.pressure` comes from a controlled Meter source. It is not an
  OS-raised event, so POL-003 and MET-007 stay Partial.
- `gc.delete.*` records a managed-process termination observed and confirmed
  by its wrapper. It does not claim file deletion, and no reclaimed bytes are
  recorded or invented.
- `job.admitted` is written when a permit is claimed. A governor-off
  `Unreserved` launch holds no permit and writes no `job.admitted`.
- `session.*` stores only the hook's 64-hex vendor/session digest. Legacy
  `POLICY_SWITCH_CHANGED`, `POLICY_CONFIGURATION_CHANGED` and
  `reaper.decision` rows and readers remain. No lane changed a retention or
  deletion path, so SRS §14.5 retention is unchanged.

Runner-reported regression. Both coverage collections of check
`2026-11-25T17-21-58-298Z` stopped early, so per-crate coverage and the gates
that depend on it were not established. Collection 2 failed
`lifecycle_tests::sigint_reaps_stalled_handlers_and_joins_worker`: the busy CLI
`doctor` returned `DAEMON_UNAVAILABLE` where `IPC_ERROR` was expected. The cause
is a fixture race exposed by the lifecycle lane. Startup now writes
`daemon.started` through the writer, and while that write runs `DbExecuting`
is 1. The fixture child printed `worker-active` on that gauge alone, so the
parent could send its queued diagnostics before the gated `doctor` was held. One
of them then took the free queue slot, the CLI request waited behind the held
gate, and it timed out as unavailable. `crates/arc-daemon/tests/worker_runtime.rs`
had the same race; job-security fixed it there. The fix here is the same
test-fixture change in `crates/arc-daemon/src/lifecycle_tests.rs`: the child waits
for the doctor gate's own held signal before it checks the gauge. Product code
and every assertion are unchanged, including the `IPC_ERROR` and
`daemon.started` count checks. In check `2026-11-25T18-10-51-342Z`,
coverage collection 2 passed `lifecycle_tests` and the rest of the
`arc-daemon` unit tests.

Coverage collection 1 of both checks failed in
`-p arc-daemon --test project_fairness`. The runner kept no panic detail, but
both fixture directories survived in the per-user temporary directory
(`be9fe-10`, 17:55 UTC; `b1181f-14`, 18:40 UTC). Both hold the same state from
`phase1_fairness::trf_013_unknown_signal_barrier_before_foreground_other_project_turn`.
The prior build had completed and TEST and LINT were running. The unknown and
foreground builds were queued with a recorded `fifo` wait. The
`barrier-background` listener and diagnostics file, which the test creates
next, did not exist. So the test failed while reading the foreground wrapper's
queued checkpoint. It polls that listener in nonblocking mode. On macOS the
accepted stream inherits `O_NONBLOCK`, so its 60 s read timeout never applies,
and the wrapper writes the line in several small writes. A standalone check on
this host read a partial line and then `WouldBlock` (errno 35) from a stream
accepted before its writer finished. With blocking mode restored, it read the
rest. The slower instrumented wrapper lost this race in both coverage runs.
Why it lost every time in this mission, when the same binary passed coverage
in the accepted-baseline mission's check `2026-11-25T08-05-18-405Z`, is not
established. The race is in the test: neither it nor the wrapper's checkpoint
code changed in this mission. The repair is in the test fixture.
`phase1_fairness::common::accept_checkpoint` restores blocking reads after the
polled accept, and the barrier test uses it. The regression test
`phase1_fairness::checkpoint_accept_reads_a_line_finished_after_accept` writes
part of a line, waits 100 ms, then checks that the whole line is read. No
assertion changed.

`managed_exec::phase1_savings::...::cancellation::observer_group_stop_and_continue_reach_the_noninteractive_workload`
failed at `cancellation.rs:350` on its 60 s watchdog in two consecutive
checks. The first was the 17:23 workspace run, which passed alone. The second
was coverage collection 2 of check `2026-11-25T18-10-51-342Z` (189 of 190
passed). The failure predates this mission. The identical panic occurred in the
accepted-baseline mission's check `2026-11-25T10-38-09-439Z`, whose changed
files touch no audit code, and it passed alone there too. The surviving
fixture of the 18:48 UTC failure (`b1513e-b5`) shows the ARC-on run's job
registered with its child verified running. It has no completion request, no
`job.completed` row and no Traffic terminal row. The wrapper therefore never
reported completion after the group stop, continue and gate release. The hang
is in the client's supervision of the stopped and continued workload, before
the daemon's completion path and its audit write. It remains an open,
nondeterministic failure that is not repaired here.

In check `2026-11-25T19-09-07-910Z` neither earlier failure recurred. The
workspace run passed outright in 900.1 s, including
`observer_group_stop_and_continue_reach_the_noninteractive_workload`, and the
instrumented test step of both coverage collections finished, collection 2
with exit 0 across `project_fairness` and `managed_exec`. Both collections
then failed in accounting with
`MISSING_FILE: crates/arc-daemon/src/connection/audit_handler.rs`, so every
crate was reported unavailable and the dependent final gates failed. That
contract file held only the `Handler` type alias, for which LLVM emits no
record, and the coverage gate's declaration-only check accepts `mod`, `use`,
`struct`, `enum`, `union` and `trait` items but not a `type` alias. The repair
keeps the gate unchanged: `audit_handler` is now an inline module in
`crates/arc-daemon/src/connection.rs`, which has executable code, and the
separate file is removed. The path `connection::audit_handler::Handler` and
all behaviour and assertions are unchanged.

The final verification's two `cargo test --workspace --no-fail-fast` runs
then failed only in `-p arc-daemon --test classification`, at the same four
assertions each time: `actual_daemon_and_cli_delivered_contract_matrix` and
`ssh_post_destination_daemon_human_and_json_cli_matrix` (line 255),
`invalid_payloads_version_priority_and_same_connection_recovery` (316) and
`ssh_option_values_preserve_typed_daemon_and_cli_observations` (379). Each
asserts a SQLite writer high water of exactly 1, and the runner kept no
observed value. The same assertions passed in the checks from 16:59 to 20:40
UTC. The cause established by reading the code is the resource lane's pressure
observer (`crates/arc-daemon/src/resource_audit.rs`). It starts after
`arc-daemon ready.` and reads the real OS Meter. While macOS reports memory
`Warning` or `Critical`, or the database volume has at most 10% free, it
appends `resource.pressure` through the same writer as the request's
`job.classified` or doctor write. One overlap gives a high water of 2. The four
failing tests send requests right after startup. `privacy` runs fixture setup
first and passed. This mechanism fits a failure that depends on host pressure,
but the failure has not been reproduced. The repair is test-only: the shared
check `assert_sequential_writes` in `crates/arc-daemon/tests/classification.rs`
keeps the exact value 1 when no `resource.pressure` row exists. It allows 2 only
when such a row proves the independent observer ran. The three assertion sites
(line 255 serves both matrix tests) and the matching check in
`classification/privacy.rs` use it. Product code is unchanged.

On this host, targeted fixture tests cannot run: the shared lock under the
per-user temporary directory returns `EPERM` at `tests/support/mod.rs:39`.
The runner's next coverage collections are the evidence for per-crate
coverage of at least 80% and the gates that depend on it.

This integration passed `cargo fmt --all -- --check` and
`cargo clippy --offline --workspace --all-targets -- -D warnings`. The bun
`scripts/requirements/traceability.ts` count check also passed. The runner
owns the workspace test, Bun, coverage, architecture and prewarmed-duration
gates for this delivery. Independent QA is a separate concurrent report.
Phase 1 is 67 Complete, 2 Partial, 0 Pending and 2 Blocked of 71.

## Remaining Phase 1 inventories

These lists give every other Phase 1 row its finite cases, in the style of the
[Phase 0 inventories](#remaining-phase-0-inventories). The three acceptance
rows of this cycle have their lists
[above](#phase-1-entry-traffic-journey-lists). `HOST` and `EXTERNAL` mean what
they mean there, and a missing HOST test is work remaining, not Blocked.

A case counts only with the named passing test beside it. Unless a crate is
named, a test is an `arc-daemon` target that runs built binaries against a
real daemon; `arc-cli` targets run built `arcctl`, mostly against scripted peers, and
`arc-storage`, `arc-traffic` and `arc-detector` tests are named only as
support beside a production-path test. Every `arc-daemon`, `arc-cli`,
`arc-storage`, `arc-traffic` and `arc-detector` test named here passed in this
integration's crate runs. The `arc-desktop` tests named here were read in the
source and are run by the runner's workspace check, not here.

The statuses are lower bounds. The sources could not be searched in this
integration, so "no test identified here" means that no test was found by
reading the test targets and their passing names; such a case counts as
remaining. Four rows changed, each because every HOST case now has a named
passing test:

- **TRF-001** Partial → Complete: the project case is AT-TRF-08 and the vendor
  case is the pair of recorded Claude Code and Cursor events through the built
  hook, which no longer passes commands through.
- **TRF-006** Partial → Complete: its cases are the finite remote triggers
  already closed under DET-005, AT-TRF-02, AT-TRF-04 and AT-TRF-12.
- **AT-MTR-01** Partial → Complete: the earlier assessment named no missing
  case, only final gates that were pending then; the calibration test is run
  by the runner's workspace check.
- **R-003** Partial → Blocked: the three HOST cases of the response the SRS
  assigns to ARC are tested, and what remains is an observation against a
  live vendor's tool timeout.

Every other row keeps its status. A row that stays Partial or Pending lists
its open cases after "Remaining:".

The [Phase 1 resilience cycle](#phase-1-resilience-assessment) then closed
TRF-009, NFR-009, AT-TRF-09, AT-TRF-10, ADR-014, MET-001, MET-006, MET-008,
MET-024 and MET-025, and named a test for MTR-001 item 2. The
[Phase 1 meter and policy cycle](#phase-1-meter-and-policy-assessment)
then closed 22 rows and moved MTR-003 to Blocked; its row outcomes and
completion counts per phase are listed there.

### Requirements

- **DET-004** — 1. **HOST** the leaf commands of a script, not its name, decide BUILD, TEST, LINT or TYPECHECK: arc-detector `script_resolution::leaf_commands_not_script_names_determine_all_four_classes_and_same_class_chains`; 2. **HOST** on the execution route each class is admitted as itself: BUILD `traffic_cli::measurement::two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full`, TEST and LINT `traffic_cli::semantics::scheduled_test_and_lint_preserve_native_streams_and_admission`, TYPECHECK arc-desktop `traffic_bun_scripts::registered_bridge_two_typechecks_one_typecheck_slot`. Complete.
- **DET-009** — 1. **HOST** nested scripts, lifecycle scripts, forwarded arguments and explicit `--cwd` delegations resolve to their leaf commands: arc-detector `script_resolution::root_desktop_delegations_explicit_cwd_and_parent_package_execution_context`, arc-detector `script_resolution::lifecycle_is_once_in_order_without_recursive_hooks_or_forwarded_flags`, executed in `traffic_bun_scripts::real_installed_tools_and_original_bun_scripts`; 2. **HOST** workspace analysis: a workspace filter or fan-out resolves the member packages' scripts. `detector_workspace::workspace_fanout_and_cache_follow_production_paths` resolves each declared workspace member through classify and exec and checks the daemon's negotiated local compound and its conservative admission. Complete.
- **DET-012** — 1. **HOST** a managed child that re-enters ARC is linked to the root job by verified ancestry: `agent_test_journey::at_trf_05_nested_hook_test_shares_the_root_test_permit`, `traffic_cli::semantics::cargo_and_bun_nested_jobs_reuse_the_parent_permit_in_both_directions`, `traffic_cli::recovery::queued_nested_cli_rechecks_ancestry_and_reuses_active_lineage`; 2. **HOST** child runtime processes that never re-enter ARC (test workers, compilers) are linked to the managed job: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (a compiled grandchild that never runs `arcctl` is sampled under the job from its process group, each sample revalidated by PID, start token and boot identity, confidence C). Complete.
- **DET-014** — 1. **HOST** the analysis of a project is cached and reused by the next classification in that project; 2. **HOST** a changed manifest or script invalidates it. `detector_workspace::workspace_fanout_and_cache_follow_production_paths` exercises cache reuse and invalidation through ordinary and diagnostic classification, including a temporary database override and a TMPDIR covering the usual state directory. Complete.
- **TRF-001** — 1. **HOST** jobs of different projects pass one coordinator queue: `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`, `traffic_python_tests::python_then_cargo_one_test_slot`; 2. **HOST** jobs of two vendors pass the same queue: recorded Claude Code and Cursor events through the built hook, one Build slot, both arrival orders, `traffic_bun_scripts::agent_hooks_claude_first_one_build_slot` and `traffic_bun_scripts::agent_hooks_cursor_first_one_build_slot`. Negotiated scheduling also uses known vendor identity, subject to the mixed-attribution boundary in TRF-013 item 2. The Codex adapter is tested separately under AT-TRF-01 item 2. Complete.
- **TRF-002** — 1. **HOST** each class has its own window: arc-traffic `policy::direct_classes_have_independent_windows_and_fixed_reservations`, arc-traffic `script_policy::all_script_classes_use_their_existing_or_distinct_windows`, and against a real daemon `traffic_cli::protocol::protocol_admission_enforces_windows_budget_fifo_and_bypass`; 2. **HOST** of two real commands of one class one runs and the other waits: BUILD `traffic_cli::measurement::two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full`, TEST `traffic_python_tests::python_then_cargo_one_test_slot`, TYPECHECK arc-desktop `traffic_bun_scripts::registered_bridge_two_typechecks_one_typecheck_slot`. Complete.
- **TRF-003** — 1. **HOST** classes with free windows still wait on the shared CPU budget; 2. **HOST** and on the shared memory budget. Both: `traffic_cli::diagnostics::persisted_mixed_tests_wait_for_independent_cpu_and_memory_budgets`; policy arithmetic in arc-traffic `script_policy::typecheck_window_is_independent_but_cpu_and_memory_are_global`. Complete.
- **TRF-004** — 1. **HOST** a grant and its queue, permit and audit rows commit or roll back together (arc-storage `memory_pressure::admission::audit_failure_rolls_back_permit_queue_and_policy_state_together`), and a forced daemon death before a commit leaves no partial state (`managed_exec::crash_recovery::forced_daemon_death_before_commit_rolls_back_and_integrity_ok`); 2. **HOST** a repeated or retried request for one job never reserves twice: `traffic_cli::protocol::lost_grant_and_completion_acknowledgements_are_idempotent`, `managed_exec::protocol::retries_response_loss_concurrent_claim_and_completion_are_idempotent`, `traffic_cli::semantics::bun_lost_grant_attach_and_completion_replies_reuse_one_permit`. Complete.
- **TRF-005** — 1. **HOST** stdout and stderr bytes of a managed job are passed through unchanged; 2. **HOST** its exit code is the wrapper's. Both: `managed_exec::cli::exact_native_argv_environment_cwd_streams_and_exit17_match_direct_execution`, `traffic_cli::semantics::scheduled_test_and_lint_preserve_native_streams_and_admission`, `traffic_python_tests::native_python_execution_semantics`. Complete.
- **TRF-006** — 1. **HOST** `gh workflow run build.yml` through the installed hook is REMOTE_CI and takes no queue entry or reservation while a Build permit is held: `managed_exec::capture_integration::closing_exec::installed_claude_hook_executes_same_remote_child_with_held_build_permit`; 2. **HOST** the other named remote triggers (git push, GitLab dispatch, gh queries) take none: `managed_exec::capture_integration::closing_locality::proven_remote_cases_never_classify_local_on_either_route`, `managed_exec::capture_integration::closing_locality::gitlab_explicit_public_endpoint_and_unresolved_controls_on_both_routes`; 3. **HOST** in a mixed command only the local stage is admitted: `managed_exec::capture_integration::closing_exec::stages::mixed_bun_stages_via_hook`, `managed_exec::capture_integration::closing_shell::stages::mixed_bun_stages_via_exec`; 4. **HOST** a build on a remote Docker builder takes no local permit: `managed_exec::capture_endpoints::held::selected_remote_buildx_bypasses_held_build_permit_and_runs_once`. This is the finite set of DET-005, AT-TRF-02, AT-TRF-04 and AT-TRF-12, with offline stubs; no live dispatch is claimed. Complete.
- **TRF-007** — 1. **HOST** with no daemon reachable a new command runs once, unchanged: `agent_test_journey::at_trf_06_installed_hook_cargo_test_fails_open_exactly_once`, `managed_exec::fail_open::outages_preserve_native_bytes_exit17_one_invocation_budget_and_no_replay`; 2. **HOST** a daemon stop or kill leaves a running managed child running, and the restart reconciles it without replay: `managed_exec::cli::daemon_shutdown_and_crash_preserve_child_and_restart_reconciles_without_replay`. Complete.
- **TRF-008** — 1. **HOST** a wrapper started inside a managed job takes no second reservation: `traffic_cli::semantics::cargo_and_bun_nested_jobs_reuse_the_parent_permit_in_both_directions`, `agent_test_journey::at_trf_05_nested_hook_test_shares_the_root_test_permit`, arc-cli `job_accounting::lineage::nested_wrappers_resolve_one_canonical_root_across_scheduled_and_lifecycle_modes`. Complete.
- **TRF-009** — 1. **HOST** a running job is re-identified after a restart and not run again: `managed_exec::cli::daemon_shutdown_and_crash_preserve_child_and_restart_reconciles_without_replay`, `traffic_cli::recovery::nested_real_cargo_reuses_lineage_and_restart_keeps_the_active_child`; 2. **HOST** a queued job survives a restart and starts once: `traffic_cli::recovery::bun_restart::real_bun_queued_and_running_jobs_survive_daemon_restart`; 3. **HOST** the grant of a gone owner or child is reconciled: `traffic_cli::recovery::restart_recovers_gone_owner_and_child_without_replaying_work`, `traffic_cli::unattached::restart_retains_unknown_child_until_configured_grace_then_logs_release`; 4. **HOST** a restart into a newer daemon that migrates the schema keeps an active permit and its running job (§9.9, daemon upgrade): `traffic_resilience::restart::trf_009_schema_migrating_restart_keeps_the_active_permit_and_running_job`. The daemon stops with `arcctl exec -- cargo build` RUNNING and holding the one Build permit; the database is stepped back to schema version 7 (migration 0008 undone, read as `UpgradeRequired`); the current daemon binary migrates it to 8 at start. The same permit stays ACTIVE, the job is RUNNING with the same PID and start time and `arcctl job status` shows `running`, the stub started once, and the permit is released once when the child exits. Complete.
- **TRF-013** — 1. **HOST** one project’s 100 queued jobs do not starve another project’s one: `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`; 2. **HOST** the same bound between vendors (§9.6): `project_fairness::phase1_fairness::trf_013_item_2_vendor_bound` covers 100-to-one same- and cross-project known-vendor queues; `trf_013_unknown_fifo_vendor_and_project_bounds_compose` covers the operator-ruled mixed-attribution exception; 3. **HOST** verified foreground generally precedes agent background: `project_fairness::phase1_fairness::trf_013_item_3_verified_foreground` and `trf_013_unknown_signal_barrier_before_foreground_other_project_turn`; 4. **HOST** bounded short-job preference with aging: `project_fairness::phase1_fairness::trf_013_item_4_aging`; 5. **HOST** bounded backfilling behind an oversized request: `project_fairness::phase1_fairness::trf_013_item_5_backfill`. Complete. The post-ruling runner passed all four named item tests and the controls; a later runner passed its gates on its tested input. The runner must validate this subsequent delivery. See [integration assessment](#phase-1-fairness-and-savings-integration-assessment).
- **TRF-015** — 1. **HOST** each job's queue, grant and terminal facts are recorded and read through SQLite and the CLI: `traffic_cli::terminal_outcomes::scheduled_exit_17_persists_failed_across_restart`, `traffic_cli::status::status_identifies_a_retained_live_child_as_running`; 2. **HOST** the reason of the last decision is recorded and readable: budget waits `traffic_cli::diagnostics::persisted_mixed_tests_wait_for_independent_cpu_and_memory_budgets`, reuse `agent_test_journey::at_trf_05_nested_hook_test_shares_the_root_test_permit`, fair turn `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`; 3. **HOST** the sequence of a job's decisions, not only the last one, and its expected schedule are readable: `traffic_policy::trf_015_job_diagnostics_reads_every_decision_in_order_and_schedule` (every recorded decision in order, `Queue position: N of M` while queued, `Expected schedule: unknown` when no time is derivable), `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit` (a start-rate hold reads `start_rate` with `Expected schedule: start-rate token at <ms>`, and the grant follows that time in daemon state). Complete.
- **TRF-018** — 1. **HOST** cancelling a queued job leaves zero starts and no permit: `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job` (97 cancelled), `traffic_cli::robustness::killed_queued_wrapper_does_not_leave_notice_pipe_open`; 2. **HOST** a signal to the wrapper reaches the child and the native signal status is returned: `traffic_cli::semantics::scheduled_child_signal_is_returned_as_native_signal_status`, `managed_exec::cli::wrapper_directed_signal_preserves_native_signal_status_and_no_second_child`; 3. **HOST** terminal stop, continue and foreground signals match a direct child: `managed_exec::pipeline::native_foreground_pipeline_input_signals_stop_resume_and_exit17`, `managed_exec::terminal::native_pty_foreground_input_modes_and_terminal_signals_match_direct_child`. Complete.
- **MTR-001** — 1. **HOST** the running daemon samples memory pressure and the free space of its filesystem, read through built `arcctl meter snapshot`: `worker_runtime::meter_partial::partial_native_failures_preserve_available_fields_cli_health_and_jobs`; 2. **HOST** host CPU utilization and available memory are read as values from the real daemon through the CLI: `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings`; 3. **HOST** disk pressure is judged during real writes and bracketed against native filesystem observations: `meter_readings::mtr_001_disk_pressure_during_real_write_workload` (observed Normal, not a low-capacity condition). Complete.
- **MTR-002** — 1. **HOST** a managed job's child is bound by PID, start token and boot identity: `managed_exec::protocol::identity_mismatch_missing_and_restart_never_invent_an_exit`, `managed_exec::current_user_ownership::built_cli_current_user_socket_and_job_ownership`; 2. **HOST** the job's process group and descendants are attributed to it: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (an unwaited grandchild in the job's process group is in `resource_samples` under the job across at least two samples; a process outside the tree and a recycled identity are never attributed). Complete.
- **MTR-003** — 1. **HOST** a job's CPU core-seconds, run duration and exit status are recorded and agree across SQLite, CLI and the registered bridge: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`, arc-cli `job_summary::summary_json_correlates_the_job_and_preserves_queue_zero_and_unknown_states`; 2. **HOST** CPU time of descendants the wrapper does not wait for is included: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (`process_tree.cpu_core_seconds` is the waited rusage plus the unwaited grandchild's sampled CPU and exceeds the waited total); 3. **EXTERNAL** the same on other platforms. Blocked; only item 3 remains.
- **MTR-004** — 1. **HOST** usage is aggregated by vendor from recorded jobs; 2. **HOST** usage is aggregated by project: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` (recorded Claude Code and Cursor events through the installed hook, a direct `arcctl exec` job and a gh REMOTE_CI job in two projects; `arcctl meter summary --by vendor` and `--by project` equal an independent SQLite recompute). Complete.
- **MTR-005** — 1. **HOST** queue wait and run time are separate recorded values, and waiting does not lengthen the run interval: arc-desktop `job_meter_acceptance::lifecycle::real_queue_wait_is_separate_from_monotonic_running_duration`, arc-cli `job_accounting::queued_wait_does_not_inflate_the_native_run_interval`, arc-cli `job_summary::summary_json_correlates_the_job_and_preserves_queue_zero_and_unknown_states`. Complete.
- **MTR-006** — 1. **HOST** the daemon's own CPU time is measured: `phase0_targets::nfr_001_idle_daemon_cpu_below_half_percent_of_one_core`; 2. **HOST** its own RSS is measured, externally in `bounded::native_probe_then_full_100000_attempt_workload` and by the daemon in its Meter snapshot in `worker_runtime::meter_partial::partial_native_failures_preserve_available_fields_cli_health_and_jobs`. Complete.
- **MTR-007** — 1. **HOST** CPU used by a process whose agent ownership cannot be established is counted as Unattributed, not under a vendor. `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` observes an outside fixture's native CPU as Unattributed. Complete.
- **MTR-008** — 1. **HOST** a remote job takes no local reservation and only its local CLI is metered: `managed_exec::capture_integration::held::gh_and_buildx_same_execution_bypass_held_permit_and_buildx_cli_is_metered`; 2. **HOST** remote runner usage is excluded from local usage totals: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` (the REMOTE_CI job is counted only under `remote`, with CPU `null` and reason `not_metered_locally`, and the local totals equal the three local jobs). Complete.
- **MTR-009** — 1. **HOST** read and write I/O bytes of a job's processes are recorded; 2. **HOST** cumulative disk bytes written are recorded: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (per-process `disk_read_bytes` and `disk_write_bytes` rows, and the report's sums of each process's last cumulative reading; written bytes are at least the 4 MiB the grandchild wrote and read bytes at least the 4 MiB it read back uncached). Complete.
- **MTR-014** — 1. **HOST** raw samples are rolled up to minute, hour and day aggregates and then deleted; 2. **HOST** stored Meter records expire on the daemon's own schedule: `traffic_policy::mtr_014_raw_samples_roll_up_then_delete_and_rows_stay_bounded` (raw samples seeded older and newer than 72 h before the daemon starts; its own schedule writes the exact minute, hour and day sums, deletes the old raw rows in the same transaction and expires a stored Meter record), with arc-storage `job_meter_native_retention::real_native_measurement_obeys_ninety_day_boundary_without_resurrection` as support. Complete.
- **MTR-015** — 1. **HOST** job reports carry completeness and missing-coverage flags: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`, arc-cli `job_accounting::lineage::unverified_lineage_is_non_additive_and_caller_environment_does_not_create_ownership`; 2. **HOST** host readings carry availability, never a silent zero: `worker_runtime::meter_partial::partial_native_failures_preserve_available_fields_cli_health_and_jobs`; 3. **HOST** quality flags on the metrics not yet recorded (I/O, disk written, per-vendor totals): `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths`. An unwaited CPU burner was absent from every daemon sample while the legacy tree was complete and waited CPU was below the sampled root; individual and project CPU were correctly partial. Complete.
- **MTR-018** — 1. **HOST** `arcctl meter summary --job <ID> --json`: arc-cli `job_summary::summary_json_correlates_the_job_and_preserves_queue_zero_and_unknown_states`; 2. **HOST** `arcctl meter snapshot --json`: arc-cli `meter::successful_json_snapshot_and_old_daemon_errors_are_typed_and_private`, `worker_runtime::meter_partial::partial_native_failures_preserve_available_fields_cli_health_and_jobs`; 3. **HOST** JSON summaries by vendor, project and period: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` (`arcctl meter summary --by vendor|project|period --json` in hour and day buckets over an explicit range). Complete.
- **POL-001** — 1. **HOST** the default policy is conservative: one slot per class and fixed CPU and memory budgets, `traffic_cli::measurement::two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full`, `traffic_cli::diagnostics::persisted_mixed_tests_wait_for_independent_cpu_and_memory_budgets`; 2. **HOST** the remaining initial policy (start-rate limit, per-class estimates) starts conservative: `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit` (an unconfigured daemon reports every class at 120 starts per minute with a burst of 120, which never allows more than the window of one and bounds a start storm to two per second per class, with its default CPU and memory estimates, and the start-rate switch on). Complete.
- **POL-003** — 1. **HOST** a fresh Critical memory reading holds every supported class although slots are free (arc-storage `memory_pressure::admission::every_supported_class_holds_with_free_slots_and_duplicate_polls_do_not_append`), and the CLI tells current pressure from the last recorded decision (arc-cli `memory_pressure::status_reads::cli_status_distinguishes_current_pressure_from_last_recorded_decision_and_l0`); the reading is injected, at storage and CLI level; 2. **EXTERNAL** a Critical event raised by the OS itself holds admission. Not run or claimed: it needs a host whose memory the run may exhaust, or administrator rights to simulate OS pressure (HOST until the [owner reclassification](#owner-reclassification-of-the-last-four-partial-rows)); 3. **EXTERNAL** pressure sources of other platforms. Blocked; items 2 and 3 remain.
- **POL-004** — 1. **HOST** memory-admission decisions are stored with the grant in one transaction and read back as the last recorded decision: arc-storage `memory_pressure::admission::audit_failure_rolls_back_permit_queue_and_policy_state_together`, arc-cli `memory_pressure::status_reads::cli_status_distinguishes_current_pressure_from_last_recorded_decision_and_l0`; 2. **HOST** window, budget and fairness decisions are stored with their reason: `traffic_cli::diagnostics::persisted_mixed_tests_wait_for_independent_cpu_and_memory_budgets`, `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`; 3. **HOST** every other policy change (windows, learned values) is audited: `traffic_policy::pol_004_every_policy_change_writes_before_and_after_audit` (`policy.set_switch`, `daemon.pause` and `daemon.resume` each write one `audit_events` row with before and after values for the policy enable state, and a daemon started with a changed configuration writes one row covering class windows, per-class estimates, budgets and start-rate settings). Windows and budgets change only at daemon startup; class windows and the memory budget have no setting at this snapshot and are recorded unchanged. No learned value exists at this snapshot, so none is audited or claimed. Complete.
- **NFR-009** — 1. **HOST** deterministic faults (lost replies, retries, forged lineage, failed spawn) never duplicate or lose a permit: `traffic_cli::protocol::lost_grant_and_completion_acknowledgements_are_idempotent`, `traffic_cli::recovery::replay_forged_lineage_cancellation_and_spawn_failure_preserve_one_permit`, `traffic_cli::terminal_outcomes::failed_completion_retry_releases_one_permit`; 2. **HOST** the randomized fault test the SRS names: `traffic_resilience::faults::nfr_009_seeded_fault_interleavings_never_duplicate_or_lose_a_permit`. Seeds 1, 3, 5 and 7 each drive a pseudo-random interleaving, over up to four wrappers of BUILD, TEST and LINT, of the retried request, lost reply, wrapper killed while queued, wrapper killed while running, failed spawn and daemon kill and restart, through built `arcctl exec`, the existing fault proxy of `managed_exec` and the socket; every fault kind acts on a job in every seed. After every step and at the end SQLite shows no window exceeded, no job with two permits, no released grant changed again and no permit disappeared, no ACTIVE permit without a live owner after reconciliation and no stub started twice, and the final active count is 0. A failure prints its seed. Complete.
- **NFR-012** — 1. **HOST** measured values carry completeness labels: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`; 2. **HOST** Proven, Estimated and Unattributed usage of native processes are shown separately. `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` observes all three classes separately. Complete.
- **NFR-023** — 1. **HOST** over a long run raw metric sampling does not grow the database without bound: `traffic_policy::mtr_014_raw_samples_roll_up_then_delete_and_rows_stay_bounded` (raw and rollup row counts stay bounded across three seeded batches older than 72 h, each started daemon rolling up and deleting them). Not a long-run soak. Complete.

### Acceptance tests

- **AT-TRF-01** — 1. **HOST** two vendors' hook events (recorded Claude Code and Cursor events for `cargo build` and `bun run build`, through the built hook) pass one coordinator; at most one Build runs and the later one starts after the release: `traffic_bun_scripts::agent_hooks_claude_first_one_build_slot`, `traffic_bun_scripts::agent_hooks_cursor_first_one_build_slot`; 2. **HOST** the Codex hook the SRS names: `agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot` (installed Claude/Codex hooks, both orders, one real daemon and offline children; no live vendor session). Complete.
- **AT-TRF-07** — 1. **HOST** a real Test command that exits 17 with stderr keeps its stderr and the wrapper exits 17: `traffic_python_tests::native_python_execution_semantics`, `managed_exec::cli::exact_native_argv_environment_cwd_streams_and_exit17_match_direct_execution`; 2. **HOST** the job is recorded FAILED: `traffic_cli::terminal_outcomes::scheduled_exit_17_persists_failed_across_restart`. Complete.
- **AT-TRF-09** — 1. **HOST** a vendor adapter redelivers a PreToolUse event with the same `tool_call_id` and one job is created: `hook_event_identity::at_trf_09_redelivered_claude_event_creates_one_job_and_one_permit` and `hook_event_identity::at_trf_09_redelivered_cursor_event_creates_one_job_and_one_permit`. For the recorded Claude Code 2.1.327 payload and the recorded Cursor preToolUse payload, the installed hook receives the event twice and returns the same keyed command (`hook-exec --arc-event <key> -- cargo build`) both times; neither raw id appears in the command, SQLite or any stream. Both commands run against a real daemon with Build window 1 and an offline stub: SQLite holds one job, one queue entry and one permit for the key, permit high-water is 1, the redelivery runs to its end while the first holds the permit, with no `QUEUED` notice, no other ARC text and no admission decision of its own, each execution ran its stub once with unchanged arguments, cwd, environment, streams and exit status, the redelivery is recorded on the existing job, and the permit is released once. Controls: `hook_event_identity::at_trf_09_distinct_tool_use_ids_create_two_jobs`, `hook_event_identity::at_trf_09_redelivered_event_fails_open_without_a_daemon` and `hook_event_identity::at_trf_09_a_daemon_that_does_not_advertise_receives_no_key`. A live vendor redelivery is not claimed; 2. **HOST** a repeated request for one job identity reserves once: `managed_exec::protocol::retries_response_loss_concurrent_claim_and_completion_are_idempotent`, `traffic_cli::protocol::lost_grant_and_completion_acknowledgements_are_idempotent`. Complete.
- **AT-TRF-10** — 1. **HOST** a managed job runs through a daemon kill and restart; its PID and start time are checked, it is not run again and it is RUNNING afterwards: `managed_exec::cli::daemon_shutdown_and_crash_preserve_child_and_restart_reconciles_without_replay`; 2. **HOST** a scheduled job holding its permit keeps one ACTIVE permit and one start through a daemon stop and restart: `traffic_cli::recovery::nested_real_cargo_reuses_lineage_and_restart_keeps_the_active_child`; 3. **HOST** item 2 across a forced kill of the daemon: `traffic_resilience::restart::at_trf_10_forced_daemon_kill_keeps_one_active_permit_and_one_start`, the TRF-009 item 4 fixture with `SIGKILL` instead of the schema step: one ACTIVE permit, one start, PID and start time rechecked, no replay. Every earlier scheduled restart test used `SIGTERM`. Complete.
- **AT-MTR-01** — 1. **HOST** a managed job of two workers for about ten seconds is recorded in CPU core-seconds, within tolerance of an independent `getrusage` reference, on SQLite, CLI and the registered bridge; 2. **HOST** core-seconds are a metric of the job, distinct from the host CPU percentage of the separate snapshot read. Both: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`. The rendered dashboard is not part of this evidence. Complete.
- **AT-MTR-02** — 1. **HOST** after a build writes and deletes a large file, Disk Written shows the cumulative bytes; 2. **HOST** Current Footprint shows what remains, as a different value. `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths` observes a queued and granted BUILD, cumulative written bytes and remaining allocated footprint; overlapping replays preserve the original readings. It also kills an observer after its directory is captured, observes recovery release its permit and a successor change the directory, then confirms the late walk saw that change and the late completion leaves the original reading unavailable. Complete.
- **AT-MTR-03** — 1. **HOST** CPU used by a process of unknown agent ownership is not counted under a vendor and is shown as Unattributed. `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` observes an outside fixture as Unattributed and under no vendor. Complete.

### Product decisions, goals, architecture, metrics and risks

- **DEC-010** — 1. **HOST** current and cumulative usage are distinct values: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`; 2. **HOST** cost per vendor: `usage_summary::phase1_vendor_resources::dec_010_item_2_vendor_cost`; 3. **HOST** savings estimates labelled as estimates: `managed_exec::phase1_savings::usage_summary::phase1_savings::dec_010_item_3_estimate` covers the matched comparison and controls. Complete. The post-ruling runner passed both named item tests and the registered presentation cases; a later runner passed its gates on its tested input. The runner must validate this subsequent delivery. See [integration assessment](#phase-1-fairness-and-savings-integration-assessment).
- **DEC-013** — 1. **HOST** class windows: `traffic_cli::measurement::two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full`; 2. **HOST** resource reservation: `traffic_cli::diagnostics::persisted_mixed_tests_wait_for_independent_cpu_and_memory_budgets`; 3. **HOST** fairness between projects: `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`; 4. **HOST** start-rate control (§9.4): `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit` (a Build bucket of one token per 5 s set through the startup Traffic configuration holds the next build QUEUED with a free window, then its own poll is granted once after the token time with one permit and one start; no elapsed-time assertion). Fairness beyond projects is TRF-013. Complete.
- **G-01** — 1. **HOST** CPU, duration and outcome per job: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`; 2. **HOST** uncertain values are marked: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces` (`partial`, `unobserved_descendants`); 3. **HOST** usage per vendor, session and project: `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths`, `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs`; 4. **HOST** RAM and disk per job: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`. Complete.
- **ADR-003** — 1. **HOST** SQLite WAL state survives a forced daemon death: `managed_exec::crash_recovery::forced_daemon_death_after_commit_survives_and_integrity_ok`; 2. **HOST** each of the 19 SRS §19.1 event classes `daemon.started`, `daemon.stopped`, `adapter.detected`, `adapter.unhealthy`, `session.opened`, `session.closed`, `job.classified`, `job.queued`, `job.admitted`, `job.completed`, `job.failed`, `resource.pressure`, `policy.changed`, `gc.candidate.found`, `gc.candidate.protected`, `gc.delete.started`, `gc.delete.completed`, `gc.delete.failed` and `security.denied` is appended to the append-only audit by a product route, and prior rows stay unchanged across later activity and daemon restart: the per-class tests and restart tests listed in the [event-audit integration](#phase-1-event-audit-integration), all passed by the runner; 3. **HOST** periodic aggregation: `traffic_policy::r_014_scheduled_rollups_progress_during_sustained_load` and `traffic_policy::mtr_014_raw_samples_roll_up_then_delete_and_rows_stay_bounded`. Complete.
- **ADR-014** — 1. **HOST** a retried request with one job identity is idempotent: `managed_exec::protocol::retries_response_loss_concurrent_claim_and_completion_are_idempotent`; 2. **HOST** a redelivered vendor hook event is deduplicated by its event key (AT-TRF-09 item 1): `hook_event_identity::at_trf_09_redelivered_claude_event_creates_one_job_and_one_permit`, `hook_event_identity::at_trf_09_redelivered_cursor_event_creates_one_job_and_one_permit`. The key is the domain-separated SHA-256 of (adapter, `session_id`, `tool_use_id`, phase), stored in `job_lifecycle.event_key` under a partial UNIQUE index (migration 0008); each duplicate is one `HOOK_EVENT_DUPLICATE` audit row on the existing job. Complete.
- **MET-001** — 1. **HOST** `host.cpu.utilization` is read as a value from the real daemon: `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings`. Built `arcctl meter snapshot --json` is read from a real daemon while one `arcctl exec -- cargo build` stub is held RUNNING. The value is read at least three samples after the test's first read (from `sequence`, not a sleep), is Available in percent, lies in 0 to 100, and its busy and idle shares of the reported interval do not exceed the busy and idle ticks the test counts over a window that contains that interval. Tolerance 8 ticks per logical CPU; worst deviation 0 ticks; observed 59.3% to 97.8% (Actor-measured, 5 runs, one macOS arm64 host, debug build). Complete.
- **MET-002** — 1. **HOST** a root process's CPU is observed: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`; 2. **HOST** `proc.cpu.utilization` in core-percent per process: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (`resource_samples.cpu_core_percent` equals the CPU-time growth over the wall interval of consecutive samples of one process, 100 = one core, null on a first sample). Complete.
- **MET-003** — 1. **HOST** `job.cpu.core_seconds` of the waited root and descendants: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`; 2. **HOST** descendants that are not waited for: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (`unwaited_cpu_core_seconds` holds the grandchild's sampled CPU and the job total exceeds the waited rusage). Complete.
- **MET-004** — 1. **HOST** the daemon's RSS is read: `worker_runtime::meter_partial::partial_native_failures_preserve_available_fields_cli_health_and_jobs`, `bounded::native_probe_then_full_100000_attempt_workload`; 2. **HOST** `proc.memory.rss_bytes` of a job's processes: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (per-process `rss_bytes` rows for the root and the memory-holding grandchild; a grandchild row reads at least the 48 MiB it holds). Complete.
- **MET-005** — 1. **HOST** `job.memory.peak_bytes` of a job: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (`process_tree.memory_peak_bytes` is the highest RSS summed over one sample, at least the grandchild's RSS reading and at least the 48 MiB it holds). Complete.
- **MET-006** — 1. **HOST** `host.memory.available_bytes` as a value from the real daemon: `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings`. The value is Available in bytes, lies inside the test's own OS readings taken before and after that sample within the tolerance, and never exceeds physical memory. Tolerance 64 MiB; worst deviation 1,982,464 bytes; observed 2.95 to 3.24 GB (Actor-measured, 5 runs, one macOS arm64 host, debug build). Complete.
- **MET-007** — 1. **HOST** `host.memory.pressure` is read from the OS by the daemon: `worker_runtime::meter_partial::partial_native_failures_preserve_available_fields_cli_health_and_jobs`; 2. **EXTERNAL** a Warning or Critical level raised by the OS. Not run or claimed, for the reason given under POL-003 item 2 (HOST until the [owner reclassification](#owner-reclassification-of-the-last-four-partial-rows)). Blocked; only item 2 remains.
- **MET-008** — 1. **HOST** `host.swap.used_bytes` as a value from the real daemon: `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings`. The value is Available in bytes, lies inside the test's own readings before and after that sample within the tolerance, and never exceeds total swap. Tolerance 16 MiB; worst deviation 0 bytes; observed 11.163 to 11.172 GB (Actor-measured, 5 runs, one macOS arm64 host, debug build). Swap did not change inside any window, so the tolerance was not stressed. Complete.
- **MET-009** — 1. **HOST** `proc.io.read_bytes`: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (per-process `disk_read_bytes`, summed into `process_tree.disk_read_bytes`; the grandchild's reading and the report are each at least the 4 MiB it read back uncached). Complete.
- **MET-010** — 1. **HOST** `proc.io.write_bytes`: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` (per-process `disk_write_bytes`; the grandchild's reading is at least the bytes it wrote). Complete.
- **MET-013** — 1. **HOST** a job's run time is recorded in seconds on every surface: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`; 2. **HOST** the named `job.duration_ms` projection: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` (each group's `job.duration_ms` equals the recorded `run_elapsed` of its job's Meter report; a job whose best-effort report was not recorded reads `null` with `no_recorded_report`, and at least one report is required). Complete.
- **MET-014** — 1. **HOST** `job.queue_wait`, QUEUED to RESERVED, is recorded apart from run time: arc-desktop `job_meter_acceptance::lifecycle::real_queue_wait_is_separate_from_monotonic_running_duration`, arc-desktop `job_meter_acceptance::queue::production_queue_accounting_reconciles_all_surfaces`. Complete.
- **MET-015** — 1. **HOST** a job's class and outcome are recorded: `traffic_cli::terminal_outcomes::scheduled_exit_17_persists_failed_across_restart`; 2. **HOST** `job.count` by class and outcome: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` (`by_class_outcome` per group, local and remote, equals the SQLite recompute). Complete.
- **MET-016** — 1. **HOST** the number of active permits is recorded and returns to zero: high-water 1 then 0 in `agent_test_journey::at_trf_05_nested_hook_test_shares_the_root_test_permit`, and 1 held, then 0, in `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job`. Complete.
- **MET-017** — 1. **HOST** queued entries are recorded and counted from daemon state: `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job` (101 queued); 2. **HOST** `traffic.queue.depth` as a reported metric: `usage_summary::met_017_snapshot_reports_traffic_queue_depth_while_build_permit_is_held` (`arcctl meter snapshot --json` reports `traffic.queue_depth` 2 while a held Build permit keeps two requests QUEUED, equal to SQLite, and 0 after release; a protocol-1 read stays v1). Complete.
- **MET-024** — 1. **HOST** the daemon's CPU time is measured from the OS: `phase0_targets::nfr_001_idle_daemon_cpu_below_half_percent_of_one_core`; 2. **HOST** `arc.daemon.cpu.core_seconds` as reported by the daemon is checked against it: `meter_readings::met_daemon_cpu_seconds_and_peak_memory_agree_with_os_readings`. Each reported value is Available in core-seconds, never decreases, and lies between the kernel's CPU time for the daemon process (`proc_pidinfo`) read before and after that sample. Tolerance 10,000 ns (microsecond truncation); worst deviation 0 ns; observed 0.054 to 0.070 core·s (Actor-measured, 5 runs, one macOS arm64 host, debug build). Complete.
- **MET-025** — 1. **HOST** the daemon's RSS and lifetime peak are measured from the OS: `bounded::native_probe_then_full_100000_attempt_workload`; 2. **HOST** `arc.daemon.memory.peak_bytes` as reported by the daemon is checked against it: `meter_readings::met_daemon_cpu_seconds_and_peak_memory_agree_with_os_readings`. The reported peak is Available in bytes, is never below the reported RSS, never decreases across snapshots and never exceeds the OS lifetime peak of the daemon process read by `wait4` at stop. The reported peak is a running maximum of the daemon's own RSS samples, so no two-sided tolerance applies; worst deviation 0 bytes; observed 8.44 to 12.34 MB, 114,688 to 131,072 bytes below the OS lifetime peak (Actor-measured, 5 runs, one macOS arm64 host, debug build). In the Actor's runs the peak equalled RSS in every snapshot; in this integration's run it lay 2,195,456 bytes above RSS for three snapshots, so a peak above current RSS was exercised. Complete.
- **MET-026** — 1. **HOST** `arc.hook.overhead_ms` is recorded by the product: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` (the installed hook's own measured time is stored on the Claude Code and Cursor jobs as written by the hook, non-negative, and absent for the direct and gh jobs). Its basis is the hook process's own time, not the NFR-003 end-to-end figure that `phase0_targets::nfr_003_installed_hook_bypass_p95_overhead_within_50_ms` measures from outside. Complete.
- **MET-027** — 1. **HOST** `attribution.unattributed_ratio` is computed from native processes. `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` compares the ratio with the native snapshot's own total. Complete.
- **R-003** — 1. **HOST** the hook answers at once and never waits in a queue, also while the window is full: `phase0_targets::nfr_003_installed_hook_bypass_p95_overhead_within_50_ms`, `agent_test_journey::at_trf_05_nested_hook_test_shares_the_root_test_permit`; 2. **HOST** the wait happens in the managed process the hook returned: `managed_exec::capture_integration::closing_exec::stages::mixed_bun_stages_via_hook`, `managed_exec::capture_integration::closing_locality::local_container::local_container_buildx_via_hook_exec`; 3. **HOST** a failed hook or an unreachable daemon blocks nothing: `agent_test_journey::at_trf_06_installed_hook_cargo_test_fails_open_exactly_once`; 4. **EXTERNAL** a queued wait observed against a live vendor's tool timeout. Blocked; only item 4 remains.
- **R-005** — 1. **HOST** job CPU reports state their basis, scope and completeness: arc-desktop `job_meter_acceptance::calibration::at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces`; 2. **HOST** Unattributed usage is shown: `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed`; 3. **HOST** each CPU, memory, I/O and disk-written value carries its OS quality flag: `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths`. Complete.
- **R-014** — 1. **HOST** one writer stays correct under backlog and a busy database: `traffic_cli::robustness::queued_cli_waits_through_real_sqlite_busy_then_starts_after_release`, `project_fairness::at_trf_08_project_b_is_granted_after_at_most_one_project_a_job` (101 waiters, zero DB rejections); 2. **HOST** event coalescing: `traffic_policy::r_014_slow_consumer_coalesces_latest_and_retains_audit`; 3. **HOST** rollups under sustained load: `traffic_policy::r_014_scheduled_rollups_progress_during_sustained_load`. Complete.

## Phase 2 detector catalogue

Finite closing lists for DET-003, DEC-011, DET-010, DET-013 and DET-015,
written by the contract task of the Phase 2 detector-catalogue cycle; the
seam is recorded in
[contract.md](../../.arc-verify/phase-2-detector-catalogue/contract.md).
Each list is derived only from the SRS lines it cites. `HOST` means this host
can test the case; `EXTERNAL` means it needs a measurement this host cannot
make. A case counts only with its named passing test. Unless a crate is
named, a test is an `arc-daemon` target that classifies through built
`arcctl classify` against a real daemon; each catalogue test also checks
`arcctl exec` on the same argv, and every named program is an offline stub
whose start record stays empty. Every lane case is also a labelled case in
its lane's `detector_corpus/lane_*.json` file, counted by
`detector_corpus::fixture_scope_misclassification_rate_is_zero`.

Rules. The expected class is the SRS §8.3 column; in the Lint/Typecheck
column only `tsc --noEmit`, `mypy` and `pyright` are TYPECHECK. Locality is
HOST_LOCAL and uncertainty NONE unless stated; an UNKNOWN is UNKNOWN/OBSERVE.
Reasons are the catalogue vocabulary (one per tool family and class). A
package-runner shorthand resolves through the existing script resolver and
keeps its existing reason. A product name maps to an invocation only where its
official documentation names one; Error Prone (a `javac` plugin) and the .NET
analyzers (run by the compiler during `dotnet build`) have no separate
invocation, return UNKNOWN/OBSERVE as any unregistered head does, and add no
case. The Gradle wildcards `./gradlew assemble*`, `bundle*` and `test*` are a
task-name prefix rule on `gradle` and `./gradlew`; the finite cases are task
names from the Android Gradle Plugin documentation.

Test names. Lane A target `detector_catalogue_native`, Lane B
`detector_catalogue_graphs`, Lane C `detector_catalogue_scripts`. Admission:
each lane's `admission_<class>_waits_for_a_held_permit_then_runs_once` per
class it introduces (A: build, test, lint; B: build, test, lint; C: build,
test, lint, typecheck), through built `arcctl exec` with an offline stub: zero
starts while a separate permit of that class is held, then exactly one start
with unchanged arguments, cwd, environment, streams and exit status, and the
permit released.

### DET-003 — tool-family recognition

Source: §8.7 L764 and the §8.3 catalogue rows L685-L693.

| # | Command (fixture) | Expected | Lane | Test |
|---|---|---|---|---|
| 1 | `bun run build` (script `bun build ./index.ts --outdir dist`) | BUILD BUN_SCRIPT_BUILD | existing | `traffic_bun_scripts::real_installed_tools_and_original_bun_scripts`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-bun-run-build`) |
| 2 | `npm run build` (script `vite build`) | BUILD BUN_SCRIPT_BUILD | C | `package_runner_shorthands_resolve_through_the_script_resolver` |
| 3 | `pnpm build` (script `vite build`) | BUILD BUN_SCRIPT_BUILD | C | same |
| 4 | `yarn build` (script `vite build`) | BUILD BUN_SCRIPT_BUILD | C | same |
| 5 | `vite build` | BUILD VITE_BUILD | C | `js_ts_tool_forms_classify_on_both_routes` |
| 6 | `webpack` | BUILD WEBPACK_BUILD | C | same |
| 7 | `esbuild src/index.ts --bundle --outdir=dist` | BUILD ESBUILD_BUILD | C | same |
| 8 | `tsup` | BUILD TSUP_BUILD | C | same |
| 9 | `bun test` | TEST BUN_TEST | existing | `traffic_bun_scripts::real_installed_tools_and_original_bun_scripts`; classify route `detector_catalogue_scripts::seam_bun_forms_classify_on_the_production_route`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-bun-test`) |
| 10 | `vitest run` (the non-watch `vitest`) | TEST VITEST_TEST | C | `js_ts_tool_forms_classify_on_both_routes` |
| 11 | `jest` | TEST JEST_TEST | C | same |
| 12 | `playwright test` | TEST PLAYWRIGHT_TEST | C | same |
| 13 | `cypress run` | TEST CYPRESS_TEST | C | same |
| 14 | `biome check` | LINT BIOME_LINT | C | same |
| 15 | `eslint .` | LINT ESLINT_LINT | C | same |
| 16 | `tsc --noEmit` | TYPECHECK TSC_NOEMIT | C | same |
| 17 | `oxlint` | LINT OXLINT_LINT | C | same |
| 18 | `python -m build` | BUILD PYTHON_BUILD | C | `python_tool_forms_classify_on_both_routes` |
| 19 | `uv build` | BUILD UV_BUILD | C | same |
| 20 | `poetry build` | BUILD POETRY_BUILD | C | same |
| 21 | `hatch build` | BUILD HATCH_BUILD | C | same |
| 22 | `pytest` | TEST PYTHON_PYTEST | existing | `traffic_python_tests::native_python_execution_semantics`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-pytest`) |
| 23 | `python -m unittest` | TEST PYTHON_UNITTEST | existing | `traffic_python_tests::native_python_execution_semantics`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-python-m-unittest`) |
| 24 | `tox` | TEST TOX_TEST | C | `python_tool_forms_classify_on_both_routes` |
| 25 | `nox` | TEST NOX_TEST | C | same |
| 26 | `ruff check .` | LINT RUFF_LINT | C | same |
| 27 | `mypy .` | TYPECHECK MYPY | C | same |
| 28 | `pyright` | TYPECHECK PYRIGHT | C | same |
| 29 | `pylint src` | LINT PYLINT_LINT | C | same |
| 30 | `cargo build` | BUILD CARGO_BUILD | existing | `traffic_cli::measurement::two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full` |
| 31 | `cargo check` | BUILD CARGO_CHECK | A | `remaining_cargo_forms_classify_on_both_routes` |
| 32 | `cargo doc` | BUILD CARGO_DOC | A | same |
| 33 | `cargo package` | BUILD CARGO_PACKAGE | A | same |
| 34 | `cargo test` | TEST CARGO_TEST | existing | `traffic_cli::semantics::scheduled_test_and_lint_preserve_native_streams_and_admission`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-cargo-test`) |
| 35 | `cargo nextest run` | TEST CARGO_NEXTEST | A | `remaining_cargo_forms_classify_on_both_routes` |
| 36 | `cargo clippy` | LINT CARGO_CLIPPY | existing | `traffic_cli::semantics::scheduled_test_and_lint_preserve_native_streams_and_admission`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-cargo-clippy`) |
| 37 | `cargo fmt --check` | LINT CARGO_FMT | existing | `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `local-cargo-fmt-check`) |
| 38 | `go build ./...` | BUILD GO_BUILD | existing | `traffic_native_tools::go_execution_semantics`; classify route `detector_catalogue_native::seam_registry_go_forms_classify_on_the_production_route`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-go-build`) |
| 39 | `go install ./...` | BUILD GO_INSTALL | A | `remaining_go_forms_classify_on_both_routes` |
| 40 | `go test ./...` | TEST GO_TEST | existing | as item 38; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-go-test`) |
| 41 | `gotestsum` | TEST GOTESTSUM_TEST | A | `remaining_go_forms_classify_on_both_routes` |
| 42 | `go vet ./...` | LINT GO_VET | existing | `traffic_native_tools::go_execution_semantics`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-go-vet`) |
| 43 | `golangci-lint run` | LINT GOLANGCI_LINT | A | `remaining_go_forms_classify_on_both_routes` |
| 44 | `staticcheck ./...` | LINT STATICCHECK_LINT | A | same |
| 45 | `gradle build` | BUILD GRADLE_BUILD | A | `gradle_and_gradlew_forms_classify_on_both_routes` |
| 46 | `mvn package` | BUILD MAVEN_BUILD | A | `maven_forms_classify_on_both_routes` |
| 47 | `mvn compile` | BUILD MAVEN_BUILD | A | same |
| 48 | `gradle test` | TEST GRADLE_TEST | A | `gradle_and_gradlew_forms_classify_on_both_routes` |
| 49 | `mvn test` | TEST MAVEN_TEST | A | `maven_forms_classify_on_both_routes` |
| 50 | Checkstyle: `gradle checkstyleMain` | LINT GRADLE_LINT | A | `gradle_and_gradlew_forms_classify_on_both_routes` |
| 51 | Checkstyle: `mvn checkstyle:check` | LINT MAVEN_LINT | A | `maven_forms_classify_on_both_routes` |
| 52 | SpotBugs: `gradle spotbugsMain` | LINT GRADLE_LINT | A | `gradle_and_gradlew_forms_classify_on_both_routes` |
| 53 | SpotBugs: `mvn spotbugs:check` | LINT MAVEN_LINT | A | `maven_forms_classify_on_both_routes` |
| 54 | `./gradlew assemble` | BUILD GRADLE_BUILD | A | `gradle_and_gradlew_forms_classify_on_both_routes` |
| 55 | `./gradlew assembleDebug` | BUILD GRADLE_BUILD | A | same |
| 56 | `./gradlew bundleRelease` | BUILD GRADLE_BUILD | A | same |
| 57 | `./gradlew compileKotlin` | BUILD GRADLE_BUILD | A | same |
| 58 | `./gradlew test` | TEST GRADLE_TEST | A | same |
| 59 | `./gradlew testDebugUnitTest` | TEST GRADLE_TEST | A | same |
| 60 | `./gradlew connectedAndroidTest` | TEST GRADLE_TEST | A | same |
| 61 | `detekt` | LINT DETEKT_LINT | A | `detekt_and_ktlint_forms_classify_on_both_routes` |
| 62 | `ktlint` | LINT KTLINT_LINT | A | same |
| 63 | Android Lint: `./gradlew lint` | LINT GRADLE_LINT | A | `gradle_and_gradlew_forms_classify_on_both_routes` |
| 64 | `xcodebuild build -scheme App` | BUILD XCODEBUILD_BUILD | A | `xcodebuild_swiftlint_and_swiftformat_forms_classify_on_both_routes` |
| 65 | `swift build` | BUILD SWIFT_BUILD | existing | `traffic_native_tools::swift_execution_semantics`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-swift-build`) |
| 66 | `xcodebuild test -scheme App` | TEST XCODEBUILD_TEST | A | `xcodebuild_swiftlint_and_swiftformat_forms_classify_on_both_routes` |
| 67 | `swift test` | TEST SWIFT_TEST | existing | `traffic_native_tools::swift_execution_semantics`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-swift-test`) |
| 68 | `swiftlint` | LINT SWIFTLINT_LINT | A | `xcodebuild_swiftlint_and_swiftformat_forms_classify_on_both_routes` |
| 69 | SwiftFormat lint: `swiftformat --lint .` | LINT SWIFTFORMAT_LINT | A | same |
| 70 | `cmake --build build` | BUILD CMAKE_BUILD | existing | `traffic_native_tools::cmake_execution_semantics`; classify route `detector_catalogue_graphs::seam_cmake_ctest_and_project_file_cache_on_the_production_route`; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-cmake-build`) |
| 71 | `ninja` | BUILD NINJA_BUILD | B | `c_and_cpp_tool_forms_classify_on_both_routes` |
| 72 | `make` (Makefile `all:` → `cmake --build build`, the default goal) | BUILD CMAKE_BUILD | B | `make_just_and_task_targets_trace_recipe_leaves_on_both_routes` |
| 73 | `meson compile -C builddir` | BUILD MESON_BUILD | B | `c_and_cpp_tool_forms_classify_on_both_routes` |
| 74 | `clang -c main.c -o main.o` | BUILD CLANG_BUILD | B | same |
| 75 | `gcc -c main.c -o main.o` | BUILD GCC_BUILD | B | same |
| 76 | `ctest` | TEST CTEST | existing | as item 70; classify route `detector_corpus::fixture_scope_misclassification_rate_is_zero` (case `existing-ctest`) |
| 77 | `make test` (Makefile `test:` → `ctest --test-dir build`) | TEST CTEST | B | `make_just_and_task_targets_trace_recipe_leaves_on_both_routes` |
| 78 | GoogleTest: an arbitrary binary `./build/unit_tests` | UNKNOWN UNRESOLVED_COMMAND | B | `c_and_cpp_tool_forms_classify_on_both_routes` |
| 79 | `clang-tidy main.c` | LINT CLANG_TIDY_LINT | B | same |
| 80 | `cppcheck src` | LINT CPPCHECK_LINT | B | same |
| 81 | `dotnet build` | BUILD DOTNET_BUILD | A | `dotnet_and_msbuild_forms_classify_on_both_routes` |
| 82 | `msbuild App.sln` | BUILD MSBUILD_BUILD | A | same |
| 83 | `dotnet publish` | BUILD DOTNET_BUILD | A | same |
| 84 | `dotnet test` | TEST DOTNET_TEST | A | same |
| 85 | `dotnet format --verify-no-changes` | LINT DOTNET_LINT | A | same |

All 85 cases are **HOST**. Item 60 is a classification case only: where an
attached device or emulator computes is not part of DET-003 recognition. No
case is EXTERNAL.

### DEC-011 — classification by executed tool and job kind

Source: §0 L95; related DET-001, DET-003, DET-004.

1. **HOST** — every DET-003 case above: the class and reason follow the tool
   that runs and its job kind, never the language; one reason per tool
   family and class. Tests: as listed there.
2. **HOST** — every DET-010 case below: a traced target's class comes from
   the leaf commands of its recipe, not the target name (items 3 and 9 share
   the name `check` and differ). Tests: as listed there, with arc-detector
   `script_resolution::leaf_commands_not_script_names_determine_all_four_classes_and_same_class_chains`
   for package scripts.

### DET-010 — Make/Just/Task/Bazel extension

Source: §8.7 L771; §8.2 L670 and L677; §8.4 L707-L711; catalogue rows L698
and L699. Project files are read only through the bounded metadata reader
and the project analysis cache (mtime, inode, digest); classification never
runs a source scan or any tool. All cases are **HOST**, Lane B,
`detector_catalogue_graphs`: items 1-10 in
`make_just_and_task_targets_trace_recipe_leaves_on_both_routes`, items 11-15
in `graph_refusals_are_unknown_observe_with_existing_reasons`, items 16-19 in
`bazel_and_buck2_forms_classify_on_both_routes`.

1. `make all` (Makefile `all:` → `cargo build`): BUILD CARGO_BUILD.
2. `make test` (`test:` → `go test ./...`): TEST GO_TEST.
3. `make check` (`check:` → `cargo clippy`): LINT CARGO_CLIPPY.
4. `just build` (Justfile `build:` → `cargo build`): BUILD CARGO_BUILD.
5. `just test` (`test:` → `cargo test`): TEST CARGO_TEST.
6. `task build` (Taskfile.yml `build` → `go build ./...`): BUILD GO_BUILD.
7. `task test` (`test` → `go test ./...`): TEST GO_TEST.
8. Same-class compound: `make ci` (`cargo build`, then `go build ./...`):
   BUILD COMPOUND_LOCAL.
9. Heterogeneous local: `make check` (`cargo clippy`, then `cargo test`):
   UNKNOWN UNRESOLVED_COMPOUND. Per-stage admission is DET-016, not here.
10. Local plus remote: `make release` (`cargo build`, then
    `gh workflow run release.yml --repo github.com/example/project`): MIXED,
    locality MIXED, COMPOUND_MIXED.
11. Dynamic expansion (`build:` → `cargo $(shell cat mode)`): UNKNOWN
    UNRESOLVED_EXPANSION.
12. Variable (`CARGO = cargo`, `build:` → `$(CARGO) build`): UNKNOWN
    UNRESOLVED_EXPANSION.
13. Include (`include common.mk`): UNKNOWN UNRESOLVED_SCRIPT.
14. Cycle (`a: b` and `b: a`): UNKNOWN UNRESOLVED_SCRIPT.
15. Over-limit graph (more than the 128-edge graph bound): UNKNOWN
    INVOCATION_LIMIT.
16. `bazel build //...`: BUILD BAZEL_BUILD.
17. `bazel test //...`: TEST BAZEL_TEST.
18. `buck2 build //...`: BUILD BUCK2_BUILD.
19. `buck2 test //...`: TEST BUCK2_TEST.

The bare `make` and `make test` of the C/C++ row are DET-003 items 72 and 77.
The project-file seam (capture, reuse, invalidation, empty stub record) is
`detector_catalogue_graphs::seam_cmake_ctest_and_project_file_cache_on_the_production_route`
and arc-cli
`exec::metadata::project_files::tests::makefile_entry_is_captured_reused_refreshed_and_invalidated`.

### DET-013 — Detector Plugin Registry

Source: §8.7 L774 (requirement row); content L701 and L3212.

1. **HOST** — tool families are looked up through a registry of per-family
   recognizers. Exactly what the code does: every family is one `Entry`
   (family id, heads, argument keys, `recognize`, vocabulary) in
   `registry::CORE` (12 existing families) or a `registry::LANES` slice
   (the three lanes' families, each slice owned by its `catalogue` module), and `registry::DEFAULT.claim` resolves each
   form to its family entry. `registry::dispatch` first runs the existing
   families' recognizers in their original order (the frozen core chain,
   kept so existing results and work charges stay byte-identical; the CORE
   entries' `recognize` functions wrap these same recognizers). For an argv
   that chain leaves UNKNOWN or refuses with a non-limit reason, dispatch
   looks the head and argument key up in the lane table and calls the
   claiming entry's `recognize`; a work or size limit refusal stands. On
   the `arcctl classify` route, `classify::workspace::catalogue` also uses
   `registry::DEFAULT.claim` to decide which single invocations take the
   exec classifier. Tests: arc-detector
   `registry_contract::every_existing_family_resolves_through_the_registry_unchanged`
   and
   `registry_contract::head_lookup_offers_a_core_refusal_to_the_claiming_lane_entry`
   (`go install` reaches its `go-install` entry; with no lane slice it keeps
   the core refusal; an unclaimed refusal is identical, work counters
   included); production route
   `detector_catalogue_native::seam_registry_go_forms_classify_on_the_production_route`,
   `detector_catalogue_native::remaining_go_forms_classify_on_both_routes`
   and every lane test above.
2. **HOST** — a family is added by one registry entry plus its rule tests,
   without editing the core classifier: arc-detector
   `registry_contract::a_registered_entry_classifies_its_tool_without_core_edits`
   and `registry_contract::no_two_entries_claim_the_same_head_and_key`; each
   lane adds its families only in its own `catalogue/<lane>/` slice.
3. **HOST** — an unregistered tool returns UNKNOWN/OBSERVE: arc-detector
   `registry_contract::an_unregistered_tool_is_unknown_observe`; production
   route DET-003 item 78 in the corpus.

### DET-015 — misclassification measurement and regression tests

Source: §8.7 L776; §21.6 L3090-L3101; §27.7 L3531. The measure is the
fixture-scope misclassification rate (L3531 "검증 fixture 범위").

1. **HOST** — a labelled regression corpus holds every case of the DET-003
   and DET-010 lists plus the existing HOST-tested §8.5 remote and locality
   cases (`detector_corpus/remote.json`: DET-005 items 1, 2, 4, 7 and 8,
   DET-006 item 1, and the DET-001 item 7 and Cargo local controls).
   Each lane adds its cases to its own `lane_*.json` file; the 13 DET-003
   forms recognized before this cycle (items 1, 9, 22, 23, 34, 36, 38, 40,
   42, 65, 67, 70 and 76) are `detector_corpus/existing.json`. Count:
   remote 9 + existing 13 + Lane A 36 + Lane B 28 + Lane C 25 = **111**
   cases = all 85 DET-003 items (items 30 and 37 are the `remote.json`
   controls `local-cargo-build` and `local-cargo-fmt-check`; Error Prone and
   the .NET analyzers are notes, not items) + all 19 DET-010 items + the 7
   other `remote.json` §8.5 cases.
2. **HOST** — one test computes the misclassification numerator and
   denominator through the production route and fails on any mismatch:
   `detector_corpus::fixture_scope_misclassification_rate_is_zero`.
3. **HOST** — remote CI commands classified as local: 0, in the same test.

No case needs a field measurement, so no item is EXTERNAL. For information
only: L3090 sets an initial target of 60+ multi-language cases and L3091 40+
remote-locality cases; L3101 says counts are not the objective.

### Phase 2 detector catalogue integration

Cycle `phase-2-detector-catalogue-2026-11-26`. Accepted committed baseline
`8a4c626fd2957dec2c334dcb4cd1ffdc830454f1` (tree
`aa437dc290f6144ba3ad51bae6f0d3f1d20fbdd6`); the integration task started
from snapshot `08fb3a5af983f70039f32374306ded27a52d66c3` (tree
`009d8bdd24084913dfeb4bf33fdc2f634ae3c1af`), which merges the contract task
and Lanes A, B and C. Its own edits are uncommitted in that workspace and are
verified by the runner's check of the integrated tree.

Repairs named by the lane reviews, made without changing an existing test
assertion:

1. `registry::dispatch` (arc-detector `src/registry.rs`). A core refusal
   other than a work or size limit is now a replaceable core UNKNOWN, offered
   to a lane entry only when one claims the argv, so `go install ./...`
   reaches `go-install` (DET-003 item 39). A limit refusal, and a refusal no
   lane claims, is returned unchanged with no extra work charge. Regression
   test:
   `registry_contract::head_lookup_offers_a_core_refusal_to_the_claiming_lane_entry`.
   Owner recorded as needing the repair: the contract seam (task-1).
2. `classify::workspace::catalogue` (arc-cli). For `make`, `just` and `task`,
   `arcctl classify` now shows the exec-route result even when it is UNKNOWN,
   instead of the daemon's UNRESOLVED_SCRIPT, so DET-010 items 9, 11, 12 and
   15 report the same reason on both routes. This also repairs
   `managed_exec` `capture_integration::closing_shell::actual::makefile_selection_and_post_capture_changes_fail_closed_on_both_routes`.
   Owner: the contract seam (task-1).
3. DET-013 item 1 now states exactly how lookup goes through the registry;
   the core chain is kept.
4. Corpus: `detector_corpus/existing.json` (13 cases) is registered in the
   `DATA` array of `detector_corpus.rs`. In `lane_b.json` the C/C++ citations
   now read SRS L692 (the C/C++ row; L694 is Dart/Flutter) and the DET-010
   citations L698-L699 (Bazel and cross-language rows); no label changed.

The optional no-capture shorthand route (R4) was not needed: no test showed a
disagreement between routes.

Evidence. The runner's check of the integrated tree is the execution
evidence. On this host the per-user temporary folder is denied, so every
daemon-starting test fails at its fixture lock before its first assertion.
For a local diagnostic only, the integration task ran the targets with an
out-of-repository library that redirects that folder. Results:

- `detector_corpus::fixture_scope_misclassification_rate_is_zero`:
  misclassified **0 / 111**; remote CI or remote execution classified local
  **0 / 6**; zero stub starts. Data files: remote 9, existing 13, Lane A 36,
  Lane B 28, Lane C 25.
- `detector_catalogue_native` 11/11, `detector_catalogue_graphs` 9/9 and
  `detector_catalogue_scripts` 9/9 passed. Lane durations, runner-measured in
  the lane reviews: native 4.55-4.58 s, graphs 3.62 s alone, scripts 4.33 s.
  The integration task's diagnostic runs took 6.31 s, 4.43 s and 5.03 s
  (corpus 3.00 s); all are under 15 s.
- `managed_exec`: the Makefile test above and both `closing_locality` pnpm
  tests passed. The 12 failures in that run come from the diagnostic setup,
  not from assertions about classification: the `make` shim writes a
  randomly named temporary-file error, the redirect variable appears in an
  exact environment comparison, and reaper registration timed out.
  `detector_workspace` failed the same way with the integration edits
  removed.
- arc-detector all targets, arc-ipc all targets and the arcctl binary tests
  (321/321) passed. `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` passed.

Row outcomes: DET-003, DEC-011, DET-010, DET-013 and DET-015 are Complete.
Every HOST item has a named production-path test. No item is EXTERNAL. No
blocking finding from this mission's reviews remains unrepaired. Phase 2 moves
from 4 Complete, 8 Partial, 30 Pending, 1 Blocked to 9, 6, 27, 1 of 43;
Phase 0 stays 22, 1, 0, 17 of 40 and Phase 1 67, 2, 0, 2 of 71.

## Phase 2 vendor catalogue and long leases

Finite closing lists for VND-001, VND-004, AT-PLG-04, VND-006, TRF-019 and
R-006, written by the contract task of the Phase 2 vendor-catalogue cycle; the
seam is recorded in
[contract.md](../../.arc-verify/phase-2-vendor-catalogue/contract.md). Each
list is derived only from the SRS lines it cites. `HOST` means this host can
test the case with fixtures; `EXTERNAL` means it needs a real vendor
installation, a live vendor session or another measurement this host cannot
make. A case counts only with its named passing test. Every daemon-backed
test starts the built daemon (and, where named, built `arcctl`) with a cleared
environment, a temporary HOME, an explicit PATH and explicit socket and
database paths. Vendor executables are offline stubs that record their
invocations; no test reads a real vendor installation or the account's
configuration.

Test targets. Lane A `arc-daemon` `plugins_detection` and `arc-cli`
`plugins_single_daemon`; Lane B `arc-daemon` `plugins_descriptors` and
`arc-cli` `plugins_cli`, plus `apps/desktop/tests/dashboard.test.ts` for the
Plugins view; Lane C `arc-daemon` `long_lease`. Each lane names its tests in
this section when it delivers them.

### Vendor fact table (cited, official documentation)

Retrieved 2026-11-26 from the vendor pages named in SRS §5.3 L360-L374 and
their linked official pages, through summarized page reads; "not documented"
means the pages read do not name it, and "not verified" means the page could
not be read. Scope columns name the documented configuration or install
location ARC reads; `~` is the daemon's HOME and `<p>` the request's project
root. Ids are the fixed wire ids.

| Id | Name | Executable | Version query | Global | User | Project | Hook events used by ARC | Command rewrite | Sources |
|---|---|---|---|---|---|---|---|---|---|
| `claude-code` | Claude Code | `claude` | `claude --version` | `/Library/Application Support/ClaudeCode/managed-settings.json` | `~/.claude/settings.json` | `<p>/.claude/settings.json`, `<p>/.claude/settings.local.json` | PreToolUse, PostToolUse, SessionStart | yes, `hookSpecificOutput.updatedInput` | [hooks](https://code.claude.com/docs/en/hooks), [settings](https://code.claude.com/docs/en/settings), [managed settings](https://code.claude.com/docs/en/managed-settings), [quickstart](https://code.claude.com/docs/en/quickstart) |
| `codex` | Codex | `codex` | not documented; `npm install -g @openai/codex` package manifest | `/etc/codex/hooks.json`, `/etc/codex/config.toml` | `~/.codex/hooks.json`, `~/.codex/config.toml` | `<p>/.codex/hooks.json`, `<p>/.codex/config.toml` | PreToolUse, PostToolUse, SessionStart | yes, `updatedInput` with `permissionDecision: allow` | [hooks](https://learn.chatgpt.com/docs/hooks), [CLI](https://learn.chatgpt.com/docs/codex/cli), [config](https://learn.chatgpt.com/docs/config-file/config-basic), [repository](https://github.com/openai/codex) |
| `cursor` | Cursor | `agent` (`cursor-agent` not verified) | `agent --version` | `/Library/Application Support/Cursor/hooks.json` | `~/.cursor/hooks.json` | `<p>/.cursor/hooks.json` | preToolUse, postToolUse, beforeShellExecution | yes, `updated_input` (not on HTTP MCP paths) | [hooks](https://cursor.com/docs/hooks), [CLI](https://cursor.com/docs/cli/overview), [parameters](https://cursor.com/docs/cli/reference/parameters) |
| `antigravity` | Antigravity | `agy` (`~/.local/bin/agy`) | `agy --version` | not documented | `~/.gemini/config/hooks.json` | `<p>/.agents/hooks.json` | PreToolUse, PostToolUse, SessionStart | yes, `overwrite` (shallow merge, `CommandLine`) | [plugins](https://antigravity.google/docs/build-plugins/), [hooks](https://antigravity.google/docs/hooks/), [getting started](https://antigravity.google/docs/getting-started) |
| `grok-build` | Grok Build | `grok` | `grok --version` | `/etc/grok/managed_config.toml` | `~/.grok/config.toml`, `~/.grok/hooks/*.json` | `<p>/.grok/hooks/*.json` | PreToolUse, PostToolUse, SessionStart | yes, `hookSpecificOutput.updatedInput` | [hooks](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/10-hooks.md), [configuration](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/05-configuration.md) |
| `kiro` | Kiro | `kiro-cli` | `kiro-cli --version` | not documented | `~/.kiro/hooks/` | `<p>/.kiro/hooks/*.json` | PreToolUse, PostToolUse, SessionStart | documented for CLI 3.4.0 and later (`updatedInput`); SRS §5.3 L369 does not assume it | [hooks](https://kiro.dev/docs/hooks/), [types](https://kiro.dev/docs/hooks/types/), [CLI](https://kiro.dev/docs/cli/) |
| `qwen-code` | Qwen Code | `qwen` | not documented; `npm install -g @qwen-code/qwen-code` package manifest | `/Library/Application Support/QwenCode/settings.json` | `~/.qwen/settings.json` | `<p>/.qwen/settings.json` | PreToolUse, PostToolUse, SessionStart | yes, `hookSpecificOutput.updatedInput` | [hooks](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/), [settings](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/settings/), [repository](https://github.com/QwenLM/qwen-code) |
| `deepseek-harness` | DeepSeek Harness | `dsh` (`@deepseek-ai/dsh`) | not documented; package manifest | not verified | not verified | not verified | Cordis `tools/pre-execute` waterfall, `{kind: 'deny', reason}` (verified in cycle `phase-2-vendor-adapters`) | no: "Arguments cannot be rewritten" | [repository README](https://github.com/deepseek-ai/deepseek-harness), [tool execution pipeline](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/tool-execution-pipeline.md), [tools subsystem](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/subsystems/tools.md), [CLI help](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) |
| `pi` | Pi | `pi` | `pi --version` | not documented | `~/.pi/agent/settings.json`, `~/.pi/agent/extensions/` | `<p>/.pi/settings.json`, `<p>/.pi/extensions/` | `tool_call`, `tool_execution_end`, `user_bash` | yes, mutable `event.input` | [extensions](https://docs.pi.dev/latest/extensions), [packages](https://docs.pi.dev/latest/packages), [CLI](https://docs.pi.dev/latest/cli) |
| `command-code` | Command Code | `cmd` (alias `command-code`) | `cmd --version` | not documented | `~/.commandcode/settings.json` | `<p>/.commandcode/settings.json`, `<p>/.commandcode/settings.local.json` | PreToolUse, PostToolUse, SessionStart | not documented (SRS §5.3 L373) | [hooks](https://commandcode.ai/docs/hooks), [settings](https://commandcode.ai/docs/settings), [CLI](https://commandcode.ai/docs/reference/cli) |
| `opencode` | OpenCode | `opencode` | not documented; `npm install -g @opencode/cli` package manifest | `/Library/Application Support/opencode/opencode.json` | `~/.config/opencode/opencode.json`, `~/.config/opencode/plugins/` | `<p>/opencode.json`, `<p>/.opencode/opencode.json`, `<p>/.opencode/plugins/` | `shell.hook("create.before")`, `tool.hook("execute.before")` | yes: `create.before` may modify the shell command before execution (server plugin docs, verified in cycle `phase-2-vendor-adapters`) | [plugins](https://opencode.ai/v2/docs/build/plugins/), [server plugins](https://opencode.ai/v2/docs/build/plugins/server), [config](https://opencode.ai/docs/config/), [install](https://opencode.ai/v2/docs/) |

Adapter install locations (cycle `phase-2-vendor-adapters`, read by the
lanes from the official pages above; each module under
`crates/arc-cli/src/agent_hooks/vendors/` cites its pages). These are the
files `arcctl hooks install <id> --scope user|workspace` writes; the
detection columns above are unchanged by this cycle, so DeepSeek Harness is
still not detected (VND-001).

| Id | User scope | Workspace scope | Answer ARC returns |
|---|---|---|---|
| `antigravity` | ARC's `arc-hook` in `~/.gemini/config/hooks.json` | ARC's `arc-hook` in `<p>/.agents/hooks.json` | `{decision: allow, overwrite: {CommandLine}}` |
| `grok-build` | ARC's own `~/.grok/hooks/arc.json` (or `$GROK_HOME/hooks/`) | `<p>/.grok/hooks/arc.json` | `hookSpecificOutput.updatedInput`, no decision |
| `kiro` | ARC's own `~/.kiro/hooks/arc-guard.json` | `<p>/.kiro/hooks/arc-guard.json` | Guard: exit 2, reason on stderr naming the managed command |
| `qwen-code` | one PreToolUse entry in `~/.qwen/settings.json` | `<p>/.qwen/settings.json` | `hookSpecificOutput.updatedInput` with `permissionDecision: allow` |
| `deepseek-harness` | ARC's row in the profile layer `$DSH_HOME/cordis.patch.yml` (default `~/.dsh`) and its plugin under `$DSH_HOME/arc-guard/` | not documented (no project-scope file in the pages read) | Guard: `{kind: 'deny', reason}` naming the managed command |
| `pi` | ARC's own `~/.pi/agent/extensions/arc-pi.ts` | `<p>/.pi/extensions/arc-pi.ts` | the `tool_call` handler sets `event.input.command` |
| `command-code` | one PreToolUse entry in `~/.commandcode/settings.json` | `<p>/.commandcode/settings.json` | Guard: `hookSpecificOutput.permissionDecision: deny`, reason naming the managed command |
| `opencode` | ARC's own `~/.config/opencode/plugins/arc-opencode.ts` | `<p>/.opencode/plugins/arc-opencode.ts` | the `shell.hook("create.before")` handler sets `event.command` |

Kiro's version-gated `updatedInput` (CLI 3.4.0 and later) is recorded and
not used: Kiro stays Guard, as SRS §5.3 L369 directs.

Detection rule derived from the table (SRS §5.5 step 1 L441). For each
vendor and each scope the table documents: **global** is installed when the
executable resolves on the explicit PATH outside HOME or the documented global
file exists; **user** when the executable resolves under HOME or a documented
user file exists; **project** when a documented project file exists under the
request's project root. Version V is the documented version query on the
resolved executable, run on the explicit PATH with the daemon's timeout, or the
`version` of the documented npm package manifest beside it for a vendor whose
query is not documented. A scope the table marks not documented or not
verified is not reported.

### VND-001 — 11-vendor detection

Source: §5.6 L456; §5.3 L360-L376; §5.5 step 1 L441; §15.8 L2218-L2221.

| # | Case | Kind |
|---|---|---|
| 1-11 | For each vendor in table order: no executable and no documented file → `not_installed` for every documented scope | HOST |
| 12-22 | For each vendor: a fixture executable stub under HOME on the explicit PATH answering version V (query or manifest) → `installed{scope: user, version: V}`, and the stub records exactly the documented query | HOST |
| 23 | For each vendor with a documented global location (claude-code, codex, cursor, grok-build, qwen-code, opencode): the stub outside HOME on the explicit PATH → `installed{scope: global, version: V}` | HOST |
| 24 | For each vendor with a documented project file (all but deepseek-harness): that file under the CLI's working directory → `installed{scope: project}`; the same daemon read without a project root (desktop) → `unavailable{scope: project, reason: project_scope_not_requested}` | HOST |
| 25 | A version query that does not finish within the timeout → `unavailable{reason: timeout}`, never `not_installed`; the stub is stopped | HOST |
| 26 | A version query that exits non-zero or prints no version → `unavailable{reason: version_query_failed}` | HOST |
| 27 | An unreadable or malformed documented manifest → `unavailable{reason: unreadable_manifest}` | HOST |
| 28 | A detection read leaves HOME and the project root byte-for-byte unchanged and starts nothing but documented version queries | HOST |
| 29 | `arcctl plugins list --json` and the registered desktop bridge return the same record for the same daemon (DEC-003) | HOST |
| 30 | A real installed vendor of each of the 11 is detected with its real version | EXTERNAL |

Tests (item → named test; target `arc-daemon --test plugins_detection`
unless named):

| # | Test |
|---|---|
| 1-11 | [`plugins_detection`](../../crates/arc-daemon/tests/plugins_detection.rs) `vnd_001_items_01_to_11_nothing_installed_is_not_installed_in_every_documented_scope` |
| 12-22 | `vnd_001_items_12_to_22_user_install_reports_its_version_and_runs_only_the_documented_query` |
| 23 | `vnd_001_item_23_install_outside_home_is_global_for_documented_global_vendors`, `vnd_001_item_23_documented_global_file_is_a_global_install_queried_once` |
| 24 | `vnd_001_item_24_project_file_is_a_project_install_only_when_a_root_is_requested` |
| 25 | `vnd_001_item_25_timed_out_query_is_unavailable_timeout_and_is_stopped` (the query and its descendant are gone) |
| 26 | `vnd_001_item_26_failed_or_versionless_query_is_version_query_failed` |
| 27 | `vnd_001_item_27_malformed_manifest_or_documented_file_is_unreadable_manifest` |
| 28 | `full::vnd_001_item_28_detection_writes_nothing_and_runs_only_documented_queries` (HOME, project and system root byte-identical) |
| 29 | CLI: `full::vnd_001_item_29_arcctl_json_is_the_daemon_record_for_its_working_directory`; desktop: [`daemon_bridge` `plugins`](../../apps/desktop/src-tauri/tests/daemon_bridge_support/plugins.rs) `plugins::plugins_registered_bridge_and_arcctl_json_return_the_same_daemon_record` (registered `plugins_list` equals the direct daemon read without a root, and equals `arcctl plugins list --json` apart from project-scope entries, which the desktop reports `project_scope_not_requested`) |

Detection choices recorded from Lane A, all within the table's rule: for a
vendor with no documented global scope, an executable outside HOME is a user
install; a documented file with no executable anywhere is
`unavailable{version_query_failed}`; a missing npm manifest is
`unreadable_manifest`; an unreadable documented file decides its scope before
any query runs. Documented global locations resolve under the daemon setting
`ARC_PLUGINS_SYSTEM_ROOT` (default `/`), now part of the detection `Context`.
Outcome: **Complete**; item 30 is EXTERNAL and not run.

### VND-004 — capability declaration

Source: §5.6 L459; §5.2 L348-L358; §5.3 L376; §5.4 L378-L435.

| # | Case | Kind |
|---|---|---|
| 1 | Exactly one AdapterDescriptor per vendor, in the fixed order, each with vendor id, display name, surface, adapter version, supported host version range, capabilities and per-event-path enforcement | HOST |
| 2 | Every documented hook event of the table that ARC does not implement for that vendor is an event path with enforcement `unsupported` | HOST |
| 3 | The eight vendors without an ARC adapter (antigravity, grok-build, kiro, qwen-code, deepseek-harness, pi, command-code, opencode) declare `adapter_version: null`, `supported_host_versions: null` and no capability above `documented` | HOST |
| 4 | claude-code, codex and cursor declare only capabilities that a named passing hook test exercises, each at most `contract-test`; no capability is `release-eligible` | HOST |
| 5 | Range basis: claude-code is the recorded 2.1.327 events (`agent_hooks_claude`, `binary::claude_hook_lane`); cursor is the recorded cursor-agent 2026.11.13 events (`agent_hooks_cursor`, `research.json`); codex events carry no version (`agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot`, `binary::vendor_event_semantics_worker`), so codex has no tested range and resolves as out of range | HOST |
| 6 | A marketplace link appears only with a cited official source; otherwise null and shown unavailable | HOST |
| 7 | The same declaration is printed by `arcctl plugins list --json` and decoded by the desktop from `plugins.generated.ts` (Rust is the source of truth) | HOST |
| 8 | Each declared status is later raised by runtime-smoke or integration runs against real vendor versions | EXTERNAL |

Tests (`connection::plugins_dispatch::assembly::` is the arc-daemon unit
prefix):

| # | Test |
|---|---|
| 1 | `descriptors::tests::each_vendor_has_one_valid_descriptor_within_the_status_cap`; [`plugins_descriptors`](../../crates/arc-daemon/tests/plugins_descriptors.rs) `served_descriptors_and_resolutions_are_the_rust_catalogue`, `seam_daemon_advertises_the_catalogue_and_names_each_vendor_from_rust` |
| 2 | `descriptors::tests::adapters_declare_only_their_tested_paths_and_ranges`; `served_descriptors_and_resolutions_are_the_rust_catalogue` |
| 3 | `served_descriptors_and_resolutions_are_the_rust_catalogue`; `each_vendor_has_one_valid_descriptor_within_the_status_cap` |
| 4 | `each_vendor_has_one_valid_descriptor_within_the_status_cap`, `adapters_declare_only_their_tested_paths_and_ranges`; the cited hook tests `agent_hooks_claude`, `agent_hooks_cursor` and `agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot` |
| 5 | `adapters_declare_only_their_tested_paths_and_ranges`; `downgrade::tests::adapter_versions_outside_the_tested_range_are_observe`, `downgrade::tests::unobserved_or_unreadable_versions_are_observe` |
| 6 | `served_descriptors_and_resolutions_are_the_rust_catalogue` (no link served); Bun `apps/desktop/tests/fixtures/plugins-cases.ts` "Section 15.8 fields read Unavailable · not observed by ARC, with plain labels and the raw status secondary" (run by `dashboard.test.ts`) |
| 7 | [`plugins_cli`](../../crates/arc-cli/tests/plugins_cli.rs) `cli_json_is_the_rust_catalogue_and_matches_the_desktop_request_form`; Bun "plugins catalogue: generated vocabulary matches the Rust fixtures and the decoder is closed" (run by `contracts.test.ts`); [`daemon_bridge` `plugins`](../../apps/desktop/src-tauri/tests/daemon_bridge_support/plugins.rs) |

Outcome: **Complete**; item 8 is EXTERNAL.

### AT-PLG-04 — unsupported features are downgraded

Source: AT-PLG-04 L3076-L3083; §5.3 L369, L373.

Precedence (Rust `downgrade::resolve`, rendered unchanged): no adapter →
Observe "ARC has no adapter for this vendor"; adapter but host version
outside the tested range (or no tested range) → Observe "version V is outside
tested range R"; adapter in range without a tested `command.rewrite` → Guard;
otherwise only a mode an existing passing test proves. Kiro and Command Code
document a PreToolUse block but no rewrite that ARC uses (§5.3 L369, L373),
so they resolve to Guard or Observe with its reason, never Rewrite or
Managed; while they have no ARC adapter they resolve to Observe.

| # | Case | Kind |
|---|---|---|
| 1 | Kiro (installed fixture) → Guard or Observe with its reason, never Rewrite or Managed, on the CLI | HOST |
| 2 | Command Code (installed fixture) → Guard or Observe with its reason, never Rewrite or Managed, on the CLI | HOST |
| 3 | Each of the eight adapterless vendors → Observe, on the CLI | HOST |
| 4 | Claude Code, Codex and Cursor with a fixture version outside the tested range → Observe with "outside tested range", on the CLI | HOST |
| 5 | Items 1-4 in the desktop Plugins view from the same record | HOST |
| 6 | No downgraded case shows the text `Rewrite` or `Managed` on the CLI or the desktop | HOST |
| 7 | A real vendor update that removes rewrite support is downgraded | EXTERNAL |

Tests:

| # | Test |
|---|---|
| 1, 2, 3 | [`plugins_cli`](../../crates/arc-cli/tests/plugins_cli.rs) `at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed` (Kiro and Command Code installed; since cycle `phase-2-vendor-adapters` all eight have an adapter without a tested range and are Observe "version V is outside tested range (none tested)" or "no installed version observed; tested range (none tested)"); `downgrade::tests::every_adapterless_vendor_is_observe_whatever_is_installed`; `descriptors::tests::kiro_command_code_and_deepseek_declare_no_command_rewrite` |
| 4 | `at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed` (Claude Code 3.0.0, Cursor 2025.1.1 and Codex 0.5.0 installed → "version V is outside tested range R"); `downgrade::tests::adapter_versions_outside_the_tested_range_are_observe` |
| 5 | Bun `plugins-cases.ts` "AT-PLG-04: every downgraded vendor shows Observe with its Rust reason and never Rewrite or Managed" (run by `dashboard.test.ts`), over the Rust-generated `catalogue-cases.json`; [`daemon_bridge` `plugins`](../../apps/desktop/src-tauri/tests/daemon_bridge_support/plugins.rs) (installed Kiro, Command Code and out-of-range Claude Code are Observe in the record the registered `plugins_list` returns) |
| 6 | the CLI and Bun tests of items 1-5; `downgrade::tests::managed_is_never_produced_and_unobserved_fields_are_unavailable` |

Outcome: **Complete**; item 7 is EXTERNAL. In-range Claude Code 2.1.327 and
Cursor 2026.11.13 resolve to Rewrite, which the contract allows because a
passing hook test proves `updatedInput`/`updated_input` rewrite for those
versions (`downgrade::tests::tested_versions_with_a_tested_rewrite_path_are_rewrite`);
no downgraded case shows it.

### VND-006 — one daemon

Source: §5.6 L461; AT-TRF-01 L2617.

| # | Case | Kind |
|---|---|---|
| 1 | Claude Code, Codex and Cursor hooks installed by built `arcctl hooks install` in one temporary HOME; a recorded event of each, delivered to the installed hook, reaches the same single daemon (one socket, one database, job records from all three) | HOST |
| 2 | A second daemon start for the same user is refused by the single-instance lock while the first serves; contract seam `plugins_single_daemon::seam_second_daemon_start_is_refused_by_the_instance_lock` | HOST |
| 3 | Three real vendor sessions on one machine share one daemon | EXTERNAL |

Tests: item 1 [`plugins_single_daemon`](../../crates/arc-cli/tests/plugins_single_daemon.rs)
`vnd_006_three_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`
(three hooks installed by built `arcctl hooks install` in one HOME, each
hook-exec command run once, one socket, job records 1 → 2 → 3); item 2 the
same test and the seam test above. Outcome: **Complete**; item 3 is
EXTERNAL.

### TRF-019 — Watch and Dev Server long lease

Source: §9.11 L991; §8.1 L649-L650. Command forms from official tool
documentation: [Vite CLI](https://vite.dev/guide/cli) (`vite`, aliases `vite
dev`, `vite serve`), [Next.js CLI](https://nextjs.org/docs/app/api-reference/cli/next)
(`next dev`), [webpack CLI](https://webpack.js.org/api/cli/) (`webpack serve`,
`--watch`/`-w`), [TypeScript compiler options](https://www.typescriptlang.org/docs/handbook/compiler-options.html)
(`--watch`/`-w`), [cargo-watch](https://github.com/watchexec/cargo-watch)
(`cargo watch`).

| # | Case | Expected | Kind |
|---|---|---|---|
| 1 | `vite` | DEV_SERVER VITE_DEV | HOST |
| 2 | `vite dev` | DEV_SERVER VITE_DEV | HOST |
| 3 | `vite serve` | DEV_SERVER VITE_DEV | HOST |
| 4 | `next dev` | DEV_SERVER NEXT_DEV | HOST |
| 5 | `webpack serve` | DEV_SERVER WEBPACK_SERVE | HOST |
| 6 | `webpack --watch`, `webpack -w` | WATCH WEBPACK_WATCH | HOST |
| 7 | `tsc --watch`, `tsc -w` | WATCH TSC_WATCH | HOST |
| 8 | `cargo watch -x check` | WATCH CARGO_WATCH | HOST |
| 9 | `bun run dev` with script `vite` | DEV_SERVER VITE_DEV (the leaf's reason) | HOST |
| 10 | While a DEV_SERVER lease from built `arcctl exec` is held and visible in SQLite and `arcctl job diagnostics`, a BUILD under a Build window of 1 is granted and runs once; the DEV_SERVER lease is released exactly once afterwards | — | HOST |
| 11 | The same through the installed hook (`hook-exec`) | — | HOST |
| 12 | A WATCH start beyond the burst limit is QUEUED with its start-rate reason readable in SQLite and `arcctl job diagnostics`, then granted; each child starts once | — | HOST |
| 13 | A protocol-1 or un-negotiated peer and job snapshots receive UNKNOWN/UNKNOWN/UNRESOLVED_COMMAND/OBSERVE; contract seam `long_lease::seam_protocol_1_projection_of_dev_server_and_watch_is_unknown` | — | HOST |
| 14 | Every diagnostics reader except `traffic.long-lease.v1.diagnostics.job` (including the desktop) receives UNKNOWN with no admission, never BUILD; arc-ipc `traffic::long_lease::tests::protocol_1_snapshots_and_pre_long_lease_readers_receive_unknown_never_build` | — | HOST |
| 15 | Existing class windows and tests are unchanged; cancellation before grant starts nothing; every permit is released once | — | HOST |
| 16 | A real dev server under agent load on a developer machine | — | EXTERNAL |

Tests (target `arc-daemon --test long_lease` unless named):

| # | Test |
|---|---|
| 1-9 | [`long_lease`](../../crates/arc-daemon/tests/long_lease.rs) `trf_019_every_listed_form_classifies_and_runs_once_under_a_released_long_lease` (`arcctl classify` and `arcctl exec`, including the Bun script); arc-detector `catalogue::long_running::tests::every_listed_form_classifies_to_its_long_lease_record_through_the_registry`, `a_bun_script_resolving_to_one_listed_form_reports_the_leaf_record`, `the_registry_has_no_conflict_and_claims_each_form_once` |
| 10 | `trf_019_build_is_granted_beside_a_held_dev_server_lease_through_arcctl_exec` |
| 11 | `trf_019_build_is_granted_beside_a_held_dev_server_lease_through_the_installed_hook` |
| 12 | `trf_019_watch_beyond_the_burst_is_queued_then_granted_and_a_cancelled_start_never_runs` |
| 13 | `seam_protocol_1_projection_of_dev_server_and_watch_is_unknown`; `trf_019_desktop_and_earlier_readers_receive_unknown_and_the_long_lease_read_is_exact` |
| 14 | `trf_019_desktop_and_earlier_readers_receive_unknown_and_the_long_lease_read_is_exact`; arc-ipc `traffic::long_lease::tests::protocol_1_snapshots_and_pre_long_lease_readers_receive_unknown_never_build`, `only_the_long_lease_operation_admits_dev_server_and_watch_records` |
| 15 | `trf_019_watch_beyond_the_burst_is_queued_then_granted_and_a_cancelled_start_never_runs` (cancelled queued start: zero starts, no permit); items 10-12 (each permit released once); `catalogue::long_running::tests::existing_catalogue_forms_and_unlisted_long_running_forms_are_unchanged` and the unchanged existing class-window tests in the workspace run |

The WATCH burst reuses `arc-traffic` `start_rate.rs` (`watch=` bucket, default
12 per minute, burst 4) with the existing `start_rate` queue reason; long
leases are excluded from the shared window accounting, queue head and
scheduling; no migration. One existing expectation was replaced by this
list: `scripts_python::tests::watch_serve_interactive_and_unlisted_forms_stay_unknown_observe`
no longer lists `vite`, `vite dev`, `webpack serve`, `webpack --watch` and
`webpack -w`, which items 1, 2, 5 and 6 classify; its other entries are
unchanged. Outcome: **Complete**; item 16 is EXTERNAL.

### R-006 — remote Docker build misclassification

Source: §25 L3387 only (DET-011's blocked item is excluded). Tests are the
existing `arc-daemon` `managed_exec` targets.

| # | Case | Test | Kind |
|---|---|---|---|
| 1 | Builder endpoint determined local → local Build admission | `capture_integration::closing_locality::local_container::local_container_docker_build_via_exec`, `local_container_buildx_via_exec` | HOST |
| 2 | Remote builder endpoint determined → bypasses the held local Build permit and runs once | `capture_integration::held::gh_and_buildx_same_execution_bypass_held_permit_and_buildx_cli_is_metered`, `capture_endpoints::held::selected_remote_buildx_bypasses_held_build_permit_and_runs_once` | HOST |
| 3 | Unknown endpoint is observed (UNKNOWN/OBSERVE), never local | `capture_integration::closing_locality::forwarded_docker_socket_is_not_contacted_or_treated_as_local`, `docker_local_listener_controls_use_both_production_routes_and_admission`, `local_container::local_container_other_endpoints_unchanged` | HOST |
| 4 | A real remote Docker or Buildx builder | — | EXTERNAL |

All three HOST cases map to existing named tests of the `managed_exec`
target that earlier cycles' runner checks passed (AT-TRF-03, AT-TRF-04 and
DET-011 HOST cases cite the same tests); this cycle adds none. Outcome:
**Complete**; item 4 is EXTERNAL.

### Other Phase 2 rows

Finite closing lists for the 32 Phase 2 rows outside the six above and the
five detector-catalogue rows. Each list is derived only from the SRS line
cited in its heading. "Test" names an existing named passing test that
covers the whole item, or "—". **Status changed in cycle
`phase-2-vendor-lifecycle`** for eight rows: VND-007, VND-008, VND-012,
VND-014, VND-015 and AT-PLG-03 are Complete, and VND-010 and VND-011 are
Blocked, with only their EXTERNAL item 2 remaining. Every other row keeps
its earlier status, because it has no named passing test for every HOST
item, except the four earlier Complete rows, which keep their earlier
evidence.

**Status changed in cycle `phase-2-vendor-adapters`** for nine rows:
VND-002, VND-005, AT-PLG-01, DEC-002, G-03 and ADR-001 are Complete,
DEC-021 and DEC-024 are Blocked, with only their EXTERNAL item 1 or 2
remaining, and VND-009 is Partial, with items 1-2 remaining for Kiro. See
[Phase 2 vendor adapters integration](#phase-2-vendor-adapters-integration) for the test groups
named below (`round_trip`, `journey`, `vnd_009`, `eleven`).

**Status changed in cycle `phase-2-packages-sdk`** for four rows: VND-017
is Complete, VND-003 and VND-016 are Blocked, with only their EXTERNAL item
3 or 2 remaining, and VND-013 is Blocked under rule B, because its only item
is EXTERNAL. See
[Phase 2 packages and SDK integration](#phase-2-packages-and-sdk-integration)
for the test targets named below (`vendor_packages_a`, `vendor_packages_b`,
`vendor_lane_b` and `plugin_update` are `arc-cli` test targets).

Rows with earlier lists: [DET-011](#det-011--local-dockerwsl-detection)
(Blocked: case 7, WSL `LOCAL_VM`, needs Windows), [DET-016](#det-016--stage-by-stage-permits-for-mixed-commands)
(Complete), [AT-TRF-03](#at-trf-03--local-docker-build) (Complete) and
[AT-TRF-12](#at-trf-12--mixed-command) (Complete).

`hooks_install` below is `arc-cli --test binary`
`hooks_install::real_cli_dispatches_both_installers_for_user_and_workspace`.
For the lifecycle rows, `binary` is `arc-cli --test binary`, `plugins_cli`
is `arc-cli --test plugins_cli`, `plugins_descriptors` is `arc-daemon --test
plugins_descriptors`, `daemon_bridge` is the desktop `src-tauri --test
daemon_bridge`, and "Bun" names a case in the fixed Bun command. The three
`binary` switch tests `plugin_switch::vnd_014_cursor_off_passes_through_unchanged_and_claude_code_and_codex_are_managed`,
`plugin_switch::vnd_014_claude_code_off_passes_through_unchanged_and_codex_and_cursor_are_managed`
and `plugin_switch::vnd_014_codex_off_passes_through_unchanged_and_claude_code_and_cursor_are_managed`
are written `switch_off` (one per vendor switched OFF).

Vendor scope of the selected lifecycle items (SRS §5.6 L462-L470 and §5.5,
the per-adapter development procedure): VND-007 items 1-2, VND-008 items
1-2, VND-010 item 1, VND-011 item 1, VND-012 item 1, VND-014 items 1-2,
VND-015 items 1-2 and AT-PLG-03 items 1-2 each apply to
each vendor ARC installs into. Their named tests were written in cycle
`phase-2-vendor-lifecycle` for claude-code, codex and cursor, and cover
those three. Since cycle `phase-2-vendor-adapters` ARC also writes hook
configuration for the other eight vendors; for them, consent and dry run
(VND-008 item 1), health (VND-012), the switch-OFF pass-through (VND-007
item 1, VND-014 item 1) and the byte-identical round trip are covered by the
lane tests named under VND-002 and VND-009 below, and the other items above
keep the three-vendor evidence they were closed with.

For cycle `phase-2-fallback-trust`, `guard_grade` is `arc-cli --test guard_grade`,
`managed_launcher` is `arc-cli --test managed_launcher`, `codex_package` is `arc-cli --test
codex_package` and `plugin_trust` is `arc-cli --test plugin_trust`. `guard` names the
`guard_grade` tests
`adr_006_guard_denies_a_governed_build_with_zero_starts_and_names_the_managed_command`,
`adr_006_guard_redirect_waits_on_a_held_build_permit_then_runs_once_unchanged`,
`adr_006_guard_allows_every_d2_case_unchanged_and_starts_nothing`,
`install::adr_006_guard_install_replaces_the_rewrite_entry_keeps_user_hooks_and_uninstalls`,
`install::adr_006_guard_default_cursor_install_is_byte_identical_to_the_pre_guard_installer`
and `install::adr_006_guard_health_probes_the_guard_entry_through_its_denial`,
with the arc-daemon unit test
`descriptors::tests::adapters_declare_only_their_tested_paths_and_ranges`
(Cursor `beforeShellExecution` is Guard with `command.block` at
contract-test). `launcher` names the `managed_launcher` tests
`r_001_launcher_runs_the_agent_once_under_the_declared_vendor_and_records_the_session`,
`r_001_launcher_forwards_a_signal_and_preserves_the_signal_status`,
`r_001_launcher_refuses_an_unknown_vendor_with_the_valid_list` and
`r_001_launcher_spawns_once_when_the_daemon_is_unreachable`, with the
arc-storage unit test
`attribution::roots_tests::only_a_declared_launch_registration_is_a_lifecycle_root`.
The launcher claim is "process tree launched by ARC, vendor as declared by
the user".

Scope of two items of cycle `phase-2-fallback-trust` (contract
`.arc-verify/phase-2-fallback-trust/contract.md`):

- ADR-013 item 1 (SRS L325) covers every marketplace package ARC generates
  at this snapshot (codex), following the precedent of POL-004 item 3.
- R-016 item 3 (SRS L3397) covers the finite list of destructive
  client-facing IPC operations that exist at this snapshot, derived from
  SRS §13.3 L1727, L1740 and L1744, §13.4 L1750 and §17.1 L2333:
  `plugins.switch.v1.set`, `policy.set_switch`, `daemon.pause` and
  `daemon.resume`. The `gc` operations (L1741-L1742) do not exist yet, and
  Reaper process termination travels over the managed wrapper's private
  callback socket, not a client-facing operation, so neither is on the
  list.

Scope of three items of cycle `phase-2-packages-sdk` (contract
`.arc-verify/phase-2-packages-sdk/contract.md`):

- VND-003 item 1 (SRS L458) applies per vendor, to the seven vendors whose
  SRS §5.3 row (L362-L374) names a package or extension format:
  claude-code (plugin and marketplace), codex (the existing public package,
  with local hooks through `arcctl hooks install codex`, as already tested
  for R-002 item 1), antigravity (build-plugins), qwen-code (Qwen
  Extension), deepseek-harness (Cordis bundle), pi (npm `pi-package`) and
  opencode (npm plugin). VND-003 item 2 applies to the same seven packages.
- For cursor, grok-build, kiro and command-code, §5.3 names hook settings
  and no package format. Their installable path is the existing
  `arcctl hooks install <id>`, cited from the DEC-021 item 2 tests
  (`round_trip` and `plugins_single_daemon`
  `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`).
- Official documentation checked for those four on 2026-11-27: the §5.3
  sources [SRC-CURSOR](https://cursor.com/docs/hooks),
  [SRC-GROK](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/10-hooks.md),
  [SRC-KIRO](https://kiro.dev/docs/hooks/) and
  [SRC-COMMAND](https://commandcode.ai/docs/hooks), each documenting hook
  settings files, plus the package pages they link. Cursor documents a
  Cursor Plugin format that can carry hooks (`.cursor-plugin/plugin.json`,
  [plugins reference](https://cursor.com/docs/reference/plugins)). Grok
  Build lists hooks "bundled inside installed plugins" without a manifest
  schema on that page. Kiro documents Powers (`plugin.json` with skills and
  MCP, [powers](https://kiro.dev/docs/powers/)) without hooks. Command
  Code points to [Mods](https://commandcode.ai/docs/mods). Each documented
  package format is an operator follow-up, not a case for this cycle.
- VND-016 item 1 (SRS L471) covers the ARC packages that `arcctl plugins
  update` replaces, tested on the existing codex package installed in a
  fixture Codex profile. VND-017 item 1 (SRS L472) covers one community
  adapter fixture, for a host outside the 11 official vendors, built only
  with `packages/plugin-sdk`.

| Row (source; status) | # | Case | Kind | Test |
|---|---|---|---|---|
| VND-002 (L457; Complete) | 1 | Claude Code and Cursor install into user and workspace scopes separately and leave other settings intact | HOST | `hooks_install` |
| | 2 | The same for Codex | HOST | `binary` `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes` (built `arcctl`, user scope under the fixture HOME and workspace scope, each from a file with a user PreToolUse list and from one without a PreToolUse key: ARC's one entry is appended after the user's hooks and every other setting is unchanged) |
| | 3 | The same for the eight vendors without an adapter | HOST | `round_trip`: `vendor_lane_a` `qwen_code::qwen_code_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes`, `grok_build::grok_build_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes`, `antigravity::antigravity_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes`; `vendor_lane_b` `kiro::kiro_install_and_uninstall_restore_both_scopes_with_consent_and_verbatim_undo`, `command_code::command_code_install_and_uninstall_restore_both_scopes_with_consent_and_verbatim_undo`, `deepseek_harness::deepseek_harness_install_and_uninstall_restore_the_profile_layer_with_consent_and_verbatim_undo` (its one documented scope); `vendor_lane_c` `vendors::pi_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte`, `vendors::opencode_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte` (each installs only ARC's entry or ARC-owned file in each documented scope and leaves the user's files byte-identical); `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` (all eight installed in one HOME) |
| | 4 | Real vendor installs | EXTERNAL | — |
| VND-003 (L458; Blocked) | 1 | Each vendor has a native extension package in its official format | HOST | Per vendor in the scope statement above, built `arcctl plugins package <id> --out`, every generated file parsed against the documented allowed key set and a second generation byte-identical: claude-code `vendor_packages_a` `claude_code::vnd_003_claude_code_package_generates_installs_governs_and_undo_restores` (plugin `plugins/arc/.claude-plugin/plugin.json`, `plugins/arc/hooks/hooks.json` and a local-directory marketplace `.claude-plugin/marketplace.json`); qwen-code `qwen_code::vnd_003_qwen_code_package_generates_installs_exec_governs_and_undo_restores` (`qwen-extension.json` and its `QWEN.md` context file); antigravity `antigravity::vnd_003_antigravity_package_generates_installs_governs_and_undo_restores` (`plugin.json` against the published schema, and `hooks.json`); pi `vendor_lane_b` `package_pi::vnd_003_pi_allowed_keys_determinism_install_single_start_and_byte_exact_undo` (npm package with the `pi-package` keyword and `pi.extensions`); opencode `package_opencode::vnd_003_opencode_allowed_keys_determinism_install_single_start_and_byte_exact_undo` (npm plugin with `exports`); deepseek-harness `package_deepseek_harness::vnd_003_deepseek_harness_allowed_keys_determinism_install_single_start_and_byte_exact_undo` (Cordis bundle with `dsh.bundle.patch`); codex `codex_package` `at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks`, `at_plg_02_codex_package_generation_is_byte_identical` (the public package, unchanged, with no local hook). Cursor, grok-build, kiro and command-code have no package format in §5.3; their installable path is DEC-021 item 2 |
| | 2 | It installs into a fixture HOME without manual editing | HOST | The same six `vnd_003` tests: one built `arcctl plugins install <id>` in a temporary HOME prints the consent notice before any write, a dry run writes nothing, the trust review runs, and the install needs no manual edit (claude-code and antigravity in user and workspace scope, pi and opencode in both documented extension directories, qwen-code and deepseek-harness in their one documented user location, with workspace scope refused); an existing `arcctl hooks install <id>` entry is refused with `PLUGINS_INSTALL_HOOK_PRESENT`; the installed hook of claude-code, antigravity, pi, opencode and deepseek-harness, loaded in its documented layout, answers through a real daemon under a held Build permit with one start and unchanged argv, cwd, environment, streams and exit status; the printed Undo run verbatim restores every user file byte for byte. Claude Code registration writes only `extraKnownMarketplaces.arc-local` (a directory source) and `enabledPlugins["arc@arc-local"]`, and no `~/.claude/plugins` state. The Qwen extension format documents no hook, so its package carries context only and its test drives the `arcctl exec` route that `QWEN.md` names; Qwen governance is not package-enforced. codex: `codex_package` `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one`, and `plugin_update` `apply::vnd_016_a_correctly_signed_update_installs_the_new_bytes` (built `arcctl plugins install codex --scope user` into a fresh fixture Codex profile, notice and recorded trust review, the documented validator passes, no hook anywhere under HOME, and `plugins uninstall codex` removes everything ARC created) and `marketplace::vnd_016_a_user_codex_marketplace_is_restored_byte_for_byte` (only ARC's entry is spliced into a user's existing Codex marketplace file and uninstall restores its exact bytes). Cursor, grok-build, kiro and command-code: DEC-021 item 2 (`hooks_install`, `round_trip`, `eleven`) |
| | 3 | Installed by the real vendor's extension manager | EXTERNAL | — |
| VND-005 (L460; Complete) | 1 | Claude Code and Cursor: install then uninstall leaves unrelated settings and existing hook order identical | HOST | `hooks_install` |
| | 2 | The same for Codex and the eight other vendors | HOST | Codex: `binary` `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes` (install keeps the user's hook order and unrelated settings; uninstall restores the original bytes exactly and removes the PreToolUse key ARC created); the eight: `round_trip` (install, then the printed Undo run verbatim, restores every file byte for byte in both scopes, the user's hooks keeping their order) |
| | 3 | Real vendor settings | EXTERNAL | — |
| VND-007 (L462; Complete) | 1 | A disabled plugin's hook passes the original command unchanged | HOST | `binary` `switch_off` (each vendor OFF: its documented pass-through response; the stub runs once with unchanged arguments, cwd, environment, streams and exit status) |
| | 2 | It leaves no ARC job, permit or event | HOST | `binary` `switch_off` (SQLite row counts of every ARC table that touches jobs and events are unchanged, including Claude Code SessionStart and SessionEnd) |
| VND-008 (L463; Complete) | 1 | Install shows the permissions and hook-execution risk before writing | HOST | `binary` `install_consent::vnd_008_notice_precedes_the_first_write_while_the_installer_waits_at_the_held_lock`, `install_consent::vnd_008_dry_run_prints_the_notice_and_writes_nothing` |
| | 2 | Without consent no system-level registration is written | HOST | `binary` `install_consent::vnd_008_system_global_and_managed_scopes_are_rejected`, `install_consent::vnd_008_no_install_dry_run_or_failed_install_writes_a_system_or_global_path` |
| VND-009 (L464; Blocked) | 1 | For each vendor, the events of one session/tool call attach to one job | HOST | `vnd_009` for claude-code, codex and cursor: `vendor_lane_c` `vnd_009::vnd_009_claude_code_duplicate_event_joins_the_same_job`, `vnd_009::vnd_009_codex_duplicate_event_joins_the_same_job`, `vnd_009::vnd_009_cursor_duplicate_event_joins_the_same_job`; `journey` for the eight: `vendor_lane_a` `qwen_code::qwen_code_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job`, `grok_build::grok_build_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job`, `antigravity::antigravity_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job`; `vendor_lane_b` `kiro::kiro_guard_denies_and_the_named_managed_command_runs_once_under_the_held_permit`, `command_code::command_code_guard_denies_and_the_named_managed_command_runs_once_under_the_held_permit`, `deepseek_harness::deepseek_harness_plugin_denies_and_the_named_managed_command_runs_once_under_the_held_permit`; `vendor_lane_c` `vendors::pi_managed_command_waits_on_a_held_permit_and_a_redelivered_tool_call_joins_the_same_job`, `vendors::opencode_managed_command_waits_on_a_held_permit_and_a_redelivered_event_joins_the_same_job` (each event key and session digest is domain-separated by the vendor id; one job per call, no raw id stored). DeepSeek Harness names each event by its documented `ToolExecution` ids `rootCallId` and `callId` (docs/subsystems/tools.md documents no session id). OpenCode events carry no ids, so the generated plugin names one call per event object, and a redelivery is proven for the same event object reaching both installed scopes' hooks. Kiro's documented PreToolUse payload has `session_id` but no tool-call id ([types](https://kiro.dev/docs/hooks/types/)); its test shows the managed command is unkeyed, a repeated delivery gives the identical denial and no job is attributed to Kiro, so Kiro has no proof of this item. Remaining: 1 (Kiro; EXTERNAL since the [owner reclassification](#owner-reclassification-of-the-last-four-partial-rows): it needs a tool-call id in Kiro's documented payload) |
| | 2 | A duplicated event is attributed to the same job | HOST | the same `vnd_009` and `journey` tests for every vendor except Kiro (the redelivery gives the same event key, runs once and is recorded as `HOOK_EVENT_DUPLICATE` on the existing job); Kiro documents no tool-call id, and its `tool_use_id` path is tested only beyond the documented payload. Remaining: 2 (Kiro; EXTERNAL, as item 1) |
| VND-010 (L465; Blocked) | 1 | An update that leaves settings inconsistent restores the previous settings | HOST | `binary` `install_transaction::vnd_010_post_write_verification_failure_restores_the_previous_pair`, `install_transaction::vnd_010_concurrent_change_between_snapshot_and_commit_restores_the_previous_pair` |
| | 2 | A real vendor update and rollback | EXTERNAL | — |
| VND-011 (L466; Blocked) | 1 | Each catalogue entry has name, summary, supported OS, permission description and call to action | HOST | `plugins_cli` `catalogue_info_cli::plugins_list_json_and_text_show_catalogue_info_for_all_eleven_vendors`; `plugins_descriptors` `catalogue_info::served_catalogue_info_is_the_rust_info_for_all_eleven_vendors`, `catalogue_info::protocol_1_peer_receives_the_old_catalogue_shape_while_info_is_advertised`; Bun "VND-011: each Plugins card shows name, summary, vendor OS apart from ARC-tested OS, permissions and the call to action" |
| | 2 | A listing accepted by a real marketplace | EXTERNAL | — |
| VND-012 (L467; Complete) | 1 | A health check sends a probe through each installed hook and confirms the observe/execute path | HOST | `plugins_cli` `health::health_passes_each_installed_hook_and_reports_an_absent_one_not_installed`, `health_switch::health_reports_off_for_a_switched_off_vendor_and_pass_for_the_others`, `health::health_without_a_running_daemon_fails_with_a_reason_and_runs_nothing` |
| VND-013 (L468; Blocked) | 1 | A compatibility test against each vendor's latest released version | EXTERNAL | — |
| VND-014 (L469; Complete) | 1 | With one vendor's switch OFF, that vendor's events are not received | HOST | `binary` `switch_off` (OFF through built `arcctl plugins disable`; ON restores the rewrite); `daemon_bridge` `plugin_switch::plugin_switch_registered_bridge_changes_one_vendor_through_the_real_daemon`; Bun "VND-014 switch: ON and OFF come from the daemon, with one switch per vendor ARC installs into" |
| | 2 | Other vendors keep being received | HOST | `binary` `switch_off` (the other two vendors are rewritten, admitted and recorded in the same run) |
| VND-015 (L470; Complete) | 1 | Another hook that overrides ARC's change is detected and the user is warned | HOST | `plugins_cli` `override_warning::override_warning_appears_for_a_later_hook_on_the_same_tool_and_not_otherwise` |
| | 2 | Each vendor's hook priority order is preserved | HOST | `plugins_cli` `override_warning::install_and_uninstall_keep_the_order_of_the_users_other_hooks` |
| VND-016 (L471; Blocked) | 1 | An update with a bad signature or checksum is refused and the installed version is unchanged | HOST | `plugin_update` `refusals::vnd_016_a_tampered_file_is_refused`, `refusals::vnd_016_a_wrong_checksum_is_refused`, `refusals::vnd_016_a_missing_signature_is_refused`, `refusals::vnd_016_a_bad_signature_is_refused`, `refusals::vnd_016_an_unknown_key_is_refused`, `refusals::vnd_016_an_escaping_manifest_path_is_refused` (the codex package installed by built `arcctl plugins install codex` in a fixture Codex profile, a real daemon and a user-pinned trusted-key file: each `arcctl plugins update codex --package` is refused with `UNTRUSTED_ADAPTER` naming its check and subject, ending "Nothing was written.", adds exactly one `security.denied` row, and leaves `~/.codex` and `~/.agents` byte-identical); `apply::vnd_016_a_correctly_signed_update_installs_the_new_bytes` (a correctly signed update is installed), `apply::vnd_016_an_update_failing_after_a_published_file_restores_the_previous_bytes` (built `arcctl` publishes the changed file, then fails on a read-only directory: the journal restores the profile byte for byte, the file's new inode showing it was written and restored, and the same update then installs), `interrupt::vnd_016_an_interrupted_update_restores_the_previous_bytes` (SIGINT and then SIGTERM reach built `arcctl` after verification and after it has published the changed skill inside the journal window: it exits 1, reports the written file and the journal restore, and the profile and marketplace are byte-identical to before), `interrupt::vnd_016_a_cancel_while_waiting_for_the_package_lock_writes_nothing` (a signal while the update waits for the package lock cancels it before any write, with the profile byte-identical), `marketplace::vnd_016_a_user_codex_marketplace_is_restored_byte_for_byte` (a user's own `~/.agents/plugins/marketplace.json`, compact or non-canonical, keeps its bytes through install, a signed update and uninstall, and is never deleted) |
| | 2 | A real signed release channel | EXTERNAL | — |
| VND-017 (L472; Complete) | 1 | A community adapter built with the SDK passes the same contract tests as the official adapters | HOST | `vendor_packages_b` `community::vnd_017_community_rewrite_runs_once_under_the_held_permit`, `community::vnd_017_community_duplicate_joins_one_job`, `community::vnd_017_community_switch_off_passes_through`, `community::vnd_017_community_fails_open_when_the_daemon_is_down`, `community::vnd_017_community_install_and_uninstall_round_trip` (an adapter for a host outside the 11 vendors that imports only `packages/plugin-sdk`, loaded by a bun host, through built `arcctl plugins envelope` and a real daemon on the shared `vendor_lane_support` harness: rewrite under a held Build permit with one unchanged start, a duplicate joins one job, switch OFF passes through with `arcctl` itself answering, fail-open when `arcctl` is missing is reported as such, and install then uninstall restores the whole HOME byte for byte; its jobs keep every vendor column NULL and it is absent from the catalogue); arc-ipc unit `plugins::sdk_typescript::sdk_contract_is_current_without_writing` (the committed `adapter-contract.ts` equals the ts-rs output of the Rust types) |
| AT-TRF-04 (L2648-L2655; Complete) | 1 | A remote builder endpoint does not hold the local Build permit | HOST | `managed_exec` `capture_integration::held::gh_and_buildx_same_execution_bypass_held_permit_and_buildx_cli_is_metered`, `capture_endpoints::held::selected_remote_buildx_bypasses_held_build_permit_and_runs_once` |
| | 2 | The local CLI's light consumption is observed separately | HOST | `gh_and_buildx_same_execution_bypass_held_permit_and_buildx_cli_is_metered` |
| | 3 | A real remote builder | EXTERNAL | — |
| AT-PLG-01 (L3048-L3056; Complete) | 1 | For each of the 11 vendors in a new profile, ARC installs its native adapter by the official extension path | HOST | `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` (all 11 by built `arcctl hooks install <id> --scope user` in one new HOME, each through its documented file); `hooks_install`, `binary` `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes` and `round_trip` (both documented scopes) |
| | 2 | The capability tests of the available features pass for each vendor | HOST | `agent_hooks_claude`, `agent_hooks_cursor` and `agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot` for the three; `journey`, `round_trip`, `vendor_lane_c` `vendors::pi_switch_off_passes_through_and_an_unavailable_arcctl_or_daemon_fails_open` and `vendors::opencode_switch_off_passes_through_and_an_unavailable_arcctl_or_daemon_fails_open` for the eight (each declared contract-test path: rewrite or Guard under a held Build permit, one start with unchanged argv, cwd, environment, streams and exit status, zero starts on a denial, switch-OFF pass-through, fail-open, health); arc-daemon unit `descriptors::tests::the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range` |
| | 3 | Only one daemon runs with all 11 installed | HOST | `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` (one socket, job records 1 → 11, a second daemon start refused) |
| AT-PLG-02 (L3058-L3064; Blocked) | 1 | The generated Codex public package contains no forbidden local lifecycle hook | HOST | `codex_package` `at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks` (every generated file against the documented key set; no `hooks` key, `hooks/`, `hooks.json` or `.codex-plugin` overlay), `at_plg_02_validator_rejects_an_injected_hooks_key_or_hooks_file` (each of five injections fails the same check), `at_plg_02_codex_package_generation_is_byte_identical`, `at_plg_02_package_refuses_a_foreign_out_directory_and_other_vendors` |
| | 2 | Local hook integration is a separate user-trusted install path | HOST | `codex_package` `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one` (the package installed alone into a fixture Codex profile writes no hook settings; only built `arcctl hooks install codex`, after the VND-008 consent notice, adds the one ARC `PreToolUse` entry) |
| | 3 | Real directory submission validation | EXTERNAL | — |
| AT-PLG-03 (L3067-L3072; Complete) | 1 | Cancelling a vendor plugin install midway restores the existing user hook settings | HOST | `binary` `install_transaction::at_plg_03_sigint_and_sigterm_at_the_held_lock_leave_the_previous_bytes` (built arcctl), `install_transaction::at_plg_03_a_real_signal_in_the_masked_window_restores_the_previous_pair` (in-window, existing checkpoint hooks) |
| | 2 | Other vendor plugins are unaffected | HOST | the same two tests (the other two vendors' settings stay byte-identical) |
| DEC-002 (L86; Complete) | 1 | One shared core serves every vendor record | HOST | `plugins_descriptors::served_descriptors_and_resolutions_are_the_rust_catalogue` |
| | 2 | Eleven initial vendor adapters exist | HOST | arc-daemon unit `descriptors::tests::the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range` and `descriptors::tests::each_vendor_has_one_valid_descriptor_within_the_status_cap` (11 descriptors with an adapter); `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` (11 installed adapters answer through one daemon) |
| DEC-021 (L105; Blocked) | 1 | Where a vendor's official marketplace allows it, that route is offered first | EXTERNAL | — |
| | 2 | Otherwise a native install path exists, for each vendor | HOST | `hooks_install`, `binary` `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes`, `round_trip` and `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` (each of the 11 by `arcctl hooks install <id>`). For DeepSeek Harness the home layer `$DSH_HOME/cordis.patch.yml` is documented (publish.md), and registering a plugin there by absolute path is ARC's inference from the documented overlay rows (basic/index.md) |
| DEC-024 (L108; Blocked) | 1 | Each vendor's hook and storage differences are absorbed by its adapter, with one install command | HOST | `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` (one `arcctl hooks install <id> --scope user` per vendor writes its documented file and its hook answers in its documented shape); `round_trip` and `binary` `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes` (one command per scope) |
| | 2 | OS differences are absorbed on Linux and Windows | EXTERNAL | — |
| G-03 (L139; Complete) | 1 | Every supported plugin uses the same per-user daemon | HOST | `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` |
| ADR-001 (L313; Complete) | 1 | A vendor-neutral core with one native adapter per vendor, for all 11 | HOST | arc-daemon unit `descriptors::tests::the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range`; `plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` (one registry, `crates/arc-cli/src/agent_hooks/registry.rs`, dispatches all 11 adapters to one core and daemon) |
| ADR-006 (L318; Complete) | 1 | Without command rewrite, Observe is the fallback | HOST | `plugins_cli::at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed` |
| | 2 | A Guard fallback | HOST | `guard_grade` `guard` (see below) |
| | 3 | A Managed Launcher fallback | HOST | `managed_launcher` `launcher` (see below) |
| ADR-013 (L325; Complete) | 1 | The marketplace plugin contains no local hook management | HOST | `codex_package` `at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks`, `at_plg_02_validator_rejects_an_injected_hooks_key_or_hooks_file` (codex, the one marketplace package ARC generates) |
| | 2 | Local hook management needs explicit install consent | HOST | `binary` `install_consent::vnd_008_notice_precedes_the_first_write_while_the_installer_waits_at_the_held_lock`, `install_consent::vnd_008_dry_run_prints_the_notice_and_writes_nothing`, `install_consent::vnd_008_system_global_and_managed_scopes_are_rejected`, `install_consent::vnd_008_no_install_dry_run_or_failed_install_writes_a_system_or_global_path`; `codex_package` `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one` |
| R-001 (L3382; Complete) | 1 | Observe grade implemented | HOST | `at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed` |
| | 2 | Guard grade implemented | HOST | `guard_grade` `guard` (see below) |
| | 3 | Managed Launcher implemented | HOST | `managed_launcher` `launcher` (see below) |
| R-002 (L3383; Blocked) | 1 | The public package and the user-approved local integration are separate | HOST | `codex_package` `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one`, `at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks` |
| | 2 | A real Codex marketplace submission | EXTERNAL | — |
| R-016 (L3397; Complete) | 1 | IPC is same-user only (socket and job ownership) | HOST | `arc-daemon --test managed_exec` `current_user_ownership::built_cli_current_user_socket_and_job_ownership` |
| | 2 | Plugins pass a trust review before install | HOST | `plugin_trust` `review::r_016_trust_review_passed_prints_the_digest_and_is_recorded`, `review::r_016_trust_review_group_writable_binary_is_refused`, `review::r_016_trust_review_world_writable_binary_is_refused`, `review::r_016_trust_review_settings_symlink_escape_is_refused`, `review::r_016_trust_review_unreachable_daemon_installs_and_says_not_recorded` |
| | 3 | Destructive operations need an operations capability | HOST | `plugin_trust` `operations::r_016_operations_plugin_switch_set_is_refused_to_narrowed_roles`, `operations::r_016_operations_policy_set_switch_is_refused_to_narrowed_roles`, `operations::r_016_operations_daemon_pause_is_refused_to_narrowed_roles`, `operations::r_016_operations_daemon_resume_is_refused_to_narrowed_roles`, `operations::r_016_operations_identity_is_declared_once_and_never_widens`, `identity_bytes::r_016_operations_built_hook_declares_its_adapter_role_only_when_advertised`, `identity_bytes::r_016_operations_built_hook_exec_declares_its_role_only_when_advertised` |

### Phase 2 vendor catalogue integration

Cycle `phase-2-vendor-catalogue-2026-11-26`. Accepted committed baseline
`9db0f7c78ffc582fd580531cdd2819926e83afe3` (tree
`562e55b59d99a49ff5a541019d43656d4195d1f6`). The integration task started
from snapshot `164cb3a0ade459e637622e50c1c4d9f83db710e9` (tree
`81798ec5d68eb6b836bbe869389bc617b887e475`), which merges the contract task
and Lanes A, B and C. Its own edits are uncommitted in that workspace, and the
runner's check of the integrated tree verifies them.

Wiring. `plugins/mod.rs::assemble` builds one record per vendor from Lane B's
`descriptors::descriptor`, Lane A's `detection::detect` and Lane B's
`downgrade::resolve`. It is served by the single operation
`plugins.catalogue.v1.list`. `arcctl plugins list --json` sends its working
directory and the registered `plugins_list` sends no root. The new desktop
test shows that both return the same record.

Repairs, each with its cause:

1. Detection read the undeclared variable `ARC_PLUGINS_SYSTEM_ROOT` directly,
   which contradicted the contract `Context` ("nothing else from the
   environment"). It is now `Context::system_root`, read once in
   `Context::from_environment` (`plugins/mod.rs`, `detection/mod.rs`).
2. The contract unit test `assembly_is_one_valid_record_per_vendor_in_fixed_order`
   read host `/etc` and `/Library` paths. It now uses an empty fixture system
   root.
3. Two shared fixtures, `arc-daemon/tests/support/runtime.rs`
   `isolated_command` and `arc-cli/tests/fixtures/plugins_daemon.rs`, started
   daemons without a system root. That let `plugins_descriptors`,
   `plugins_cli` and the seam tests read host vendor files. Both now set
   `ARC_PLUGINS_SYSTEM_ROOT` to an absent fixture path.
4. VND-001 item 29 and AT-PLG-04 item 5 had no registered-bridge test against
   a real daemon. Added `apps/desktop/src-tauri/tests/daemon_bridge_support/plugins.rs`
   `plugins_registered_bridge_and_arcctl_json_return_the_same_daemon_record`
   (registered in `daemon_bridge.rs`).
5. Both runner coverage collections stopped on `arc-daemon --test
   worker_runtime`. Five tests failed: `controlled_slow_database_does_not_block_health_and_cli_recovers`,
   the two `health_completes_while_*_is_deliberately_stalled` tests and
   `saturated_sig{int,term}_finishes_within_five_seconds`. The plain workspace
   run passed. Cause: a fixture race in code this mission did not change.
   When `/` has at most 10 % free (`arc-meter` `snapshot.rs`) or memory
   pressure is elevated, the production `resource_audit.rs` task appends a
   `resource.pressure` row through a client DB queue slot. It polls every
   250 ms after the first Meter snapshot, so a slow first native sample
   (instrumented build, loaded host) moved that append into the window after
   the gated doctor is held. It then filled one of the two queue slots, and
   the second queued doctor was refused. In the release tests that refusal is
   an `error` reply; in the signal tests the freed request slot let the
   rejected HELLO be answered (`expected closure: Ok(1)`). A coverage build
   adds about 21 GB, which took this host below 10 % free. Reproduced locally
   at 7.9 % free: with a 300 ms first sample and a 700 ms saturation delay,
   all five failed with the runner's messages. Repair, in the test file only
   (`worker_runtime.rs`): the saturating modes pass the daemon's own Meter to
   `lifecycle::supervise_with_source`. The child waits for the first snapshot
   and for the `resource.pressure` rows the observer appends for it to
   commit, then prints `bounded-child:settled`, and `spawn` waits for that
   marker. Under the same forced conditions all five now pass. The full
   instrumented target passes 185/185, and so does the plain target. No
   assertion changed. Whether baseline `562e55b5` fails the same way under
   coverage was not run. The race is in baseline code and depends only on
   host disk or memory state, so it is expected to.
6. Runner coverage collection 2 stopped on `arc-daemon --test
   transport_unit`, in
   `audit_job_security::production::job_classified_queued_admitted_completed_and_failed_follow_real_cli_transitions`.
   `read_frame` returned `WouldBlock` (os error 35). Cause: a fixture defect
   in baseline code this mission did not change. The test's `accept` helper
   (`phase1_event_audit/job_security/production.rs`) polls a non-blocking
   listener. On macOS the accepted `UnixStream` inherits that O_NONBLOCK flag,
   so the 60 s read timeout had no effect. When the slower instrumented child
   connected before it wrote its barrier frame, the read failed at once. The
   same file's `Relay` accepted its clients the same way. A client whose first
   frame had not arrived yet was dropped, because `read_frame` failed with
   `WouldBlock`. Repair, in that test file only: both accepted streams call
   `set_nonblocking(false)` before their timeouts are set, as
   `support/native_exec.rs` and `lifecycle/offline.rs` already do. No
   assertion changed. Of the other helpers checked, `support/journey.rs`
   accepts no connections, and the accept loops in
   `phase1_event_audit/lifecycle/offline.rs` and `support/native_exec.rs`
   already reset the flag.
7. Runner coverage collection 1 stopped on `arc-daemon --bin
   arc-reaper-daemon-fixture`. The runner did not keep that run's output, so
   the failing test is not in its evidence. Locally the target passed alone:
   6/6 plain runs, 4/4 with the native root volume forced to 8 % free, and
   12/12 with four concurrent copies (174/174 tests each). Forcing the
   pressure audit's trigger alone therefore did not reproduce it, so the
   shared pressure-audit slot from repair 5 was not shown to be the cause
   here. Built with the
   runner's instrumentation (`cargo llvm-cov show-env`) and run as four
   concurrent copies, one of 15 runs failed
   `db_worker::tests::execution_deadline_interrupts_sql_before_response_deadline`
   at `recover`: `Err(Deadline)`. Cause: a fixture timing defect in baseline
   code this mission did not change. The test set the whole worker's
   `execution_timeout` to 80 ms to interrupt its billion-row query. That
   budget also bounded the recovery doctor (integrity check plus schema
   assessment), which an instrumented, loaded host can exceed. Repair, in
   `db_worker/tests.rs` only: the test keeps the file's standard 1 s
   execution budget from `config()`, which every sibling test uses. That is
   still far below the 60 s response deadline, and the query cannot finish
   inside it, so the asserted `Deadline` still comes from the execution
   budget. No assertion changed. The same source file is compiled into
   `db_worker_unit` and `worker_runtime`, so this one fix covers those
   targets too. Two prerequisites showed up while reproducing, and both are
   met in the runner's workspace build: run alone, the target needs the built
   `arcctl` and `arc-exec-fixture`. Without the latter,
   `real_cli_executes_once_when_replies_are_lost_before_and_after_commits`
   fails with `SPAWN_FAILED`, the likely cause of the single local
   `SPAWN_FAILED` recorded below.

Evidence. The runner's check is the execution evidence. On this host, every
daemon-starting test fails at its fixture lock because the per-user temporary
folder is refused. For a local diagnostic only, the integration task pointed
`arc_core::runtime_root()` at `/tmp`, then restored it (the `arc-core` diff
is empty). Under that redirect the results were:

- the new desktop test: 1/1 in 0.22 s;
- `plugins_detection`: 11/11 in 3.52 s;
- `plugins_descriptors`: 2/2 in 0.15 s;
- `plugins_cli`: 3/3 in 0.29 s;
- `plugins_single_daemon`: 2/2 in 0.30 s;
- the arc-daemon `plugins` unit tests: 16/16.

`long_lease` and the R-006 `managed_exec` tests could not run, because their
fixture `cc` is refused the temporary folder. The runner measured
`long_lease` at 6/6 in 5.26 s in the lane review.

Row outcomes: VND-001, VND-004, AT-PLG-04, VND-006, TRF-019 and R-006 are
Complete, and every HOST item has a named test. Phase 2 moves from 9
Complete, 6 Partial, 27 Pending and 1 Blocked to 15, 6, 21 and 1 of 43.
Phase 0 stays at 22, 1, 0 and 17 of 40, and Phase 1 at 67, 2, 0 and 2 of 71.
Independent QA wrote `.arc-verify/phase-2-vendor-catalogue/qa.md` for
snapshot `1e03914e`. Its two blocking defects are repaired above: B1 by
repair 4 and B2 by repairs 1-3. No row has an unresolved QA blocker.

Follow-ups, none of which blocks a row:

- G-03, ADR-006 and R-001 now have named tests for some items and could move
  to Partial in a later cycle.
- The `long_lease` WATCH test depends on a 3 s token interval.
- The WATCH bucket is not yet in the audited startup configuration.
- Ten hung version queries would reach the 20 s assembly bound.
- A pre-release version such as `2.1.327-beta` parses as in range.
- The production pressure audit takes a client DB queue slot, and a refused
  append counts in `DbRejected`. Whether it should use the maintenance
  position, as retention does, is a product decision.
- `worker_runtime`
  `db_worker::traffic::fault_tests::real_cli_executes_once_when_replies_are_lost_before_and_after_commits`
  failed once locally (`SPAWN_FAILED`) and passed in the three later runs.
  In repair 7 the same test, compiled into the reaper fixture, failed 3/3
  with `SPAWN_FAILED` while `arc-exec-fixture` was unbuilt and passed once it
  was built. That unbuilt prerequisite is the likely cause.
- Verification attempts 4 to 11 failed only the cycle-evidence check:
  `.arc-verify/phase-2-vendor-catalogue/qa.md` (7,998 bytes) describes the
  TRF-019 lease tests but never names the row id `TRF-019`, which the
  verification contract requires. qa.md is owned by task-qa and this task
  does not write it. A size-neutral fix for its owner: prefix the bullet
  "The DEV_SERVER lease is visible while BUILD is granted:" with
  "TRF-019: " (+9 bytes) and shorten "line and file counts." to
  "line counts." (-9 bytes), leaving 7,998 bytes. No statement changes.

### Phase 2 vendor lifecycle integration

Cycle `phase-2-vendor-lifecycle`. Accepted committed baseline
`8f8592d3a8a0c29977810dcdc6a8a3dab18b9981` (tree
`f87d0257f02bc46ec00d5bcbc0fa4fd6ccb35add`). The integration task started
from snapshot `dd05e349213de303699feb8f7865a152f9811b98` (tree
`2696cfdcecd563d6d425baa18d24ed6dd881638c`), which merges the contract task
and Lanes A, B and C. Its own edits are uncommitted in that workspace, and the
runner's check of the integrated tree verifies them. The selected items and
their named tests are in [Other Phase 2 rows](#other-phase-2-rows).

Wiring. Lane C's `plugins health` reads Lane A's switch through
`plugins.switch.v1.get` and reports a vendor that is OFF as `off`, without
probing it. The new `arc-cli --test plugins_cli`
`health_switch::health_reports_off_for_a_switched_off_vendor_and_pass_for_the_others`
installs the three hooks with built `arcctl`, switches Cursor OFF with built
`arcctl plugins disable cursor` against a real daemon, and asserts Cursor
`off` with no probe job, Claude Code and Codex `pass` each with a probe job,
`plugins list --json` showing `enabled` Observed (Cursor false, the others
true) with catalogue information for all 11 vendors, and all three `pass`
after `enable`. The Plugins view mounts both `PluginsVendorSwitch` (Lane A)
and `PluginsCatalogueInfo` (Lane C).

Repair. `arc-daemon --test plugins_detection`
`full::vnd_001_item_29_arcctl_json_is_the_daemon_record_for_its_working_directory`
failed in the full run and alone: `arcctl plugins list --json` now
negotiates `plugins.catalogue.info.v1`, so its descriptors carry `info`,
while the test compared them with a record requested without it. The test
now compares with the daemon record requested with `catalogue_info: true`
for the same root. Every other assertion is kept and no product behaviour
changed.

Row outcomes: VND-007, VND-008, VND-012, VND-014, VND-015 and AT-PLG-03 are
Complete; VND-010 and VND-011 are Blocked, with only EXTERNAL item 2
remaining. G-03, ADR-006 and R-001 keep their status: G-03's item has no
named passing test. Phase 2 moves from 15, 6, 21 and 1 to 21 Complete,
5 Partial, 14 Pending and 3 Blocked of 43. Phase 0 stays at 22, 1, 0 and 17
of 40, and Phase 1 at 67, 2, 0 and 2 of 71. No customer or revenue effect is
claimed. Independent QA is reported in
`.arc-verify/phase-2-vendor-lifecycle/qa.md`; the wave-2 task reviews
recorded no blocking finding.

Follow-ups from the task reviews, none of which blocks a row:

- VND-008 item 2: the installers never read `ARC_PLUGINS_SYSTEM_ROOT`, so
  the fixture system-root snapshot cannot change; the guarantee rests on
  `vnd_008_system_global_and_managed_scopes_are_rejected` and on writes
  confined to HOME or the workspace.
- AT-PLG-03: the held-lock signal test runs before any write; the in-window
  restore is shown in-process through the existing checkpoint hooks, and the
  signal mask covers only the installing thread.
- Claude Code and Codex journal the settings file only after
  `write_with` returns Ok; a publish followed by a cleanup error would leave
  the settings unrestored.
- The health probe takes "one new job" as the difference of two recent-job
  reads, so a concurrent unrelated job could cause a false observe-path
  failure.
- The gate's added PreToolUse latency against a real daemon is printed by
  the Lane A bypass test to captured stderr and is not yet recorded.

### Phase 2 fallback grades and plugin trust integration

Cycle `phase-2-fallback-trust`. Accepted committed baseline
`c5522518917bde138ebddcf9e7624c2515021325` (tree
`a24aa7ff582273bfd692aa5d39f45da5e0833348`). The integration task started
from snapshot `ec7373a8fa6c96f43ffa9990e9e86b89674df287` (tree
`fcb688d27cbd89892d0b3278454f9619db224975`), which merges the contract task
and Lanes A, B and C. Its own edits are uncommitted in that workspace, and the
runner's check of the integrated tree verifies them. The contract is
`.arc-verify/phase-2-fallback-trust/contract.md`; the selected items and
their named tests are in [Other Phase 2 rows](#other-phase-2-rows).

Wiring. No lane connection was left open. `main.rs` declares each
process's role once through `client_role`: `hooks run <vendor>` (the Cursor
Guard included) is that vendor's adapter, `hook-exec --arc-vendor` is its
hook-exec route, and `arcctl launch`, `plugins package` and every other
command are the trusted CLI, which declares nothing. The Guard and the
launcher send only read, job, lifecycle and observe operations, none of
which is on the destructive list, so the operations check never refuses
them. The daemon advertises `client.identity.v1` and `plugins.install.v1`.
The integration edits are documentation only: the contract's wave-1 stub
wording and the `record::record(&InstallRecord)` signature, the `com.openai`
`id` key the Lane B validator allows, a note in `docs/managed-exec.md`, and
the `managed_roots` doc in arc-storage `attribution.rs`.

Runner failures. The last runner check before this task (log
`2026-11-27T03-03-07-417Z`, scoped to arc-cli, arc-daemon and arc-storage)
failed one test in the full run,
`managed_exec` `phase1_savings::usage_summary::phase1_savings::cancellation::observer_group_stop_and_continue_reach_the_noninteractive_workload`
(its 60 s group-stop watchdog), which passed when its target ran alone and
in every earlier check of this cycle. It is recorded as nondeterministic,
not repaired. An earlier lane check failed `traffic_native_tools`
`suite::go::direct::go_offline_success_failure_and_source_barriers` once
(BrokenPipe), and it passed in later checks. Neither test is in a file this
cycle changed.

Measured durations of the new test binaries in that runner check:
`guard_grade` 7 tests in 1.38 s, `managed_launcher` 5 in 2.52 s,
`codex_package` 6 in 0.06 s and `plugin_trust` 13 in 1.38 s, each under
15 s.

Scope and boundaries. The Guard is the explicit `hooks install cursor
--grade guard` fallback, and the default Cursor install stays
byte-identical. The launcher's Proven attribution counts the process tree
ARC launched under the vendor the user declared; ARC does not verify which
program ran, and an inner `arcctl exec` build is its own root. The client
identity is declared, not OS-attested: undeclared and protocol-1 peers are
the trusted CLI, so this does not defend against a same-user process that
never declares a role. The foreign non-root binary owner case is covered
only by the arcctl unit test
`hooks::install_notice::trust_review::tests::binary_owner_must_be_the_current_user_or_root`,
because an unprivileged test cannot change a file's owner. The Claude Code
and Codex installers now journal the settings file before publishing, so a
publish followed by a cleanup error restores the previous bytes (`binary`
`install_transaction::journal_restores_the_previous_settings_when_cleanup_fails_after_publish`),
which repairs the follow-up recorded in the vendor-lifecycle cycle.

Row outcomes: ADR-006, R-001, ADR-013 and R-016 are Complete; AT-PLG-02 and
R-002 are Blocked, with only their EXTERNAL item remaining (AT-PLG-02 item 3,
R-002 item 2). The task-2, task-3 and task-4 reviews recorded no blocking
finding.
Phase 2 moves from 21 Complete, 5 Partial, 14 Pending and 3 Blocked to 25 Complete, 4 Partial, 9 Pending and 5 Blocked of 43.
Phase 0 stays at 22, 1, 0 and 17 of 40, and Phase 1 at 67, 2, 0 and 2 of
71. Nothing was
published or submitted, and no customer or revenue effect is claimed.
Independent QA is reported in `.arc-verify/phase-2-fallback-trust/qa.md`.

### Phase 2 vendor adapters integration

Cycle `phase-2-vendor-adapters`. Accepted committed baseline
`bce7aa05ab68ff86f6f2e0d735b44d33c70c2708` (tree
`7f968a60003420d02ad556de822c7910951ba17e`). The integration task's first
attempt started from snapshot `e5bec5f23ff2e5eb6f497bc10ed85075271beafa`
(tree `e04173fd9fef797564f0c3957fdcb8a486cf648b`), which merges the contract
task and Lanes A, B and C. Its second attempt started from snapshot
`5278e82bf45fbbea9830211161b2cb2dbfb633ac` (tree
`23a59cec72e8687418e4a020b23d5e74ef1dbb2b`), which adds the first attempt's
edits and Lane B's QA repair. Its own edits are uncommitted in that
workspace, and the runner's check of the integrated tree verifies them. The contract is
`.arc-verify/phase-2-vendor-adapters/contract.md`; the selected items and
their named tests are in [Other Phase 2 rows](#other-phase-2-rows).

Test groups named there (`vendor_lane_a`, `vendor_lane_b`, `vendor_lane_c`
and `plugins_single_daemon` are `arc-cli` test targets): `round_trip` is
the eight install tests that run the notice, the dry run, install in each
documented scope, health and the printed Undo verbatim, restoring every file
byte for byte; `journey` is the eight runtime tests, through the installed
hook, built `arcctl`, a real daemon and the offline `cargo` stub, in which
the rewritten or Guard-named command waits on a held Build permit and then
starts exactly once with unchanged argv, cwd, environment, streams and exit
status, a denial starts nothing, a redelivered event joins the same job,
switch-OFF passes through and an unreachable daemon fails open; `vnd_009`
is the three Lane C duplicate-event tests for claude-code, codex and cursor;
`eleven` is
`plugins_single_daemon::at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`.

Wiring and descriptors. The eight descriptor modules in
`crates/arc-daemon/src/plugins/descriptors/vendors/` now declare an ARC
adapter (version 1) with `contract-test` only on the paths a lane test
proves: `tool.pre` and `command.rewrite` with a `Rewrite` path for
Antigravity, Grok Build, Qwen Code (PreToolUse), Pi (`tool_call`) and
OpenCode (`shell.hook("create.before")`); `tool.pre` and `command.block`
with a `Guard` path for Kiro and Command Code (PreToolUse) and DeepSeek
Harness (`tools/pre-execute`). Every other hook is `unsupported`, every
other capability `documented`. No new adapter declares a tested host range,
because no event was recorded from a real vendor binary, so each resolves to
Observe with its reason and never to Rewrite or Managed (arc-daemon unit
`descriptors::tests::the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range`).
VND-004 item 3 and AT-PLG-04 item 3, which concern vendors without an ARC
adapter, now apply to no vendor; the eight are Observe "outside tested range
(none tested)" in the same tests. `catalogue-cases.json` and
`catalogue-info-cases.json` were regenerated with `ARC_PLUGINS_CASES_EXPORT`
and `ARC_PLUGINS_INFO_EXPORT`; the catalogue information now gives every
vendor its `arcctl hooks install <id> --scope user` call to action, with
ARC-tested macOS only where the vendor's page names macOS. The desktop
fixtures `plugins-cases.ts` and `plugins-catalogue-info-cases.ts` and the
arcctl render tests were updated to those records; `plugins.generated.ts`
did not change.

Repairs. The Codex uninstall left `"PreToolUse": []` (and any `hooks`
object or file) that ARC's install had created. The identity sidecar now
records the containers and the file ARC's install created
(`crates/arc-cli/src/agent_hooks/codex/identity.rs`), and uninstall removes
exactly those once empty, restoring the original bytes; regression tests
`hooks::codex::installer::identity::tests::*` and
`binary` `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes`.
`agent_test_journey` `codex_journey` now asserts the restored original
instead of the leftover empty array. The shared `json_hooks` installer
gets the same created-container cleanup
(`json_hooks::tests::uninstall_removes_what_arc_created_and_restores_what_existed_byte_for_byte`)
and matches ARC's entry in the number-unmasked view of the settings, so an
entry shape carrying a JSON number still matches after a re-parse
(`json_hooks::number_tests::an_entry_with_a_number_still_matches_after_a_reparse`).
No lane test assertion changed.

Measured durations in this task's second-attempt targeted run:
`vendor_lane_a` 7 tests in 2.43 s, `vendor_lane_b` 9 in 3.51 s,
`vendor_lane_c` 10 in 3.29 s and `plugins_single_daemon` 3 in 1.46 s, each
under 15 s.

Scope and boundaries. `eleven` drives each vendor's installed entry point:
the hook command in its documented file, or, for the generated Pi and
OpenCode files and the DeepSeek Harness Cordis plugin, the
`'<arcctl>' hooks run <id>` those files embed; loading those files through
bun with fixture hosts that call the documented signatures is proven in
`vendor_lane_b` and `vendor_lane_c`. DeepSeek Harness documents only its
profile (user) layer, so it has no workspace scope; its plugin names each
event by the documented `ToolExecution` ids `rootCallId` and `callId`, and
its registration by absolute path in the home layer is ARC's inference from
the overlay docs. Kiro documents no tool-call id, so its documented payload
gives an unkeyed managed command that is not attributed to Kiro, and
VND-009 items 1-2 remain open for Kiro; `eleven` sends Kiro's documented
payload without a tool-call id. The Kiro documentation was checked again on
2026-11-27: kiro.dev/docs/cli/hooks/ now redirects to kiro.dev/docs/hooks/;
the only identifier in the Pre Tool Use example on
[types](https://kiro.dev/docs/hooks/types/) is `session_id`; and
[actions](https://kiro.dev/docs/hooks/actions/) documents no identifier
field or environment variable. A key derived from the session and command
text is not used. The daemon admits a repeated key as a duplicate, with no
job, queue entry or permit (`crates/arc-cli/src/exec/governor.rs`,
`Admission::Duplicate`). A second, real identical build in one session
would then join the first build's job and run outside the Build queue. The
Managed Launcher records one job per launched
Kiro process tree. It does not link an individual tool call to its job, so
it does not prove these items either. OpenCode names no ids, so the generated
plugin names one call per event object. No live vendor session, real vendor binary or marketplace was
used, and the Managed Launcher (`arcctl launch kiro|command-code`) stays a
fallback the user selects.

QA findings. The independent QA of the lane snapshot
(`.arc-verify/phase-2-vendor-adapters/qa.md`) named four blocking findings.
B1 (DeepSeek Harness identity) was repaired by Lane B: the plugin keys only
on the documented `rootCallId` and `callId`. B2 (Kiro has no documented
tool-call id) cannot be repaired from the documentation, so Lane B's test
asserts the documented limit and VND-009 keeps items 1-2 open for Kiro. B3
(no Codex round trip in both scopes) and B4 (no 11-vendor test, unpromoted
descriptors) are this task's `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes`,
`eleven` and the descriptor promotion above.

Row outcomes: VND-002, VND-005, AT-PLG-01, DEC-002, G-03 and ADR-001 are
Complete; DEC-021 and DEC-024 are Blocked, with only their EXTERNAL item
remaining (DEC-021 item 1, DEC-024 item 2); VND-009 is Partial, Remaining:
items 1-2 for Kiro, because Kiro documents no tool-call id. VND-009 moves
from Pending to Partial, so the goal's 32 Complete target is not met.
Phase 2 moves from 25 Complete, 4 Partial, 9 Pending and 5 Blocked to 31 Complete, 1 Partial, 4 Pending and 7 Blocked of 43.
Phase 0 stays at 22, 1, 0 and 17 of 40, and Phase 1 at 67, 2, 0 and 2 of
71. Nothing was published or submitted, and no customer or revenue effect is
claimed.

### Phase 2 packages and SDK integration

Cycle `phase-2-packages-sdk`. Accepted committed baseline
`42e283883cd4c4b177a57c8596c601b54d5d55e5` (tree
`f99ca113f3618404869eb2ee891a9415d5a0ae43`). The integration task's third
attempt started from snapshot `909e274471d01ff3b1e48d36be759b35c97c640f`
(tree `9da689cb01784ed6e7b733873910980a9c1868ea`), which merges the
contract task, Lanes A, B and C with their QA repairs (task-2 attempt 3,
task-3 attempt 4, task-4 attempt 4) and this task's earlier attempts. Its own
edits are uncommitted in that workspace, and the runner's check of the
integrated tree verifies them. The contract is
`.arc-verify/phase-2-packages-sdk/contract.md`; the selected items and their
named tests are in [Other Phase 2 rows](#other-phase-2-rows).

Test targets named there (`arc-cli` test targets): `vendor_packages_a`
holds the claude-code, qwen-code and antigravity `vnd_003` tests;
`vendor_lane_b` holds the pi, opencode and deepseek-harness `vnd_003` tests,
moved there from `vendor_packages_b` to keep that binary under 15 s;
`vendor_packages_b` holds the five `vnd_017_community` tests; `plugin_update`
holds the eleven `vnd_016` tests and its seam test; `codex_package` is unchanged apart from its
refusal case, which now names the hook-only vendors `cursor` and `kiro`.
Each test runs built `arcctl` and a real daemon with a cleared environment,
a temporary HOME, an explicit PATH and explicit socket, database and
trusted-key paths.

Measured durations in this task's targeted run, each under 15 s:
`vendor_packages_a` 4 tests in 4.10 s, `vendor_packages_b` 6 in 4.02 s,
`vendor_lane_b` 12 in 9.59 s, `plugin_update` 12 in 2.26 s and
`codex_package` 6 in 0.35 s. The arc-ipc unit tests under `plugins::` (16,
including `plugins::sdk_typescript::sdk_contract_is_current_without_writing`),
the arc-daemon unit tests `package_update_dispatch` and
`operations_capability` (3), the arcctl unit tests under `plugins::` (50)
and the four `binary` `plugin_switch` tests, which include the three VND-007
`switch_off` cases, also passed.

Wiring. No lane requested an `install_core` change, and no lane behaviour
was changed. The contract's refusal wording matches the delivered and
tested text, `UNTRUSTED_ADAPTER: the package update review failed
({check}).` The daemon records refusals over the authenticated session;
it does not yet advertise a `plugins.update.v1` capability.

QA. The first independent QA attempt reviewed snapshot `55e04064` and
named four blocking defects, each now repaired by its owning lane and
covered by a regression test:

1. Codex install re-encoded, and could delete, a user's
   `~/.agents/plugins/marketplace.json`. Repaired by task-4 attempt 3:
   ARC's entry is spliced in and cut out byte for byte, and the file is
   deleted only when it equals the file ARC creates from nothing
   (`plugin_update`
   `marketplace::vnd_016_a_user_codex_marketplace_is_restored_byte_for_byte`).
2. The DeepSeek Harness install re-encoded, and could delete, a user's
   `~/.dsh` profile manifest. Repaired by task-3 attempt 3 with the same
   splice, and a profile already selecting ARC's bundle is refused with
   `PLUGINS_INSTALL_PRESENT` (`vendor_lane_b`
   `package_deepseek_harness::vnd_003_deepseek_harness_allowed_keys_determinism_install_single_start_and_byte_exact_undo`,
   which seeds non-canonical user bytes and QA's collision manifest).
3. Claude Code uninstall deleted a user settings file holding exactly
   `{\n}\n`. Repaired by task-2 attempt 2: deletion follows install-time
   absence (`vendor_packages_a`
   `claude_code::vnd_003_claude_code_package_generates_installs_governs_and_undo_restores`
   seeds that file and restores it through the printed Undo).
4. `--out dir/ --with-manifest` wrote the manifest inside the package.
   Repaired by task-4 attempt 3: the manifest path drops a trailing `/` or
   `.` for both writer and reader (arcctl unit tests under
   `plugins::package::signed::tests`, and the `plugin_update` end-to-end
   test passes `--out` and `--package` with a trailing `/`).

The second QA attempt reviewed snapshot `a9873080` and confirmed those four
repairs. The integrated qa.md (`.arc-verify/phase-2-packages-sdk/qa.md`)
is the third attempt and reviews commit `a8b3dd1d` (tree `9da689cb`). It
confirms that the two assertions that could not fail at `a9873080` were
repaired by their owners, and names two blockers, both in this file and
both repaired here: the VND-016 interrupt citation and the stale counts,
limits and follow-ups of this record. It also names the
`stderr.queued() == filled` check in `interrupt.rs` as unable to fail; the
test's fail-capable checks are the published-bytes wait, the `written:`
line and the byte-for-byte restore, and rewording that check is a
follow-up for task-4's file.
Task-4 attempt 4 moved the built-binary interrupt test to
`interrupt::vnd_016_an_interrupted_update_restores_the_previous_bytes`; the
signal now reaches built `arcctl` after it has published the changed
skill, and the journal restore is asserted. The cancel at the package lock
is `interrupt::vnd_016_a_cancel_while_waiting_for_the_package_lock_writes_nothing`.
Task-3 attempt 4 added the arcctl unit
`plugins::envelope::tests::the_entry_point_refuses_an_official_id_by_itself`,
which fails if the entry point alone stops refusing official ids. The rows
below were set after these repairs. qa.md describes its snapshot and is not
rewritten.

Scope and boundaries. No live vendor session, real vendor binary, vendor
extension manager, marketplace or release channel was used; update tests
sign with fixed-seed Ed25519 keys (`ed25519-dalek`, verification only, with
the workspace `sha2` for checksums). The Qwen extension format documents no
hook, so the Qwen package adds context only; Qwen governance is
instruction-driven through the installed context file and the `arcctl exec`
route it names, not package-enforced. A workspace-scope Claude Code install
writes the marketplace's absolute path into the project's
`.claude/settings.json`. Follow-ups, not claimed: `arcctl hooks install`
after a package install is not refused (only the reverse is); Antigravity
runs the hook with the project, not the plugin root, as working directory;
the community cases repeat the official contract steps inline rather than
from one shared case table; the daemon advertises no `plugins.update.v1`
capability; the read-only-directory restore test needs a non-root user; and
an update now pauses inside its journal window while nothing reads its
stderr, a signal then taking effect once output resumes, with rollback
intact. No descriptor rises above `contract-test`, the
community adapter is absent from the catalogue and its jobs keep every
vendor column NULL, no migration was added, and AT-PLG-02 and ADR-013 are
unchanged.

Workspace duration (fourth attempt). The runner's check
`2026-11-28T03-18-55-342Z` ran `cargo test --workspace --no-fail-fast` in
1,530.7 s against the 1,200 s limit (1,511.4 s inside 129 binaries). Three
tests failed and passed alone, each on a product deadline under load: the
arc-reaper fixture's `schema_assessment_...` (`Err(Deadline)`),
`vendor_lane_c` `vnd_009_claude_code_duplicate_event_joins_the_same_job`, and
`agent_test_journey` `at_trf_05_nested_hook_test_shares_the_root_test_permit`,
which spent its 60 s watchdog while every other test of that binary waited
on the shared fixture lock. That run's meter samples record 8.94 GB of a
10.74 GB swap ceiling in use and its Bun suite took 162.9 s. Targeted runs
of the same tree in this attempt, binary alone, against that full run:
`agent_test_journey` 12.52 s (129.98 s), `vendor_lane_c` 7.93 s (37.72 s),
`arc-cli` `governor` 22.47 s (44.02 s), `managed_exec` 134.20 s (165.11 s),
`process_attribution` 50.85 s (55.04 s) and `traffic_policy` 94.66 s
(94.77 s). The runner's quiet-host check of 2026-11-27T03:36Z ran 123
binaries in 1,015.1 s; this cycle's four binaries took 28.1 s of the
contended run. Every daemon test holds one per-user lock
(`<runtime root>/arc-fixtures-<uid>.lock`), because the production daemon
admits one instance per user (`arc_core::instance_anchor`), so daemon tests
are serial across the whole host: `managed_exec` took 134.07 s with one
test thread, the same as with eight. Its longest cases are the 13 outage
modes of `fallback_environment`, `fail_open` and `fallback_descriptors`
(14.6, 14.4 and 12.6 s), and in `traffic_policy` the Meter-publication and
start-rate-refill waits of `r_014_slow_consumer_...` (45.2 s) and
`dec_013_...` (41.3 s); each is bounded by a product deadline or cadence.
Repair: AT-TRF-05 now fails as soon as the managed root's standard error
stops being a prefix of the direct run's, through
`agent_test_journey::stage::Run::until_quiet`, instead of waiting out the
watchdog when a wrapper writes a fail-open notice such as
`TRACKING_UNCERTAIN`. The final stream equality it anticipates is
unchanged, as are the waits' conditions. `agent_test_journey` passed 10 of
10 in 16.15, 4.95 and 4.83 s afterwards. No test was ignored, removed or
weakened, and no product code changed. The `traffic_native_tools` targets
were not run here: SwiftPM's `sandbox-exec` is denied in this Actor's
sandbox. This attempt does not remove 331 s of uncontended test time; the
runner's next full run decides the duration, traceability, coverage and
harness gates.

Coverage gate (fifth attempt). The runner's check
`2026-11-28T04-18-31-170Z` passed fmt, clippy, the workspace run (1,185.1 s)
and the Bun suite, and failed final-gates on coverage, so the harness step
never ran. Collection 1 failed with REPORT_FAILURE: `llvm-profdata merge`
with `--failure-mode any` rejected `arc-32119-3817755656484692229_0.profraw`
("file header is corrupt"), a profile cut short while it was being written.
Collection 2 failed with TEST_FAILURE: 4 of 187 tests of
`arc-recovery-daemon-fixture`. Each cause and its repair is in test code
only. No product code changed and no assertion was removed:
- `schema_assessment_cancellation_deadline_and_shutdown_keep_worker_owned`
  also failed in the previous check. Its doctor ran with a 100 ms execution
  budget. On a loaded host the integrity check that runs before the gated
  assessment can exceed that, so either the gate never opened (Timeout at
  `schema_tests.rs:44`) or the recovery doctor returned `Deadline`. The test
  now uses a 60 s budget. In the deadline case, a request that expires
  before reaching the assessment is retried with a doubled window; the test
  waits on the worker's outstanding gauge to see it end. The asserted
  request still expires while the assessment is gated. With a 300 ms delay
  injected before the integrity check, the old test failed at
  `schema_tests.rs:44:56` after 60 s and the new one passed.
- `queued_deadline_is_absolute_and_expired_job_is_not_started`: `recover()`
  treated a `Deadline` from the worker's 1 s execution budget as a failure.
  It now asks again under the same 60 s bound and still requires a completed
  doctor. With every second doctor delayed 1.2 s, the old helper failed at
  `tests.rs:134:61` and the new one passed.
- `production_writer_admission_launch_and_reads_use_published_pressure`: a
  Launch whose launch fence (`MAX_LAUNCH_FENCE_MS`, 2 s) expires before
  COMMIT returns a retryable `DB_BUSY` and retracts its own marker. The
  fixture's `policy()` now retries a Launch `DB_BUSY`, as `arcctl exec`
  does. With the first two Launches forced to Busy, the old fixture failed
  at `policy_fixture.rs:214` and the new one passed.
- `real_cli_executes_once_when_replies_are_lost_before_and_after_commits`:
  `arcctl` bounds each attempt to 600 ms and retries on a new connection.
  The single fixture thread could accept an abandoned connection whose peer
  had already closed (`NotConnected` at `traffic_fault_tests.rs:93`). It now
  skips that connection and serves the retry.

Targeted instrumented runs used `-C instrument-coverage`, the flags
cargo-llvm-cov 0.6.21 reports, with `LLVM_PROFILE_FILE` set to
`arc-%p-%m.profraw`:
- `arc-recovery-daemon-fixture` passed 187 of 187 in 8.83 s, and
  `arc-reaper-daemon-fixture` passed 187 of 187 in 11.53 s. Their 86
  profiles merged with `-failure-mode=any`.
- Two rounds of eight copies of the two binaries running at once on this
  8-CPU host passed 16 of 16, and their 688 profiles merged.
- Uninstrumented, the recovery, reaper and pressure fixtures each passed
  187 of 187.

The process that wrote the corrupt profile could not be identified:
- The runner removed that collection's profile directory, and no record of
  which pid belonged to which binary survives.
- The profile's module signature matches none of `arcctl`, `arc-daemon`,
  `arc-exec-fixture` or the two fixtures built here. This is inconclusive,
  because the runner's workspace `--all-targets` build unifies features
  differently.

Two causes remain possible. The shared fixtures wait for any child they
expect to exit and send SIGKILL only during cleanup, so a kill could still
land while a child is writing its profile. Alternatively, the volume could
have filled: the check started with 41.2 GiB free, and each instrumented
process writes a profile of about 2 MB. The runner's next check decides the
coverage and harness gates.

Row outcomes: VND-017 is Complete; VND-003 and VND-016 are Blocked, with only
their EXTERNAL item remaining (VND-003 item 3, VND-016 item 2); VND-013 is
Blocked under rule B. The §7.3 L625 clause row stays Partial: the VND-007
`switch_off` tests prove per-vendor plugin pass-through, and no test drives
an installed hook under the global Governor OFF switch. VND-009 stays
Partial for Kiro. Phase 2 moves from 31 Complete, 1 Partial, 4 Pending and
7 Blocked to 32 Complete, 1 Partial, 0 Pending and 10 Blocked of 43. Phase 0
stays at 22, 1, 0 and 17 of 40, and Phase 1 at 67, 2, 0 and 2 of 71. Nothing
was published or submitted, and no customer or revenue effect is claimed.

## Phase 3 project, Docker and telemetry sweep

Finite closing lists for the 23 rows selected by cycle
`phase-3-sweep-foundation` and their six §15.5 switch rows. Each list is
derived only from the SRS lines it cites (`L` = line of
[ARC_SRS_2026-11-06.md](ARC_SRS_2026-11-06.md)). **HOST** items are proved by
a named production-path test on this macOS host: built `arcctl` or the
registered desktop bridge, then a real daemon, in a temporary HOME with
fixture Git repositories, an offline docker stub on an explicit PATH, or a
loopback HTTPS receiver with a fixture CA. **EXTERNAL** items need a live
Aptabase service, a real Docker Engine, Windows/WSL, or a measurement this
host cannot make. A HOST item without a named passing test is remaining
work, not Blocked. The contract task (wave 1) writes these lists and changes
no status; the integration task names the lane tests and sets status. The
`Status:` line under each list is the integration task's (wave 3): a row is
Complete when every item is HOST and named, Blocked when only named EXTERNAL
items remain.

Contract tests already named: `seam_a`, `seam_b`, `seam_c` and `adapter`
are the `arc-cli --test sweep_contract` cases
`seams::seam_lane_a_switch_route_roots_list_and_zero_root_pass`,
`seams::seam_lane_b_unconfigured_docker_is_unavailable_without_path_lookup`,
`seams::seam_lane_c_telemetry_status_and_off_on_the_switch_route` and
`seams::an_adapter_role_cannot_register_roots_or_start_a_pass`. Storage
unit tests (`arc-storage --lib gc_ledger::tests::*`, `sweep_switch::tests::*`)
back the shared ledger and switch contract but are not production-path
evidence for a HOST item on their own.

### Lane A — Project Sweep (§12.14, L1621-L1645)

#### SWP-026 — register, remove and pause roots (L1610; L1623; L2145; L2159)

1. **HOST** — `arcctl sweep roots add <path>` registers a root through the
   daemon's `sweep.roots` operation and `list` shows it (L1610, L1623).
2. **HOST** — two roots coexist and are both listed (L1610 "복수").
3. **HOST** — `remove` forgets a root; it is no longer listed or walked.
4. **HOST** — `pause` stops scanning a root while it stays registered;
   `resume` restores it.
5. **HOST** — registration prints the scope and permanent-deletion notice
   once, before the write (L1610, L2159).
6. **HOST** — `sweeper.project_roots` turns ON with the first root and OFF
   when the last root is removed; each change writes one `policy.changed`
   row (L2145).
7. **HOST** — the same add/remove/pause/list through the registered desktop
   bridge command and its Settings control (L1623 "Settings").
8. **EXTERNAL** — registration of Windows/WSL paths (Windows host).
9. **HOST** — `list` shows each root's state, last and next scan, candidate
   count, protected count with its top reason, and reclaimed bytes (L1610;
   L1645 Activity).

Status: **Blocked** — items 1-7 and 9 pass; only item 8 (EXTERNAL, Windows host) remains. Items 1-6: `arc-cli --test sweep_project` `registration::swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch` and `registration::swp026_invalid_overlapping_and_unknown_roots_are_refused`; item 7: `arc-desktop --test registered_commands` `sweep::sweep_roots_registered_command_adds_lists_pauses_resumes_and_removes_through_the_real_daemon` through the registered `sweep_roots` handler and a real daemon, with the Settings control in `apps/desktop/tests/dashboard.test.ts` "list, add, pause, resume and remove go through the registered sweep_roots command with the notice before the write" and "an add with an uncertain outcome reads the folder list again and shows the daemon's observed state" (the bridge reports every failure after a sent write as `uncertain`, so the control reads the daemon's list again); item 9: `arc-cli --test sweep_project_more` `roots_list::swp026_root_list_reports_each_roots_candidates_protections_and_reclaimed_bytes` and `dashboard.test.ts` "each registered folder shows its state, readable scan times, candidate and protected counts with the top reason, and reclaimed size". Both roots clients negotiate `sweep.v1` first and send no `sweep.roots` to an unsupported peer: `arc-cli --test sweep_project_more` `negotiation::roots_commands_negotiate_sweep_v1_before_their_first_roots_request`, `negotiation::an_unsupported_or_invalid_advertisement_cannot_reach_a_roots_request`; `arc-desktop --test registered_commands` `sweep::sweep_roots_registered_command_negotiates_sweep_v1_before_every_sweep_roots_request` and `sweep::sweep_roots_registered_command_sends_no_sweep_roots_unless_the_daemon_advertises_sweep_v1`.

#### SWP-027 — periodic scan of Git repositories (L1611; L1625)

1. **HOST** — the scan is a low-priority system pass with a 24 h default
   period (next scan recorded 24 h after the last), plus
   `arcctl sweep run --now` (L1625).
2. **HOST** — only registered, active roots are walked (L1623, L1625).
3. **HOST** — only directories with `.git` count as repositories; a nested
   repository, a submodule and a worktree each count separately (L1625).
4. **HOST** — a non-Git folder is recorded in the inventory only and
   nothing under it is deleted (L1611, L1625).
5. **HOST** — candidates are the intersection of `git check-ignore --stdin`
   and the catalogue; no file content is read (L1625).
6. **HOST** — with `sweeper.scan_only` ON only the candidate and its
   estimated size are recorded: contents preserved, zero reclaimed bytes and
   no `gc.delete.*` audit row (L1645; L2144).

Status: **Complete** — items 1, 2 and 4: `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` (first periodic pass, next scan 24 h later, every blocking job of the pass at background priority as read back from the kernel through the `ARC_SWEEP_PRIORITY_FILE` seam, unregistered and non-Git folders without a ledger row) and `registration::swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch` (paused root not walked); item 3: `arc-cli --test sweep_project_more` `nested::swp027_nested_repositories_submodules_and_worktrees_count_separately`; item 5: `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` and `sweep_project_more` `contents::swp027_the_scan_never_reads_file_contents` (named pipes inside the candidate and in an ignored folder outside the catalogue would block any content read); item 6: `arc-cli --test sweep_project_more` `scan_only::sweeper_scan_only_records_the_candidate_and_estimate_but_deletes_nothing` and `arc-cli --test sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`.

#### SWP-028 — stale build output, 30 days (L1612; L1629-L1631; L2146)

1. **HOST** — a gitignored catalogue build output inactive 31 days is
   deleted with `sweeper.build_artifacts` ON and its reclaimed bytes are
   recorded (L1612).
2. **HOST** — the same output inactive 29 days is kept.
3. **HOST** — with `sweeper.build_artifacts` OFF it is kept.
4. **HOST** — a catalogue-named directory that is tracked (not gitignored)
   is kept.
5. **HOST** — every build-output name of L1631 is a candidate class.

Status: **Complete** — items 1-3 and 5: `arc-cli --test sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`; item 4: `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`.

#### SWP-029 — unused dependencies, 90 days (L1613; L1632; L2147)

1. **HOST** — with `sweeper.dependency_dirs` OFF (default) a 100-day
   `node_modules/` is recorded as a candidate with its estimated size and
   not deleted.
2. **HOST** — with the switch ON it is deleted on the next scan.
3. **HOST** — with the switch ON an 89-day dependency directory is kept.
4. **HOST** — `vendor/` is a candidate only when a lockfile exists (L1632).
5. **HOST** — every dependency name of L1632 is a candidate class.

Status: **Complete** — items 1-5: `arc-cli --test sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`.

#### SWP-030 — inactivity needs every condition; never atime (L1614; L1636-L1641)

1. **HOST** — a candidate whose newest mtime is after the cutoff is kept
   (L1637).
2. **HOST** — recent Git activity (HEAD reflog or index mtime) with the
   candidate updated afterwards keeps it, reason `recent Git activity`
   (L1638).
3. **HOST** — a process whose cwd is inside the candidate keeps it, reason
   `active process`; checked with native macOS process APIs (L1639).
4. **HOST** — a process holding an open file inside the candidate keeps it,
   reason `open file` (L1639).
5. **HOST** — a candidate or root replaced by a symlink after the scan and
   before the delete is not deleted, reason `path changed` (L1640).
6. **EXTERNAL** — a candidate on a different filesystem from its root is not
   deleted (L1640). Reclassified by the integration task because this host
   cannot place an isolated, fixture-owned second filesystem inside a
   fixture repository. Integration attempt 3 re-ran the probe on 2026-12-01,
   both inside the Actor sandbox and with it disabled, with the same result:
   - `diskutil image create blank --fs APFS --size 16m <fixture>/b.dmg`
     succeeds, and `hdiutil attach -nomount` attaches the image;
   - `hdiutil attach -nobrowse -mountpoint <fixture>/repo/target b.dmg`
     fails with "attach failed - Permission denied";
   - `mount_apfs -o nobrowse /dev/diskNs1 <fixture>/repo/target` fails with
     "volume could not be mounted: Operation not permitted";
   - `diskutil mount -mountPoint <fixture>/repo/target diskNs1` fails to
     mount;
   - DiskArbitration's default mount at `/Volumes/<name>` succeeds (st_dev
     16777242 against 16777231 for the fixture), but `mkdir
     /Volumes/<name>/repo` fails with "Operation not permitted", so no
     repository can be built on it.

   Every image was detached and removed. An injected device value or a
   symlink does not establish the result. The daemon's same-`st_dev` check
   (`different filesystem`) is covered only by the `arc-daemon`
   `sweep::project` unit tests, which are not production-path evidence.
   Prerequisite: a host that lets the test user mount a volume at a
   fixture-owned directory, or write to a DiskArbitration volume.
7. **HOST** — a recent atime with an old mtime does not protect: atime is
   never read (L1641).

Status: **Blocked** — items 1-5 and 7 pass; only item 6 (EXTERNAL, see the item) remains. Item 1: `arc-cli --test sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name` (29-day output kept, `recently modified`); item 2: `protection::swp030_recent_git_activity_with_a_later_tree_change_keeps_the_candidate`; items 3-4: `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`; item 5: `protection::swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted` and `protection::swp030_restart_refuses_changed_identity_and_finishes_unchanged_identity`; item 7: `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`.

#### SWP-031 — nothing outside the catalogue; monorepo as one (L1615; L1634; L1643)

1. **HOST** — a gitignored `.env` is unchanged after a deleting pass.
2. **HOST** — a gitignored local database file is unchanged, beside or
   inside an otherwise stale catalogue tree; a tree holding one is kept
   with reason `protected project data`.
3. **HOST** — tracked files are unchanged.
4. **HOST** — a gitignored directory outside the catalogue is never deleted.
5. **HOST** — a pnpm monorepo's root and `packages/*/node_modules` form one
   candidate, deleted together or kept together (L1643).
6. **HOST** — a modified virtual environment is not deleted (L1615): a
   catalogued `.venv/` modified within 90 days is kept with
   `sweeper.dependency_dirs` ON, reason `recently modified` (L1632, L1637),
   and a gitignored venv under a name outside the catalogue is never a
   candidate (L1634). Added by the integration task from independent QA's
   list note.

Status: **Complete** — items 1-4: `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`; item 2 (a SQLite file and journal inside a stale `target/`, a separate stale `build/` removed in the same pass): `arc-cli --test sweep_project_more` `contents::swp031_a_local_database_inside_a_stale_build_tree_is_never_deleted`; items 5-6: `arc-cli --test sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`.

#### AT-SWP-15 — stale build output in a registered folder (L2933-L2943)

1. **HOST** — `target/` with mtime and last Git activity 31 days ago and no
   process using it is deleted by the periodic scan, with actual reclaimed
   bytes recorded.
2. **HOST** — tracked files and `.env` in the repository are unchanged.
3. **HOST** — the delete writes `gc.delete.started` and
   `gc.delete.completed` with the reclaimed bytes.

Status: **Complete** — items 1-3: `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` (also asserts the default `arcctl sweep history` line with masked path, class, last-activity evidence and reclaimed bytes).

#### AT-SWP-16 — unregistered folder (L2945-L2952)

1. **HOST** — a 60-day `target/` under an unregistered folder is neither
   scanned (no ledger row) nor deleted.

Status: **Complete** — item 1: `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`.

#### AT-SWP-17 — dependency default and monorepo (L2954-L2964)

1. **HOST** — switch OFF: only the candidate and its estimated size are
   recorded.
2. **HOST** — after switch ON, the next scan deletes root and
   `packages/*/node_modules/` as one candidate.

Status: **Complete** — items 1-2: `arc-cli --test sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`.

#### AT-SWP-18 — active build (L2966-L2973)

1. **HOST** — a 40-day `target/` is kept while a fixture process's cwd is in
   the repository; the reason recorded is `active process`.

Status: **Complete** — item 1: `arc-cli --test sweep_project` `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`.

#### DEC-025 — User-Scoped Project Sweep (L109)

1. **HOST** — registered folders' gitignored known build output is swept
   after 30 days (SWP-028 items 1-3).
2. **HOST** — dependency directories after 90 days, only with the switch ON
   (SWP-029 items 1-3).
3. **HOST** — the registration is the ownership evidence: ledger rows record
   `A/Declared` with evidence `registered root`.

Status: **Complete** — item 1: `arc-cli --test sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`; item 3: `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`; item 2: `arc-cli --test sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`.

#### ADR-015 — Declared evidence; gitignore ∩ catalogue only (L327)

1. **HOST** — a project candidate's resource records `A/Declared`.
2. **HOST** — only gitignore ∩ catalogue is deleted (SWP-028 item 4,
   SWP-031 item 4).

Status: **Complete** — items 1-2: `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`, with `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name` and `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` for the cited items.

#### Switch `sweeper.project_roots` (L2145; L2159)

1. **HOST** — default OFF with zero roots; `policy.set_switch` refuses it
   (test: `seam_a`).
2. **HOST** — ON with the first root, OFF when the last is removed, each
   change audited (SWP-026 item 6).
3. **HOST** — the folder notice is shown once at registration (SWP-026 item 5).

Status: **Complete** — item 1: `seam_a`; items 2-3: `arc-cli --test sweep_project` `registration::swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch`.

#### Switch `sweeper.build_artifacts` (L2146)

1. **HOST** — default ON, changeable on the switch route with one
   `policy.changed` row per change.
2. **HOST** — OFF keeps build output (SWP-028 item 3).

Status: **Complete** — items 1-2: `arc-cli --test sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name` (two audited changes).

#### Switch `sweeper.dependency_dirs` (L2147)

1. **HOST** — default OFF and changeable on the switch route (test: `seam_a`).
2. **HOST** — OFF then ON changes the outcome (AT-SWP-17).

Status: **Complete** — item 1: `seam_a`; item 2: `arc-cli --test sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`.

### Lane B — Docker Sweep (§12.15, L1647-L1663)

#### SWP-032 — local compatibility check (L1616; L1649)

1. **HOST** — at daemon start and every 24 h the daemon runs `docker
   version` and `docker system df` on the configured executable (stub call
   log).
2. **HOST** — a local unix-socket context passes; `sweeper.docker` is
   available.
3. **HOST** — a remote `ssh://` or `tcp://` context marks it unavailable with
   its reason on the CLI and the desktop bridge.
4. **HOST** — an incompatible engine marks it unavailable (`Engine not
   compatible`). The minimum is Engine API 1.42 (Docker 23.0), the first
   to set the `com.docker.volume.anonymous` label SWP-034 relies on; API
   1.41 (Docker 20.10-22.x) is incompatible.
5. **HOST** — permission denied marks it unavailable with that reason.
6. **HOST** — with no configured executable it is unavailable and a docker
   on PATH is never run (test: `seam_b`).
7. **EXTERNAL** — the check against a real local Docker Engine.
8. **EXTERNAL** — npipe and WSL/Docker Desktop endpoints (Windows).

Status: **Blocked** — items 1-6 pass; only items 7-8 (EXTERNAL) remain. Item 1: `arc-cli --test sweep_docker_cadence` `cadence::swp_032_item_1_the_daemon_checks_at_start_and_again_after_24_hours_without_a_sweep_run` (start-up check, no recheck at 24 h − 1 min, recheck at the due tick without a sweep trigger, from the stub call log); item 2: `arc-cli --test sweep_docker` `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable` and `compat::a_started_daemon_checks_compatibility_without_any_request`; item 3: `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable` on the CLI and `arc-desktop --test registered_commands` `sweep_docker::sweep_docker_status_registered_command_reports_remote_context_and_permission_denied_from_the_stub` on the bridge; items 4-5: `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable` (the stub reports API 1.41, the boundary, then 1.46 is available again) and `arc-cli --test sweep_docker_cadence` `cadence::swp_032_a_failing_system_df_makes_docker_unavailable_and_nothing_is_swept` (version passes, `system df` fails: unavailable, call log only reads, zero deletions); item 6: `seam_b` and `arc-desktop --test registered_commands` `sweep_docker::sweep_docker_status_registered_command_reports_not_configured_and_never_searches_path`; `arc-cli --test sweep_docker` `compat::a_configured_docker_that_does_not_exist_is_not_found`.

#### SWP-033 — images, containers, build cache (L1617; L1655-L1659; L1663)

1. **HOST** — a dangling image is deleted with an individual `rmi`.
2. **HOST** — an unreferenced image unused 31 days is deleted; 29 days kept.
3. **HOST** — an image any container references (stopped included) is kept.
4. **HOST** — an `exited`/`created`/`dead` container of 30 days is removed
   with `rm`; younger or running containers are kept.
5. **HOST** — BuildKit cache uses `docker builder prune --filter until=`.
6. **HOST** — `arc.protect=true` excludes a resource.
7. **HOST** — resources of a Compose project with a running service are
   excluded: images, containers and volumes.
8. **HOST** — anything a running container references is excluded.
9. **HOST** — no call outside the expected set; never `system prune -a`.
10. **EXTERNAL** — deletion against a real Docker Engine.

Status: **Blocked** — items 1-9 pass; only item 10 (EXTERNAL) remains. Items 1-8: `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`; item 7 for volumes (an aged, unattached `shop` volume survives with `Compose service running` while named volumes are ON, beside the exact delete list): `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`; item 9: `targets::at_swp_19_images_containers_exclusions_and_build_cache`, `compat::the_call_log_counts_rejected_docker_deletion_aliases` and the exact call-list checks of `arc-cli --test sweep_docker_cadence` `cadence::swp_032_a_failing_system_df_makes_docker_unavailable_and_nothing_is_swept`.

#### SWP-034 — volumes (L1618; L1657-L1658)

1. **HOST** — an anonymous volume unattached 90 days is removed with
   `volume rm`; 89 days or attached is kept.
2. **HOST** — a named volume is kept, recorded as a candidate, while
   `sweeper.docker_named_volumes` is OFF. Only the engine's
   `com.docker.volume.anonymous` label makes a volume anonymous; an
   explicitly named volume with a 64-hex name is named. Engines older than
   API 1.42 set no such label and are incompatible (SWP-032 item 4).
3. **HOST** — with that switch ON an unattached 90-day named volume is
   removed.
4. **EXTERNAL** — volume removal on a real Docker Engine.

Status: **Blocked** — items 1-3 pass; only item 4 (EXTERNAL) remains. Items 1-3: `arc-cli --test sweep_docker` `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`; restart reconciliation: `arc-cli --test sweep_docker_cadence` `recovery::a_deleting_volume_whose_identity_changed_is_not_deleted_after_restart`.

#### SWP-035 — estimated last use (L1619; L1661)

1. **HOST** — last use from container create/stop history is labelled
   Estimated in Activity.
2. **HOST** — ARC Job records of `docker build`/`run` count as use.
3. **HOST** — with no evidence, ARC's first observation is the start.
4. **HOST** — the Estimated label is shown by `arcctl sweep history` and
   the bridge.

Status: **Complete** — item 1: `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`; item 2: `arc-cli --test sweep_docker_jobs` `jobs_exec::swp_035_item_2_local_exec_docker_build_and_run_jobs_keep_the_images_they_used` (built `arcctl exec -- docker build` and `docker run --rm` on a proven local engine keep the images they used; an unproven engine's build and run do not) and `jobs::a_job_window_around_the_engines_tag_time_is_the_image_last_use_shown_in_activity`; item 3: `targets::at_swp_19_images_containers_exclusions_and_build_cache`; item 4: `targets::at_swp_19_images_containers_exclusions_and_build_cache` on the CLI and `arc-desktop --test registered_commands` `sweep_docker::sweep_history_registered_command_labels_docker_entries_estimated_after_a_stub_docker_pass` on the bridge.

#### AT-SWP-19 — compatibility and unused image (L2975-L2984)

1. **HOST** — `docker version` and `system df` succeed on a local unix socket.
2. **HOST** — an image unreferenced for 31 days by ARC observation is
   deleted and recorded as Estimated.
3. **HOST** — an image a running container uses is kept.
4. **EXTERNAL** — the same against a real Docker Engine.

Status: **Blocked** — items 1-3 pass; only item 4 (EXTERNAL) remains. Items 1-3: `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`; item 1 also `arc-cli --test sweep_docker_cadence` `cadence::swp_032_item_1_the_daemon_checks_at_start_and_again_after_24_hours_without_a_sweep_run`.

#### AT-SWP-20 — remote context and named volume (L2986-L2996)

1. **HOST** — an `ssh://build01` context shows the switch as unavailable.
2. **HOST** — back on a local context, the 120-day named volume `pgdata` is
   recorded as a candidate and not deleted while the switch is OFF.

Status: **Complete** — item 1: `arc-cli --test sweep_docker` `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable`; item 2: `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`.

#### DEC-026 — Local Docker Sweep (L110)

1. **HOST** — a compatible local engine is swept for unused images, stopped
   containers and anonymous volumes (SWP-033, SWP-034 item 1).
2. **HOST** — remote contexts and named volumes are excluded (AT-SWP-20).
3. **EXTERNAL** — the same on a real Docker Engine.

Status: **Blocked** — items 1-2 pass; only item 3 (EXTERNAL) remains. Item 1: `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache` and `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`; item 2: `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable` and `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`.

#### ADR-016 — local engine only, compatibility gate (L328)

1. **HOST** — only local contexts are swept (SWP-032 items 2-3).
2. **HOST** — the sweep runs only after the compatibility check passes.
3. **HOST** — named volumes are not deleted by default (SWP-034 item 2).

Status: **Complete** — item 1: `arc-cli --test sweep_docker` `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable`; item 2: `arc-cli --test sweep_docker_cadence` `cadence::swp_032_a_failing_system_df_makes_docker_unavailable_and_nothing_is_swept`; item 3: `arc-cli --test sweep_docker` `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`.

#### Switch `sweeper.docker` (L2148)

1. **HOST** — stored default ON, changeable with one `policy.changed` row.
2. **HOST** — effective only while compatible; otherwise shown unavailable
   with its reason (SWP-032).
3. **HOST** — OFF stops every Docker deletion.

Status: **Complete** — item 1: `arc-cli --test sweep_docker` `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete` (audited changes); item 2: `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable`; item 3: `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`.

#### Switch `sweeper.docker_named_volumes` (L2149)

1. **HOST** — default OFF, changeable with one `policy.changed` row.
2. **HOST** — ON includes named volumes (SWP-034 item 3).

Status: **Complete** — items 1-2: `arc-cli --test sweep_docker` `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`.

### Lane C — Anonymous Usage Statistics (§17.5, L2389-L2399)

#### AT-SWP-21 — usage statistics OFF (L2998-L3005)

1. **HOST** — with telemetry ON and three queued events, OFF through the
   switch IPC (CLI and bridge) empties the queue.
2. **HOST** — afterwards no event is created and the loopback receiver gets
   zero requests; a write or flush pending at OFF writes nothing more.
3. **HOST** — no received body contains a path, file name, argv, project
   name, user name, PID, chat text, environment variable or IP address
   (L2398).

Status: **Complete** — item 1: `arc-cli --test sweep_telemetry` `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after` (CLI) and `acceptance::the_bridge_switch_request_turns_telemetry_off_and_discards_the_queue`, and `arc-desktop --test registered_commands` `sweep_telemetry::telemetry_status_registered_command_shows_three_queued_events_and_off_discards_them` (registered bridge handler); item 2: `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after` and `arc-cli --test sweep_telemetry_boundary` `boundary::off_while_a_send_is_staged_cancels_it_before_any_byte_is_written` (a staged send is cancelled by OFF before any byte, and nothing is sent afterwards) and `arc-daemon --bin arc-daemon` `sweep::telemetry::https::tests::off_during_a_pending_write_writes_nothing_more` (the production gate and race: a request write held by the peer at OFF writes nothing more); item 3: `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after` and `arc-cli --test sweep_telemetry_producers` `producers::project_passes_record_one_sweep_completed_each_from_the_cadence_and_from_run`, `producers::an_unavailable_docker_records_one_sweep_unavailable_per_verdict_change`, whose received bodies are scanned for every forbidden value.

#### DEC-027 — Anonymous Usage Statistics (L111)

1. **HOST** — default ON (test: `seam_c`).
2. **HOST** — the first-run screen lists the collected items and offers OFF
   at equal prominence (L2397).
3. **HOST** — identifying values are never sent (AT-SWP-21 item 3).
4. **EXTERNAL** — delivery to a live Aptabase service.

Status: **Blocked** — items 1-3 pass; only item 4 (EXTERNAL) remains. Item 1: `seam_c`; item 2: `apps/desktop/tests/lifecycle.test.ts` "lists every collected item and turns telemetry OFF through the registered command only" and "first launch presents the usage-statistics panel before navigation, OFF commits once through sweep_switch_set, and relaunch skips it" (with "a failed switch command is shown, not remembered, and the panel returns on relaunch"); item 3: `arc-cli --test sweep_telemetry` `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`.

#### ADR-017 — Aptabase model, daemon-only, offline queue (L329; L2397-L2399)

1. **HOST** — events are an event name plus aggregate properties from the
   versioned set `app_started`, `switch_changed`, `sweep_completed`,
   `sweep_unavailable`; reclaimed sizes use only the fixed ranges `<100MB`,
   `100MB-1GB`, `1-10GB`, `>10GB` (L2398).
2. **HOST** — the daemon sends over TLS to the configured endpoint (loopback
   HTTPS receiver, fixture CA from explicit configuration) (L2399).
3. **HOST** — the WebView never sends; the desktop uses only registered
   commands (L2399).
4. **HOST** — without an endpoint events stay queued, under a fixed row cap,
   and no socket is opened.
5. **HOST** — OFF stops sending at once and discards the queue (L2397).
6. **HOST** — the random install id is persisted by the daemon: the same
   across two daemon restarts, different for a fresh HOME (L2398, read as
   "resets when you reinstall").
7. **EXTERNAL** — provision the Aptabase app and endpoint for release builds.
8. **EXTERNAL** — delivery to the live Aptabase service.

Status: **Blocked** — items 1-6 pass; only items 7-8 (EXTERNAL) remain. Item 1: `arc-cli --test sweep_telemetry_producers` `producers::project_passes_record_one_sweep_completed_each_from_the_cadence_and_from_run`, `producers::an_unavailable_docker_records_one_sweep_unavailable_per_verdict_change`, `producers::an_unconfigured_docker_records_no_sweep_event` (scheduled and explicit passes deliver `sweep_completed`/`sweep_unavailable` with fixed size ranges and approved error codes); item 2: `arc-cli --test sweep_telemetry` `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`; item 3: `apps/desktop/tests/lifecycle.test.ts` "lists every collected item and turns telemetry OFF through the registered command only" and "first launch presents the usage-statistics panel before navigation, OFF commits once through sweep_switch_set, and relaunch skips it" (with "a failed switch command is shown, not remembered, and the panel returns on relaunch"); item 4: `arc-cli --test sweep_telemetry` `acceptance::an_endpoint_without_a_ca_file_opens_no_socket_and_keeps_events_queued` and `arc-cli --test sweep_telemetry_boundary` `boundary::the_queue_evicts_the_oldest_first_and_each_telemetry_change_is_one_audit_row` (256-row cap evicts the oldest in order); item 5: `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`, `arc-cli --test sweep_telemetry_boundary` `boundary::off_while_a_send_is_staged_cancels_it_before_any_byte_is_written` and `arc-daemon --bin arc-daemon` `sweep::telemetry::https::tests::off_during_a_pending_write_writes_nothing_more`; item 6: `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`.

#### Switch `telemetry.enabled` (L2150)

1. **HOST** — default ON (test: `seam_c`).
2. **HOST** — OFF through the CLI and the bridge stops sending (AT-SWP-21).
3. **HOST** — each change writes one `policy.changed` row.

Status: **Complete** — item 1: `seam_c`; item 2: `arc-cli --test sweep_telemetry` `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`, `acceptance::the_bridge_switch_request_turns_telemetry_off_and_discards_the_queue` and `arc-desktop --test registered_commands` `sweep_telemetry::telemetry_status_registered_command_shows_three_queued_events_and_off_discards_them`; item 3: `arc-cli --test sweep_telemetry_boundary` `boundary::the_queue_evicts_the_oldest_first_and_each_telemetry_change_is_one_audit_row`.

### Phase 3 DoD claims in scope (L3172)

Each claim needs a named test that can fail: (a) no deletion in an
unregistered folder — AT-SWP-16 item 1; (b) no deletion of a gitignored file
outside the catalogue — SWP-031 items 1, 2 and 4; (c) no deletion of a named
volume while its switch is OFF — AT-SWP-20 item 2; (d) a reclaimed amount and
an audit record for every delete — AT-SWP-15 items 1 and 3 and the
`gc.delete.completed` payload of the shared ledger.

Named tests (wave 3), each of which fails if its claim breaks:

- (a) `arc-cli --test sweep_project`
  `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`:
  a 60-day `target/` in an unregistered repository and a non-Git folder keep
  their contents and get no ledger row.
- (b) the same test: a gitignored `.env`, a gitignored local database file,
  `scratch/` (gitignored, outside the catalogue) and tracked files are
  byte-for-byte unchanged after the deleting pass; with
  `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`
  for tracked catalogue-named output, and
  `contents::swp031_a_local_database_inside_a_stale_build_tree_is_never_deleted`
  (`sweep_project_more`) for a database inside a stale tree.
- (c) `arc-cli --test sweep_docker`
  `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`:
  the 120-day named volume `pgdata` survives with `named volume switch off`
  while the switch is OFF, and no `volume rm pgdata` call exists until it is
  ON; so does an unlabelled volume with a 64-hex name.
- (d) `scan::at_swp_15_...` and
  `targets::at_swp_19_images_containers_exclusions_and_build_cache` /
  `volumes::at_swp_20_named_volume_...`: every delete has a
  `gc.delete.started`/`gc.delete.completed` pair carrying `reclaimed_bytes`,
  and the reclaimed amount is shown by `arcctl sweep history`
  (`arc-storage` `gc_ledger::tests` back the ledger payload).

The DoD's other clauses (personal browser, main worktree, active-session
false-positive deletion, AT-SWP-01..14) belong to rows outside this
selection and are not claimed.

### Other Phase 3 rows

These are the Phase 3 primary rows outside the 23 rows selected by cycle
`phase-3-sweep-foundation`: 85 rows covering the Meter footprint and reclaim
rows, the 25 Sweeper requirements, the safety invariants, the NFRs, the
Sweeper acceptance tests, and the decision, goal, ADR, metric and risk
catalog entries that cover the whole Sweeper. Each list is finite and derived
only from the SRS lines the row cites (`L` = line of
[ARC_SRS_2026-11-06.md](ARC_SRS_2026-11-06.md)). Status is set only from
existing named passing tests, and this cycle names no new test for these
rows, so every row keeps its current traceability status: the five Partial
rows (SAFE-002, NFR-018, NFR-021, DEC-019, ADR-008) keep their existing
Partial evidence and every other row stays Pending. The later cycle
`phase-3-headless-sweeper` sets SAFE-013, NFR-018, MET-018 and MET-020 from
named tests; their `Status:` lines below are current, and the
[headless Sweeper record](#phase-3-headless-sweeper) lists the change. Where an item is
partially exercised by a selected row (a reclaimed-bytes measurement or
`gc.*` audit for project and Docker deletes, the scan-only switch for the
project sweep), that is noted but changes no status, because these rows also
cover the other GC kinds (processes, Worktrees, browser profiles,
conversations, caches). Cycle `phase-3-owned-resources` sets 46 of these
rows from named tests; the [owned-resources record](#phase-3-owned-resources)
lists the changes. Cycle `phase-3-conversation-cache` sets 29 more from
named tests; the [conversation and cache record](#phase-3-conversation-and-cache)
lists the changes.
Cycle `phase-3-closeout` sets SWP-024, SWP-025, NFR-008, NFR-021, AT-GUI-03
and G-06 from named tests; the [closeout record](#phase-3-closeout) lists
the changes.

#### MTR-010 — Worktree and browser profile footprint (L1124; AT-MTR-02 L2745-L2753; MET-011 L1029; MET-012 L1030)

1. **HOST** — Meter reports `worktree.disk.footprint_bytes` for a fixture
   Worktree as actually allocated bytes (L1124, L1029).
2. **HOST** — Meter reports `browser.profile.footprint_bytes` for a fixture
   agent-owned profile only; a personal profile is not reported (L1030).
3. **HOST** — after a build writes and deletes a large file, Disk Written
   stays cumulative while Current Footprint drops; the two are never shown as
   the same number (AT-MTR-02).

Status: **Complete** — items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 the existing `arc-cli --test sweep_worktrees` `metrics_report_allocated_bytes_apart_from_logical_size_and_count_each_removal_once` (MET-011); item 2 the existing `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` (MET-012); item 3 the existing `arc-daemon --test meter_quality` `meter_quality_footprint_sessions_and_rollups_use_production_paths` (AT-MTR-02).

#### MTR-012 — measured reclaimed space after GC (L1126; MET-019 L1037)

1. **HOST** — each GC delete of a fixture resource records reclaimed bytes
   from a before/after allocated-bytes measurement (L1126, L1037); partially
   exercised by AT-SWP-15 for project and Docker deletes.
2. **HOST** — the measurement is recorded for every GC kind (Worktree,
   browser profile, conversation, cache), not only project deletes.
3. **EXTERNAL** — reclaimed-space measurement on a real user workload.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, reclaimed space on a real user workload) remains. Item 1 `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` (Worktree before/after allocated bytes); item 2 the same test, `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed` (VERIFIED with measured bytes), `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` and `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept` (reclaimed bytes equal the allocated bytes measured before the delete, also in `gc.reclaimed.allocated_bytes`).

#### SWP-001 — agent resource inventory (L1585; AT-SWP-01 L2795-L2805)

1. **HOST** — a scan lists the fixture agent-created resources (child
   processes, Worktrees, browser profiles, conversation records, caches) as
   one inventory (L1585; kinds named by L1589-L1599).
2. **HOST** — the inventory stays listable while the deleting switches are
   OFF (AT-SWP-12 L2907-L2913).
3. **EXTERNAL** — inventory of resources created by real vendor sessions.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, resources created by real vendor sessions) remains. Items 1-2 `arc-cli --test sweep_conversations` `inventory::swp_001_one_inventory_lists_every_owned_kind_with_the_deleting_switches_off`: with `sweeper.processes`, `worktrees`, `browsers`, `conversations` and `cache` OFF, one `sweep inventory` read (JSON and text) lists a launch descendant, a Worktree, a browser profile, a conversation record and a cache, each born on its user path against one daemon, and none is removed.

#### SWP-002 — ownership graph and lease link (L1586; AT-SWP-01 L2795-L2805)

1. **HOST** — each candidate resolves to a tracked ARC session through an
   ownership graph, with child PID, start time and UID verified (AT-SWP-01).
2. **HOST** — a resource still referenced by another lease or active session
   is not a candidate (AT-SWP-01 "다른 활성 참조").
3. **EXTERNAL** — ownership graph for real vendor session trees.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, ownership graph for real vendor session trees) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded` (`launch`/PROVEN birth joined to the session lease); item 2: `second_lease_keeps_an_orphan_while_another_lease_is_active`.

#### SWP-003 — protect in-use sessions and processes (L1587; AT-SWP-01, AT-SWP-02 L2807-L2814, AT-SWP-18 L2966-L2973)

1. **HOST** — an older-version process attached to an active user session is
   not terminated by the version-based orphan scan (AT-SWP-02).
2. **HOST** — a gitignored build output whose repository has a running
   process with its cwd inside is kept with protection reason `active
   process` (AT-SWP-18).
3. **HOST** — a child with a live tracked session reference is not reaped
   (AT-SWP-01 "다른 활성 참조").
4. **EXTERNAL** — protection of a real vendor CLI session during a sweep.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor CLI session) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`; item 2: the existing AT-SWP-18 test `arc-cli --test sweep_project` `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`; item 3: `arc-cli --test sweep_processes` `second_lease_keeps_an_orphan_while_another_lease_is_active`.

#### SWP-004 — no deletion of unowned resources (L1588; AT-SWP-01, AT-SWP-06 L2850-L2858)

1. **HOST** — a process whose PID, start time or UID cannot be verified as
   ARC-owned is not terminated (AT-SWP-01).
2. **HOST** — a user-created Worktree with unverifiable ownership is kept and
   marked `ownership_unverified` (AT-SWP-06).
3. **HOST** — an unowned resource of any kind is recorded as protected, not
   deleted.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_processes` `at_swp_14_recorded_identity_mismatch_is_never_signalled` and `unowned_same_name_process_is_never_signalled`; item 2 `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`; item 3 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` (reused folder) and `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled` (ATTESTED orphan kept `ownership_unverified`).

#### SWP-005 — graceful then forced orphan termination (L1589; AT-SWP-01 L2795-L2805)

1. **HOST** — a verified orphan child receives a graceful termination first
   (AT-SWP-01).
2. **HOST** — if it survives, identity is re-verified and only then it is
   force-killed.
3. **HOST** — the termination result is recorded.
4. **EXTERNAL** — termination of a real vendor CLI child tree.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor CLI child tree) remains. Items 1 and 3: `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`; item 2: `at_swp_01_escalation_survivor_is_reverified_then_force_killed` and `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a recorded UID changed after SIGTERM: no SIGKILL, `identity changed`).

#### SWP-006 — PID reuse protection (L1590; AT-SWP-01, AT-SWP-14 L2924-L2931)

1. **HOST** — a recycled PID with a different start time or executable
   identity is not terminated (AT-SWP-14).
2. **HOST** — PID, start time and UID are all re-checked immediately before a
   kill (AT-SWP-01).
3. **EXTERNAL** — a real OS PID reassignment to an unrelated program.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real OS PID reassignment) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_14_recorded_identity_mismatch_is_never_signalled`; item 2: `at_swp_01_escalation_survivor_is_reverified_then_force_killed` (all four identity fields re-verified before SIGKILL), `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a recorded UID changed after SIGTERM: no SIGKILL, `identity changed`) and `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`.

#### SWP-007 — agent-owned browser process and profile GC (L1591; AT-SWP-04 L2825-L2835)

1. **HOST** — a verified agent-owned fixture Chromium profile whose session
   ended, with no live browser or other lease, has its orphan process
   terminated (AT-SWP-04).
2. **HOST** — cookies, localStorage, IndexedDB and cache inside the dedicated
   profile are removed with it.
3. **HOST** — the session's traces, videos and HAR files are removed too.
4. **EXTERNAL** — a real Playwright-launched Chromium profile.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real Playwright-launched Chromium profile) remains. Items 1-3: `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`.

#### SWP-008 — personal browser protection (L1592; AT-SWP-03 L2816-L2823)

1. **HOST** — a running default-profile Chrome fixture keeps its profile and
   cookies when the Browser Sweeper runs (AT-SWP-03).
2. **HOST** — that browser is never labeled Agent-Owned.
3. **EXTERNAL** — a real running personal Chrome on a user profile.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real running personal Chrome) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`.

#### SWP-009 — auxiliary Worktree GC (L1593; AT-SWP-05 L2837-L2848, AT-SWP-06 L2850-L2858)

1. **HOST** — an ownership-verified agent-created auxiliary Worktree that is
   finished, unreferenced and inactive 7+ days is removed (AT-SWP-05).
2. **HOST** — a Worktree whose ARC ownership cannot be shown is kept as
   `ownership_unverified` (AT-SWP-06).
3. **HOST** — a Worktree younger than 7 days is kept.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`; item 3 `younger_than_seven_days_worktree_is_kept` (6 days kept `too recent`, removed at 8 days).

#### SWP-010 — remove proven disposable dirty Worktrees (L1594; AT-SWP-05 L2837-L2848)

1. **HOST** — an owned, finished, 7+ day Worktree with uncommitted and
   untracked files is removed; dirtiness is not a preservation duty
   (AT-SWP-05).
2. **HOST** — removal uses a safe forced Git removal procedure.
3. **HOST** — reclaimed space and the deletion reason are recorded.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`: one uncommitted and two untracked files are no reason to keep it; one `git worktree remove --force`, directory and list entry gone; measured reclaimed allocated bytes, `gc_reason` and the `gc.delete.started`/`gc.delete.completed` audit rows are recorded.

#### SWP-011 — never delete a main Worktree (L1595; AT-SWP-07 L2860-L2866)

1. **HOST** — a repository's main worktree detected as unused for ten years
   is not deleted (AT-SWP-07).
2. **HOST** — it stays protected with every sweeper switch ON.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`: the ten-year-old main worktree keeps every file byte for byte with each sweeper switch OFF, scan-only ON, the Governor paused and every switch ON, recorded `main worktree`.

#### SWP-012 — revalidate path and identity before delete (L1596; AT-SWP-04, AT-SWP-05, AT-SWP-09 L2880-L2886)

1. **HOST** — a candidate whose path became a different filesystem object
   after the scan is not deleted (AT-SWP-09).
2. **HOST** — revalidation precedes browser-profile and Worktree deletes
   (AT-SWP-04, AT-SWP-05).
3. **HOST** — a candidate path replaced by a symlink is not followed.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`; item 2 `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed` (Worktree) and `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets` and `dead_pid_singleton_lock_is_settled_by_identity_recheck_not_the_lock_alone` (browser identity re-check); item 3 `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`.

#### SWP-013 — audit every delete operation (L1597; AT-SWP-01, 04, 05, 08, 15, 19)

1. **HOST** — each terminate or delete (process, browser profile, Worktree,
   conversation) writes an audit record with reason and identity
   (AT-SWP-01, 04, 05, 08).
2. **HOST** — each project and Docker delete writes a `gc.*` audit record
   (AT-SWP-15, AT-SWP-19); partially exercised by AT-SWP-15.
3. **HOST** — a protected skip also leaves a record.

Status: **Complete** — items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`, `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`, `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`, `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` and `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (the conversation row, found by the record's identity, carries its `gc_reason` and every `gc.*` row joins to it); item 2 the existing `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` and `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`; item 3 `arc-cli --test sweep_safety` `met_030_each_protected_skip_counts_once_and_a_proceeding_delete_does_not`, `arc-cli --test sweep_conversations` `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` and `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`.

#### SWP-014 — old local conversation GC (L1598; AT-SWP-08 L2868-L2878, AT-SWP-12 L2907-L2913)

1. **HOST** — with `sweeper.conversations` ON, an adapter-verified inactive
   standalone local conversation past its TTL and unused by any process is
   deleted (AT-SWP-08).
2. **HOST** — no archive or transfer file is created, and server-side
   conversations are never accessed.
3. **HOST** — with the switch OFF, a past-TTL record is only inventoried
   (AT-SWP-12).
4. **EXTERNAL** — real vendor conversation storage formats.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-conversation-cache`); only item 4 (EXTERNAL, real vendor conversation storage formats) remains. Item 1 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (an ended session's PROVEN record past the TTL is deleted; younger it is kept `too recent`), `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` (a live owner session and a process holding the record keep it) and `guards::swp_014_a_holder_that_opens_the_record_after_revalidation_stops_the_unlink` (a holder that opens the record after revalidation stops the unlink); item 2 `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (HOME loses exactly the record: no archive, export or summary) and `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token` (only the loopback receiver is contacted and the local copies of remote account data are neither changed nor removed); item 3 `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record` (switch OFF: listed `sweeper.conversations off` and kept). The conversation tests assert these protected reasons: `too recent`, `owner session active`, `open file`, `unsupported format`, `not a standalone file` and `sweeper.conversations off`. Conversation GC addresses a record only through macOS volfs (`/.vol/<device>/<inode>`); on a volume without volfs no record is claimed and nothing is deleted.

#### SWP-015 — rebuildable cache and artifact GC (L1599)

1. **HOST** — with `sweeper.cache` ON, a fixture rebuildable cache is removed
   and its reclaimed bytes are recorded.
2. **HOST** — with the switch OFF it is kept.
3. **HOST** — a non-rebuildable file is not touched.

Status: **Complete** — items 1-3 pass (cycle `phase-3-conversation-cache`): items 1 and 3 `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept` (measured reclaimed allocated bytes, `gc.*` rows and `gc.reclaimed.allocated_bytes`; a non-rebuildable file, the user's own output and every non-catalogue file keep every byte); item 2 `swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch`; the master switches `swp_015_master_switches_block_every_delete_and_a_restart_resumes_an_interrupted_one`.

#### SWP-016 — disk-pressure priority GC (L1600)

1. **HOST** — under simulated low free space, with `sweeper.disk_pressure`
   ON, candidates are swept ahead of the normal schedule.
2. **HOST** — with the switch OFF, pressure does not change the order.
3. **EXTERNAL** — a real low-disk condition on a real volume.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, a real low-disk condition on a real volume) remains. Items 1-2 `arc-cli --test sweep_caches` `pressure::swp_016_low_disk_starts_an_early_ranked_pass_and_with_the_switch_off_the_order_is_unchanged`: low free space is simulated by setting the internal threshold above the measured free bytes through `ARC_SWEEP_LIMITS_FILE`; with the switch ON the next tick starts a ranked pass recorded `low disk`, OFF the order is unchanged.

#### SWP-017 — Automatic and Scan Only switches (L1601; AT-SWP-11 L2898-L2905, AT-SWP-12 L2907-L2913)

1. **HOST** — with `sweeper.scan_only` ON, process, Worktree and browser
   candidates are found and recorded with expected reclaim size, and nothing
   is deleted or terminated (AT-SWP-11); partially exercised by SWP-030 for
   the project sweep.
2. **HOST** — with a kind's switch OFF its candidates are shown but not
   deleted (AT-SWP-12).
3. **HOST** — each switch change writes one `policy.changed` row.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `scan_only_and_switch_off_record_candidates_and_delete_nothing`, `arc-cli --test sweep_browsers` `scan_only_and_switch_off_record_estimated_candidates_and_delete_nothing` and `arc-cli --test sweep_processes` `scan_only_and_the_switch_off_record_candidates_and_signal_nothing`; item 2 the same three tests (`sweeper.worktrees off`, `sweeper.browsers off`, `sweeper.processes off`) and `arc-cli --test sweep_processes` `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a SIGTERM survivor is not force-killed once `sweeper.processes` is OFF); item 3 `arc-cli --test sweep_worktrees` `seam_worktree_switch_round_trips_with_one_policy_changed_row_per_change`, `arc-cli --test sweep_browsers` `seam_browser_switch_round_trips_with_one_policy_changed_row_per_change` and `arc-cli --test sweep_processes` `seam_process_switch_round_trips_with_one_policy_changed_row_per_change`.

#### SWP-018 — crash reconciliation during delete (L1602; AT-SWP-10 L2888-L2896)

1. **HOST** — a browser profile GC stopped in DELETING by a daemon kill is
   re-examined after restart against the earlier transaction and the current
   file state (AT-SWP-10).
2. **HOST** — if the target changed into another user's file, no further
   deletion happens.
3. **EXTERNAL** — a real crash or power loss during a real delete.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real crash or power loss during a real delete) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`.

#### SWP-019 — background GC load throttling (L1603)

1. **HOST** — a background pass runs at low priority and is throttled by an
   I/O or CPU budget.
2. **HOST** — a foreground Job is not delayed beyond the budget by a running
   pass.
3. **EXTERNAL** — impact on a real user workload (see R-020).

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, impact on a real user workload) remains. Items 1-2 `arc-cli --test sweep_caches` `pressure::swp_019_r_020_background_pass_yields_to_a_queued_foreground_job_and_keeps_its_budget`: each removing background pass reports the kernel-read thread priority of its own disk jobs (`priority` 1, while a foreground `sweep run` reports 0), records a yield and removes nothing while a foreground Traffic job is QUEUED, and its I/O budget stops each pass at the next unit boundary (exactly one removal per pass).

#### SWP-020 — measured versus estimated reclaim (L1604; AT-SWP-05, 11, 15, 17, 19)

1. **HOST** — a real delete records measured reclaimed bytes (AT-SWP-05,
   AT-SWP-15); partially exercised by AT-SWP-15.
2. **HOST** — a scan-only or switch-OFF candidate records only an expected
   size, labeled estimated (AT-SWP-11, AT-SWP-17).
3. **HOST** — a Docker image deletion is labeled "estimate" (AT-SWP-19);
   partially exercised by AT-SWP-19.

Status: **Complete** — items 1-3 pass (cycle `phase-3-conversation-cache`): items 1-2 `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` (a measured delete line has no estimate label; expected-size rows end ` · Estimated`); item 3 `docker::swp_020_docker_image_delete_is_an_estimate_and_not_a_measured_reclaim` (the Docker image history line ends ` · Estimated`; the test asserts it contains `estimate`, case-insensitive).

#### SWP-021 — browser profile lock check (L1605; AT-SWP-04, AT-SWP-13 L2915-L2922)

1. **HOST** — a profile with a live browser lock file is not deleted
   (AT-SWP-04).
2. **HOST** — a profile with a stale lock left by a dead process is
   handled by identity re-check, not by the lock alone.
3. **EXTERNAL** — lock behavior of a real Chromium on this host.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, lock behaviour of a real Chromium) remains. Item 1: `arc-cli --test sweep_browsers` `live_singleton_lock_of_an_unowned_browser_keeps_the_profile_locked`; item 2: `dead_pid_singleton_lock_is_settled_by_identity_recheck_not_the_lock_alone`.

#### SWP-022 — shared reference and open file check (L1606; AT-SWP-04, AT-SWP-13 L2915-L2922)

1. **HOST** — two sessions share one dedicated profile and one session ends;
   the profile stays while the other lease is active (AT-SWP-13).
2. **HOST** — a profile with a file held open by a live process is not
   deleted (AT-SWP-04).
3. **HOST** — after the last lease ends the profile becomes a candidate.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): items 1 and 3 `arc-cli --test sweep_browsers` `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active`; item 2 `dead_pid_singleton_lock_is_settled_by_identity_recheck_not_the_lock_alone` (`open file`).

#### SWP-023 — rank candidates by use frequency and rebuild cost (L1607)

1. **HOST** — given fixture candidates with different use frequency and
   rebuild cost, the candidate order is deterministic and follows both
   inputs.
2. **HOST** — ranking only orders candidates; it never makes an unsafe
   candidate eligible.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_caches` `pressure::swp_023_ranking_follows_rebuild_cost_and_use_and_never_admits_an_unsafe_candidate`: removal order follows rebuild cost, then use frequency, then path; the cheapest candidate held open by another process is not admitted and keeps every byte.

#### SWP-024 — merge owners across vendors (L1608)

1. **HOST** — one resource referenced by two vendor sessions is a single
   candidate with both owners recorded.
2. **HOST** — it is deleted only after every merged owner is inactive.
3. **EXTERNAL** — real multi-vendor sessions sharing one resource.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-closeout`); only item 3 (EXTERNAL, real multi-vendor sessions sharing one resource) remains. Item 1 `arc-cli --test sweep_owner_merge` `merge::swp_024_item_1_two_vendor_sessions_of_one_profile_are_one_candidate_with_both_owners`: `arcctl launch` sessions of Claude Code and then Codex on one browser profile give one `resource_objects` row with two ACTIVE `resource_leases` rows, one `sweep scan` entry and one `sweep inventory` entry listing both vendors and sessions, `candidates` 1, and the footprint metric counted once. Item 2 `merge::swp_024_item_2_a_merged_profile_is_deleted_only_after_every_owner_ended`: with Codex still active the pass deletes nothing and records a protected skip (`gc.candidate.protected`, no `gc.delete.started`, "kept because a codex session is still active; nothing was deleted"), and the ended owner's lease is released and audited; after Codex ends the next pass deletes the profile to VERIFIED with a measured reclaim of at least 64 KiB, `gc.delete.started` and `gc.delete.completed` rows, and every lease ENDED. A second vendor's weaker ownership level merges fail-safe to the weaker level: `arc-storage` `births::tests::a_second_vendor_birth_with_a_weaker_level_merges_fail_safe_keeping_both_owners`. Proven on the browser-profile identity (macOS); Worktree births use the same `births::record` merge without an end-to-end test of their own.

#### SWP-025 — container and VM ephemeral artifact cleanup (L1609)

1. **HOST** — fixture ephemeral container or VM artifacts that ARC created
   are listed as candidates and removed with a recorded reclaim.
2. **HOST** — artifacts not created by ARC are kept.
3. **EXTERNAL** — real container engine or VM runtime artifacts (a real
   Docker Engine; Windows/WSL).

Scope (SRS L1609, §12.15): container artifacts: Docker containers, and their
anonymous volumes, created by an ARC-tracked Job on a local context. The item
says container or VM; covering containers alone satisfies it.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-closeout`); only item 3 (EXTERNAL, a real container engine or VM runtime) remains. Item 1 `arc-cli --test sweep_container_artifacts` `cases::swp_025_item_1_arc_created_container_is_removed_with_its_volumes_only_when_allowed`: `arcctl exec -- docker run` on the proven local engine (DET-011 `LOCAL_CONTAINER`) adds an ARC-private `--cidfile`; after the Job ends the daemon corroborates the captured id with `docker inspect` (`Created` inside the Job window), giving ATTESTED rows for the container and its two anonymous volumes; `sweep scan` and `sweep inventory` list it as `docker ARC-created container` with `origin` `arc_created` and both volume names; `sweeper.scan_only` ON and `sweeper.docker` OFF delete nothing; then the pass issues `rm <id>` before each `volume rm <name>`, records the reclaim labelled Estimated with `gc.delete.started`/`gc.delete.completed` rows, and an ARC-created container labelled `arc.protect=true` is kept. Item 2 `cases::swp_025_item_2_containers_not_created_by_arc_are_kept_and_remote_records_nothing`: a same-named container another process created inside the Job window gets no `rm`, is an INFERRED protected skip (`ARC origin inferred only`) and carries no `origin` in the inventory; a non-ARC container and its anonymous volume, both 20 days old, get no `rm` or `volume rm`; a run on a remote `tcp://` context gets no cidfile and records nothing. Not covered, fail-safe: `docker create` (DET-011 classifies only `run`) and a `docker run` through an installed hook record no ATTESTED artifact, so their containers are kept.

#### SAFE-002 — no auto-termination of active sessions (L2364; AT-SWP-01, 02, 13, 18)

1. **HOST** — an active Agent, Tool or Browser session is not terminated by
   a GC pass (AT-SWP-01, AT-SWP-02).
2. **HOST** — a browser profile with another live lease is kept (AT-SWP-13).
3. **HOST** — a build output with an active process in its repository is kept
   (AT-SWP-18).
4. **EXTERNAL** — a real vendor session kept alive through a sweep.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor session kept alive through a sweep) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated` and `inert_pass_zero_candidates_make_no_wrapper_round_trip` (an open session's agent and tool child are never signalled), `arc-cli --test sweep_browsers` `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active` (a live session's browser keeps its profile); item 2: `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active`; item 3: the existing AT-SWP-18 test `arc-cli --test sweep_project` `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`.

#### SAFE-003 — no deletion of personal browsers or profiles (L2365; AT-SWP-03 L2816-L2823)

1. **HOST** — a default-profile Chrome fixture and its cookies survive the
   Browser Sweeper (AT-SWP-03).
2. **HOST** — it is never labeled Agent-Owned.
3. **EXTERNAL** — a real personal Chrome profile.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real personal Chrome profile) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`.

#### SAFE-004 — no deletion of a main Worktree (L2366; AT-SWP-05, AT-SWP-07 L2860-L2866)

1. **HOST** — a main worktree is not deleted whatever its age or switch
   state (AT-SWP-07).
2. **HOST** — the Worktree Janitor on a dirty disposable Worktree leaves the
   main worktree untouched (AT-SWP-05).

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`; item 2 `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows` (main worktree `src/` and `README.md` unchanged after the dirty Worktree is removed).

#### SAFE-005 — no deletion of unverified user Worktrees (L2367; AT-SWP-05, AT-SWP-06, AT-SWP-16 L2945-L2952)

1. **HOST** — a user Worktree without ARC or vendor ownership proof is kept
   as `ownership_unverified` (AT-SWP-06).
2. **HOST** — only a verified disposable Worktree is deleted (AT-SWP-05).
3. **HOST** — an unregistered folder is neither scanned nor deleted
   (AT-SWP-16); partially exercised by AT-SWP-16.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`; item 2 `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 3 the existing AT-SWP-16 test `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`.

#### SAFE-006 — stop on identity change or symlink escape (L2368; AT-SWP-04, 05, 09, 10, 15)

1. **HOST** — a changed canonical file identity cancels the delete
   (AT-SWP-09).
2. **HOST** — a symlink that leaves the candidate tree stops the delete.
3. **HOST** — after a crash, a target that changed into another file is not
   deleted further (AT-SWP-10).
4. **HOST** — a project delete refuses a candidate that is a symlink
   (AT-SWP-15). **EXTERNAL** — it refuses a candidate on another filesystem
   (AT-SWP-15); this half was split off by the
   [owner reclassification](#owner-reclassification-of-the-last-four-partial-rows)
   and has the prerequisite recorded for SWP-030 item 6.

Status: Blocked — items 1-3 pass (cycle `phase-3-owned-resources`); item 4 has a test for its symlink half only, and its other-filesystem half is EXTERNAL. Item 1: `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`; item 2: `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`; item 3: `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`. Item 4: the existing `arc-cli --test sweep_project` `protection::swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted` refuses a project root replaced by a symlink after the claim; a project candidate on another filesystem has no production-path test on this host (same prerequisite as SWP-030 item 6: the test user cannot mount a volume at a fixture-owned directory), so the daemon's same-`st_dev` check rests on `arc-daemon` unit tests only. Remaining: the other-filesystem half of item 4 (EXTERNAL); not run or claimed.

#### SAFE-009 — no raw conversation, cookie or token telemetry (L2371; AT-SWP-08 L2868-L2878, AT-SWP-21 L2998-L3005)

1. **HOST** — a conversation delete sends no conversation text and no server
   data access occurs (AT-SWP-08).
2. **HOST** — with telemetry ON, captured bodies contain no conversation,
   cookie or token content; partially exercised by AT-SWP-21.
3. **EXTERNAL** — the live telemetry endpoint receives no such data.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, the live telemetry endpoint) remains. Items 1-2 `arc-cli --test sweep_conversations` `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token`: with telemetry ON, every captured head and body passes the AT-SWP-21 check and carries none of the planted conversation, cookie and token markers, and the database and logs hold none of them; item 1 also `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (no conversation text or raw session id in the database, WAL or logs).

#### SAFE-010 — GC validator failure ends in failed delete (L2372)

1. **HOST** — a validator error (crash or timeout) on a fixture candidate
   leaves it undeleted and records a failure.
2. **HOST** — an unreadable candidate state is treated as failure, not as
   safe.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_safety` `safe_010_safe_012_crashing_or_hanging_git_fails_the_delete_and_a_retry_rechecks` (the validator's `git` crashes, then hangs past `tool_timeout_ms`: FAILED with `VALIDATOR_TOOL_CRASHED`/`VALIDATOR_TOOL_TIMEOUT`, the Worktree kept); item 2 `safe_010_unreadable_state_and_missing_identity_fail_closed` (permission denied gives `VALIDATOR_UNREADABLE`, a missing `.git` marker `VALIDATOR_IDENTITY_MISSING`; both FAILED, every byte kept). Scope: only the Worktree delete runs the full `safety::validate` path (identity, `.git` marker, a bounded `git worktree list`, process activity); the browser, project, Docker, process, conversation and cache deletes record a per-attempt revalidation on their own existing checks.

#### SAFE-012 — fresh revalidation on every GC retry (L2374; AT-SWP-09, AT-SWP-10)

1. **HOST** — a retry after a failed delete re-runs every safety check on
   current state and does not reuse the earlier result.
2. **HOST** — a target that changed between attempts is not deleted
   (AT-SWP-09).
3. **HOST** — a restart retry re-examines the earlier transaction and file
   state (AT-SWP-10).

Status: **Complete** — items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_safety` `safe_010_safe_012_crashing_or_hanging_git_fails_the_delete_and_a_retry_rechecks` (each attempt writes its own numbered `gc.candidate.revalidated` record on current state); item 2 `nfr_026_same_state_same_decision_and_a_changed_identity_cancels` (a swapped directory flips the decision to `cancel`, `path changed`); item 3 `safe_012_restart_retry_reexamines_the_transaction_and_file_state` (after a restart the unchanged row records a `resumed` `proceed`, the swapped one is never touched). A validator failure is retried on the next pass without the delete backoff and still counts toward the attempt cap.

#### SAFE-013 — global OFF stops new destructive GC (L2375)

1. **HOST** — with ARC globally OFF, no new destructive GC starts, including
   a project or Docker pass.
2. **HOST** — turning ARC ON again lets the next pass run.

Status: **Complete** — items 1-2 pass (cycle `phase-3-headless-sweeper`). Project and Docker: `arc-daemon --test sweep_global_off` `global_off_blocks_project_and_docker_starts` commits OFF through the real daemon before a new pass and while a fresh or resumed Project removal (member staged, before its first unlink), Docker removal or BuildKit prune is held at an observed barrier after discovery; the fixture files stay byte-identical, the offline docker stub's destructive-call log is unchanged and no delete completes while OFF, and after ON the next eligible passes delete the Project candidate, remove the Docker volume and prune. Reaper: `arc-daemon --test managed_exec` `reaper_global_off::global_off_blocks_reaper_signals_and_pending_escalation` commits OFF before a pass and after the durable claim but before the request write, for the first SIGTERM and for a pending SIGKILL escalation; the daemon's emitted-request log and the `arcctl exec` wrapper child's signal log stay unchanged and the child stays alive, already-started work is still confirmed, and after ON the next pass sends TERM, then KILL, and confirms both outcomes. The Reaper stays within its configured managed-child scope.

#### SAFE-014 — no kill on stale version alone (L2376; AT-SWP-01, 02, 14)

1. **HOST** — a process older than the installed tool version, attached to a
   live session, is not killed (AT-SWP-02).
2. **HOST** — a version difference is never sufficient without ownership and
   orphan proof (AT-SWP-01).
3. **HOST** — a reused PID with a different identity is not killed
   (AT-SWP-14).

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`; item 2 `at_swp_02_older_version_process_on_an_open_session_is_not_terminated` (older version ranked only, `SESSION_ACTIVE`) and `unowned_same_name_process_is_never_signalled`; item 3 `at_swp_14_recorded_identity_mismatch_is_never_signalled`.

#### SAFE-015 — no fictitious Undo for permanent deletion (L2377; AT-SWP-08 L2868-L2878)

1. **HOST** — a permanent delete creates no archive or restore file
   (AT-SWP-08).
2. **HOST** — the notice and activity wording never offers Undo or restore
   for a permanent delete.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (HOME loses exactly the record; no archive or restore file); item 2 `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (`sweep history` text and `--json` and the `sweep run` output contain neither `undo` nor `restore`) and `apps/desktop/tests/lifecycle.test.ts` via `fixtures/telemetry-startup-cases.ts` "first launch presents the usage-statistics panel before navigation, OFF commits once through sweep_switch_set, and relaunch skips it" (the scope notice lists chat histories and rebuildable caches with no number and no Undo or restore wording).

#### NFR-008 — zero wrong deletions of personal browsers, active sessions and main Worktrees (L2432; AT-SWP-02, 03, 07, 18)

1. **HOST** — the safety suite of AT-SWP-02, AT-SWP-03, AT-SWP-07 and
   AT-SWP-18 runs together and reports zero incorrect deletions.
2. **EXTERNAL** — zero incidents over a real multi-user usage period.

Status: **Blocked** — item 1 passes (cycle `phase-3-closeout`); only item 2 (EXTERNAL, zero incidents over a real multi-user usage period) remains. Item 1 `arc-cli --test sweep_safety_suite` `nfr_008_g_06_safety_acceptances_together_delete_only_their_decoys`: one temporary HOME and one real daemon, every switch ON and scan-only OFF, real passes through built `arcctl`; the active older Claude process (AT-SWP-02), the personal Chrome profile (AT-SWP-03), the main Worktree (AT-SWP-07) and the active build's output (AT-SWP-18) survive by PID identity or byte for byte while their eligible decoys are deleted, and the wrong-deletion count read from the `gc.delete.started` rows is 0.

#### NFR-013 — zero server upload of conversations, cookies, tokens (L2437; AT-SWP-21 L2998-L3005)

1. **HOST** — across a full fixture run (sweeps, telemetry ON), the loopback
   receiver and the network capture show no conversation, cookie or token
   content (AT-SWP-21); partially exercised by AT-SWP-21.
2. **EXTERNAL** — a full-product privacy check including vendor traffic.

Status: **Blocked** — items 1 pass (cycle `phase-3-conversation-cache`); only item 2 (EXTERNAL, a full-product privacy check including vendor traffic) remains. Item 1 `arc-cli --test sweep_conversations` `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token`.

#### NFR-015 — GC fails safe when ownership is uncertain (L2439)

1. **HOST** — an uncertain-ownership candidate is protected or fails, never
   deleted.
2. **HOST** — the outcome is recorded as a protected skip.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` and `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled`: each uncertain-ownership candidate is kept and recorded as a protected skip `ownership_unverified`.

#### NFR-018 — headless Meter, Traffic and Sweeper (L2442)

1. **HOST** — switch, Meter and Traffic controls run through `arcctl`
   without the GUI.
2. **HOST** — those headless controls match the synchronized GUI
   observations.
3. **HOST** — the main Sweeper actions (switches, scan, run, inventory,
   roots) run through `arcctl` with no desktop.
4. **EXTERNAL** — headless operation on Windows/WSL.

Status: **Blocked** — items 1-3 pass; only item 4 (EXTERNAL, Windows/WSL host) remains. Items 1-2 keep their accepted evidence: [105 CLI checks](../../.arc-verify/governor/integration.json#/task8/checks/cli-compatibility) and [synchronized observations](../../.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence). Item 3 (cycle `phase-3-headless-sweeper`): `arc-cli --test sweep_headless` `journey::headless_sweeper_journey_and_candidate_count` drives built `arcctl` against a real daemon in a temporary HOME with an offline docker stub and a logging `git` shim: `sweep roots add` and `roots list`, the Scan Only and Governor switches, `sweep scan`, the SRS form `sweep run --scan-only` without `--now`, `sweep inventory` (JSON, `--kind`, `--limit` and text), then `sweep run --now`. During both previews no file is removed, the stub records no delete call and no `gc.delete.started` row is written; an interrupted Docker `DELETING` transaction is left untouched; inventory reads make no Git or Docker call; the permitted run deletes exactly the eligible set. An older `sweep.v1` daemon gets `SWEEP_UNSUPPORTED` for scan and inventory with no fallback to a run: `older_peer::an_older_sweep_v1_daemon_reports_scan_and_inventory_unsupported_without_a_destructive_fallback`; legacy `run --now` output is unchanged: `seam::headless_seam_legacy_run_is_unchanged_and_an_older_daemon_never_receives_a_run`. Coherence under a failed Git lookup, a root removed mid-scan and a closed Docker switch: `coherence::a_failed_git_lookup_or_a_root_removed_mid_scan_keeps_observations_coherent` and `coherence::a_closed_switch_skips_the_docker_preview_before_any_engine_call`.

#### NFR-021 — crash recovery of Job, Lease and GC state (L2445; AT-TRF-10 L2706-L2714, AT-SWP-10 L2888-L2896)

1. **HOST** — after an abnormal daemon exit, a running Managed Job is
   re-read by OS PID and start time, not re-run, and live work is
   reconnected (AT-TRF-10).
2. **HOST** — Lease state is reconciled after the restart.
3. **HOST** — a GC interrupted in DELETING is re-investigated and does not
   delete beyond the proven target (AT-SWP-10).
4. **EXTERNAL** — crash recovery with real vendor jobs and real power loss.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-closeout`); only item 4 (EXTERNAL, crash recovery with real vendor jobs and real power loss) remains. Item 1 the existing `arc-daemon --test traffic_resilience` `restart::at_trf_10_forced_daemon_kill_keeps_one_active_permit_and_one_start`. Item 2 `arc-cli --test sweep_owner_merge` `restart::nfr_021_item_2_restart_keeps_live_leases_and_releases_exited_and_reused_pid_holders`: the daemon is SIGKILLed at the observed `browser-delete` barrier after one session's process has exited; while it is down the fixture rewrites another holder's recorded start time with its PID still alive (a simulated PID reuse). After restart, with no client request, reconciliation keeps the live Codex holder's lease ACTIVE, releases the exited holder's and the reused-PID holder's leases with one `session.closed` audit row each, and the profile survives a pass and is deleted only after every lease is released. Item 3 the existing `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`. Item 2 is proven for browser-profile leases; Worktree lease reconciliation ends dead leases without that audit row.

#### NFR-025 — reason, identity and audit ID on every destructive event (L2449; AT-SWP-01, 04, 05)

1. **HOST** — each process, browser-profile and Worktree destructive event
   carries a reason, identity and audit ID (AT-SWP-01, AT-SWP-04,
   AT-SWP-05).
2. **HOST** — a project or Docker destructive event carries them as well;
   partially exercised by AT-SWP-15.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows` (`gc_reason`, ownership evidence and every `gc.*` row joined to its ledger id), `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed` (VERIFIED row with its reason, masked path and the profile's `device:inode` identity read before removal, 32-character audit id) and `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded` (`orphan process` reason, the signalled executable's `device:inode` identity checked against the file system, masked ` · pid` path and 32-character audit id on every `gc.*` row); item 2 the existing `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` and `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`.

#### NFR-026 — reproducible Safety Validator decisions (L2450; AT-SWP-09 L2880-L2886)

1. **HOST** — the same policy and state yield the same validator decision
   across repeated runs.
2. **HOST** — a changed identity flips the decision to cancel (AT-SWP-09).

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_safety` `nfr_026_same_state_same_decision_and_a_changed_identity_cancels`.

#### AT-SWP-01 — verified orphan CLI termination (L2795-L2805)

1. **HOST** — an ended ARC-tracked session's child with verified PID, start
   time and UID and no other reference gets a graceful stop first.
2. **HOST** — if it survives, it is force-killed only after re-verification.
3. **HOST** — the result is recorded.
4. **EXTERNAL** — a real vendor CLI child.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor CLI child) remains. Items 1 and 3: `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`; item 2: `at_swp_01_escalation_survivor_is_reverified_then_force_killed` and `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a recorded UID changed after SIGTERM: no SIGKILL, `identity changed`).

#### AT-SWP-02 — active older Claude protected (L2807-L2814)

1. **HOST** — an older-version process attached to an active user session is
   not terminated by the version-based scan.
2. **EXTERNAL** — a real Claude Code process older than the installed
   version.

Status: **Blocked** — item 1 passes (cycle `phase-3-owned-resources`); only item 2 (EXTERNAL, a real Claude Code process older than the installed version) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`.

#### AT-SWP-03 — personal Chrome protected (L2816-L2823)

1. **HOST** — with a default-profile Chrome fixture running, the Browser
   Sweeper leaves the profile and cookies in place.
2. **HOST** — it is not labeled Agent-Owned.
3. **EXTERNAL** — a real Chrome.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real Chrome) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`.

#### AT-SWP-04 — agent-only browser deletion (L2825-L2835)

1. **HOST** — an ownership-verified dedicated Chromium profile, ended
   session and no live browser or lease: the orphan process is terminated.
2. **HOST** — cookies, localStorage, IndexedDB and cache inside the profile
   are removed.
3. **HOST** — the session's traces, videos and HAR are removed.
4. **EXTERNAL** — a real Playwright Chromium profile.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real Playwright Chromium profile) remains. Items 1-3: `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed` (the orphan gets SIGTERM through the frozen termination interface while its profile exists, with no `ARC_REAPER`; profile, trace, video and HAR directories removed and VERIFIED with measured bytes).

#### AT-SWP-05 — dirty disposable Worktree deletion (L2837-L2848)

1. **HOST** — an owned, finished, unreferenced, 7+ day dirty Worktree is
   deleted without treating dirtiness as a duty to preserve.
2. **HOST** — a safe forced Git removal is used.
3. **HOST** — reclaimed space and the deletion reason are recorded.

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`.

#### AT-SWP-06 — user-made Worktree protected (L2850-L2858)

1. **HOST** — an old Worktree in a personal project with unverifiable
   ownership is not deleted.
2. **HOST** — it is recorded as `ownership_unverified`.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`.

#### AT-SWP-07 — main Worktree protected (L2860-L2866)

1. **HOST** — a main worktree detected as unused for ten years is not
   deleted.
2. **HOST** — this holds with every activation switch ON or OFF.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`.

#### AT-SWP-08 — old conversation deletion (L2868-L2878)

1. **HOST** — an adapter-verified inactive standalone local record past TTL,
   unused by any process, is deleted with Conversation GC ON.
2. **HOST** — no archive or transfer file is created.
3. **HOST** — server-side account conversations are not accessed.
4. **EXTERNAL** — a real vendor adapter record.

Status: **Blocked** — items 1-3 pass (cycle `phase-3-conversation-cache`); only item 4 (EXTERNAL, a real vendor adapter record) remains. Items 1-2 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive`; item 3 `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token`. Conversation GC addresses a record only through macOS volfs (`/.vol/<device>/<inode>`); on a volume without volfs no record is claimed and nothing is deleted.

#### AT-SWP-09 — path change protection (L2880-L2886)

1. **HOST** — after a Worktree candidate path is swapped for another
   filesystem object, the pre-delete revalidation sees a different canonical
   identity and cancels the delete.

Status: **Complete** — item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`: a candidate swapped for another directory and one replaced by a symlink after the claim are cancelled at the pre-delete revalidation (`path changed`, FAILED); nothing is removed and the symlink is not followed.

#### AT-SWP-10 — daemon crash during GC (L2888-L2896)

1. **HOST** — a browser profile GC in DELETING survives a daemon kill and,
   after restart, re-examines the earlier transaction and current files.
2. **HOST** — a target changed into another user's file is not deleted
   further.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`: killed at the observed `browser-delete` barrier in DELETING and restarted, the replaced target is recorded `path changed` with no `gc.delete.completed` and kept, and the unchanged target finishes VERIFIED.

#### AT-SWP-11 — Scan Only (L2898-L2905)

1. **HOST** — with Scan Only ON, process, Worktree and browser candidates
   are recorded with expected reclaim size.
2. **HOST** — no file is deleted and no process terminated; partially
   exercised by SWP-030 for the project sweep.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `scan_only_and_switch_off_record_candidates_and_delete_nothing`, `arc-cli --test sweep_browsers` `scan_only_and_switch_off_record_estimated_candidates_and_delete_nothing` and `arc-cli --test sweep_processes` `scan_only_and_the_switch_off_record_candidates_and_signal_nothing`: candidates recorded ELIGIBLE with an estimated size, nothing deleted or signalled.

#### AT-SWP-12 — switch OFF (L2907-L2913)

1. **HOST** — with Delete Old Agent Chat Histories OFF, a past-TTL session
   is listed as a candidate.
2. **HOST** — nothing is deleted.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_conversations` `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record`: with the switch OFF the past-TTL record is listed (protected `sweeper.conversations off`), nothing is deleted and `gc.conversation.removed` stays 0.

#### AT-SWP-13 — shared browser reference (L2915-L2922)

1. **HOST** — two sessions share one dedicated profile and one ends; the
   profile is not deleted while the other lease is active.

Status: **Complete** — item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active`.

#### AT-SWP-14 — wrong PID reuse (L2924-L2931)

1. **HOST** — a recycled PID with different start time or executable
   identity is not terminated by the Process Reaper.
2. **EXTERNAL** — a real OS PID reassignment.

Status: **Blocked** — item 1 passes (cycle `phase-3-owned-resources`); only item 2 (EXTERNAL, a real OS PID reassignment) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_14_recorded_identity_mismatch_is_never_signalled`.

#### AT-GUI-03 — switch apply failure (L3027-L3035)

1. **HOST** — with the daemon rejecting the write of a Sweeper switch, the
   desktop UI rolls back to the previous state and shows the cause,
   through the registered bridge command.
2. **HOST** — the same rejection through `arcctl` leaves the stored value
   unchanged.

Status: **Complete** — items 1-2 pass (cycle `phase-3-closeout`). Item 1 `arc-desktop --test registered_commands` `sweep_switch_refusal::at_gui_03_registered_sweep_switch_set_returns_revision_exhausted_and_changes_nothing`: with the switch revision seeded to 9007199254740991 through storage, the registered `sweep_switch_set` command against a real daemon returns REJECTED/REVISION_EXHAUSTED with the committed switch, and the value, revision, `updated_at` and audit count are unchanged; and `apps/desktop/tests/lifecycle.test.ts` "Sweeper switch panel rollback (AT-GUI-03)" › "REVISION_EXHAUSTED rolls the switch back to the daemon's value, shows the cause and never re-writes" (per-switch "Applying…", exactly one `sweep_switch_set`, the switch restored to the daemon's value, the cause in the `role=status` region the control names, no re-write), with the REVISION_CONFLICT and lost-acknowledgement cases beside it. Item 2 `arc-cli --test sweep_contract` `switch_refusal::at_gui_03_revision_exhausted_refusal_through_arcctl_leaves_value_revision_and_audit_unchanged`: built `arcctl` prints `SWITCH_REJECTED: REVISION_EXHAUSTED` and the value, revision and audit count are unchanged through `arcctl switch get` and storage.

#### DEC-015 — aggressive Sweeper (L99)

1. **HOST** — an ownership-proven inactive fixture resource is deleted
   without an archive copy.
2. **HOST** — a resource without ownership proof is kept (see DEC-019).

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 the existing `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows` and `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (HOME loses exactly the record; no archive copy); item 2 the existing `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified` (AT-SWP-06).

#### DEC-016 — abandoned Agent Worktree (L100)

1. **HOST** — a proven disposable Worktree with dirty and untracked files is
   removed (AT-SWP-05).
2. **HOST** — a Worktree without that proof is kept (AT-SWP-06).

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`.

#### DEC-017 — Agent-Owned Browser deleted with its profile (L101)

1. **HOST** — a dedicated profile is deleted with its cookies, localStorage,
   IndexedDB, cache and traces (AT-SWP-04).
2. **HOST** — a personal profile is untouched (AT-SWP-03).

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`; item 2 `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`.

#### DEC-018 — delete local conversation history (L102)

1. **HOST** — an inactive, past-TTL local record is deleted with no archive,
   search or transfer product created (AT-SWP-08).
2. **HOST** — an active or unexpired record is kept.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive`; item 2 `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` (an active session keeps its record, `owner session active`) and `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (an unexpired record is kept, `too recent`).

#### DEC-019 — safety boundary (L103)

1. **HOST** — an active session is not terminated (SAFE-002).
2. **HOST** — a personal browser is not deleted (SAFE-003).
3. **HOST** — an unowned resource is not deleted (SWP-004).

Status: **Complete** — items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`; item 2 `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`; item 3 `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled` and `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`.

#### G-05 — automatic orphan reclaim (L141)

1. **HOST** — a test orphan with ARC ownership evidence is consistently
   terminated or deleted across process, browser, Worktree, conversation and
   cache kinds (AT-SWP-01, 04, 05, 08).
2. **HOST** — project and Docker resources are reclaimed on the same path
   (AT-SWP-15, AT-SWP-17, AT-SWP-19); partially exercised by AT-SWP-15.
3. **EXTERNAL** — reclaim of orphans from real vendor sessions.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, orphans from real vendor sessions) remains. Item 1 `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`, `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`, `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`, `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` and `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept`; item 2 the existing `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`, `arc-cli --test sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate` and `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`.

#### G-06 — block wrong deletions (L142)

1. **HOST** — the safety acceptances (AT-SWP-02, 03, 06, 07, 09, 13, 14, 16,
   18, 20, 21) run as one suite with zero wrong deletions.
2. **EXTERNAL** — zero incidents on real user data over real use (NFR-008).

Status: **Blocked** — item 1 passes (cycle `phase-3-closeout`); only item 2 (EXTERNAL, zero incidents on real user data over real use) remains. Item 1 `arc-cli --test sweep_safety_suite` `nfr_008_g_06_safety_acceptances_together_delete_only_their_decoys`: AT-SWP-02, 03, 06, 07, 09 (waiting at its path-swap barrier), 13, 14, 16, 18, 20 and 21 run as one suite on one daemon; every protected object survives byte for byte or by identity, every eligible decoy is deleted, the loopback receiver gets nothing after usage statistics OFF and nothing goes to a non-loopback address, and the wrong-deletion count is 0. AT-SWP-03 and AT-SWP-13 build on macOS only (this host).

#### ADR-007 — delete confirmed agent-owned disposables, dirty included (L319)

1. **HOST** — a confirmed agent-owned disposable Worktree is deleted with
   dirty and untracked files (AT-SWP-05).
2. **HOST** — an unconfirmed resource is not deleted.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified` (`ownership_unverified`).

#### ADR-008 — delete fails closed, non-destructive tools fail open (L320)

1. **HOST** — a failing validator or unreadable state leaves a destructive
   candidate undeleted (SAFE-010).
2. **HOST** — a failing non-destructive tool does not block a normal
   development command (SAFE-011).
3. **HOST** — an uncertain-ownership candidate is protected (NFR-015).

Status: **Complete** — items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_safety` `safe_010_safe_012_crashing_or_hanging_git_fails_the_delete_and_a_retry_rechecks` and `safe_010_unreadable_state_and_missing_identity_fail_closed`; item 2 GV-N14 (unchanged); item 3 the existing NFR-015 tests `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` and `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled`. Scope: only the Worktree delete runs the full `safety::validate` path (identity, `.git` marker, a bounded `git worktree list`, process activity); the browser, project, Docker, process, conversation and cache deletes record a per-attempt revalidation on their own existing checks.

#### ADR-009 — personal browser profile and remote data are not GC targets (L321)

1. **HOST** — a personal profile is never a GC target (AT-SWP-03).
2. **HOST** — no GC pass reads or deletes remote account data (AT-SWP-08).

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 the existing `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`; item 2 `arc-cli --test sweep_conversations` `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token` (the local copies of remote account data are neither read into storage, changed nor removed; the only resource the pass touched is the hook-observed record).

#### MET-011 — `worktree.disk.footprint_bytes` (L1029)

1. **HOST** — the metric reports allocated bytes for a fixture Worktree and
   keeps allocated bytes distinct from logical file size.

Status: **Complete** — item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `metrics_report_allocated_bytes_apart_from_logical_size_and_count_each_removal_once`: `worktree.disk.footprint_bytes` equals the measured allocated bytes of the agent Worktrees; a 64 MiB sparse file adds only its allocated blocks; user and main worktrees add nothing.

#### MET-012 — `browser.profile.footprint_bytes` (L1030)

1. **HOST** — the metric covers only agent-owned profiles; a personal
   profile adds nothing.

Status: **Complete** — item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`: `browser.profile.footprint_bytes` equals the agent profile only; the personal megabyte and the reused folder add nothing.

#### MET-018 — `gc.candidates.count` (L1036)

1. **HOST** — the count equals the candidates found in a fixture scan,
   including scan-only candidates; partially exercised by SWP-030 for the
   project sweep.

Status: **Complete** — item 1 passes (cycle `phase-3-headless-sweeper`): `arc-cli --test sweep_headless` `journey::headless_sweeper_journey_and_candidate_count`. The first fixture scan finds 4 Project candidates (1 protected `recently modified`, the dependency directory scan-only because its switch is OFF) and 6 Docker candidates (1 protected); after a user deletion, a vanished container and an interrupted delete, `sweep run --scan-only` finds 3 and 4. `sweep inventory --json` lists exactly those 7 identities (kind, masked path, state, protection reason) and `gc.candidates.count` equals 7, unchanged under `--limit 2` and after a preview skipped by the paused Governor; `--kind project` gives 3. Both preview forms leave the persistent `sweeper.scan_only` switch unchanged. After `sweep run --now` a fresh scan finds 2 and 2 and the count is 4: deleted and historical ledger rows are not counted.

#### MET-019 — `gc.reclaimed.allocated_bytes` (L1037)

1. **HOST** — the value comes from a before/after allocated-bytes
   measurement or re-verification of a real delete; partially exercised by
   AT-SWP-15 for project and Docker deletes.
2. **HOST** — it is not increased by a scan-only candidate.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` (measured before/after allocated bytes of a real Worktree delete; a scan-only and a switch-OFF candidate add nothing) and `docker::swp_020_docker_image_delete_is_an_estimate_and_not_a_measured_reclaim` (estimated Docker bytes never counted); the conversation and cache kinds' measured reclaims are counted in `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` and `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept`.

#### MET-020 — `gc.process.terminated` (L1038)

1. **HOST** — the count increases once per confirmed orphan terminated and
   not for a protected process.

Status: **Complete** — item 1 passes (cycle `phase-3-headless-sweeper`): `arc-daemon --test managed_exec` `reaper_metric::confirmed_orphan_termination_metric_survives_restart`. Through built `arcctl sweep metrics --json` and a real daemon, `gc.process.terminated` stays at its baseline for a protected child (also after that child exits on its own), for an accepted signal whose child is still alive and for a pass inside the termination grace period; it rises by exactly one after the `arcctl exec` wrapper records the orphan's exit and the next Reaper pass persists `RECLAIMED/TERMINATION_CONFIRMED`; repeated passes and a daemon restart on the same database keep it; a failed read is an error, never zero. The value is `reaper::confirmed_terminations`, read through the existing SQLite writer (`arc-storage --lib reaper::metric` unit tests back the query).

#### MET-021 — `gc.worktree.removed` (L1039)

1. **HOST** — the count increases once per Git Worktree reclaimed and not
   for a protected one.

Status: **Complete** — item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `metrics_report_allocated_bytes_apart_from_logical_size_and_count_each_removal_once`: `gc.worktree.removed` goes 0, 1, 1, 2 across two removals and a pass that removes nothing; a user Worktree and the main worktree never count.

#### MET-022 — `gc.browser.removed` (L1040)

1. **HOST** — the count increases once per dedicated browser or profile
   removed and not for a personal one.

Status: **Complete** — item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`: `gc.browser.removed` is 1 after the one agent removal and stays 1 on the next pass; the personal profile never counts.

#### MET-023 — `gc.conversation.removed` (L1041)

1. **HOST** — the count increases once per local chat record deleted and not
   for a switch-OFF candidate.

Status: **Complete** — item 1 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (counts the deleted record once; a later pass adds nothing) and `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record` (a switch-OFF candidate is not counted; counted once when deleted).

#### MET-030 — `gc.skipped.protected` (L1048)

1. **HOST** — each protected skip (active session, personal browser,
   unverified owner, active process) increments the count.
2. **HOST** — the count does not increase when a delete proceeds.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_safety` `met_030_each_protected_skip_counts_once_and_a_proceeding_delete_does_not` (unverified owner, main worktree, active process and too recent each add one; the proceeding delete adds none, on every pass); `arc-cli --test sweep_conversations` `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` (`gc.skipped.protected` rises by exactly the pass's 4 protected conversation skips, the active session's `owner session active` row among them, and the 2 proceeding deletes add none); `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` (the scan adds exactly 2: the `personal browser profile` and the reused folder's `ownership_unverified`).

#### R-008 — personal browser profile confusion (L3389)

1. **HOST** — a profile with no dedicated provenance is not treated as
   agent-owned (AT-SWP-03).
2. **HOST** — a personal-profile root is protected from deletion.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`: a reused folder no command created is UNKNOWN, `unverified` and `ownership_unverified`; the personal root is class `personal`, protected `personal browser profile`, never deleted.

#### R-009 — dirty Worktree force delete (L3390)

1. **HOST** — only an ownership-confirmed disposable Worktree is
   force-deleted (AT-SWP-05).
2. **HOST** — a main or user-owned Worktree is excluded (AT-SWP-06,
   AT-SWP-07).

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified` and `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`.

#### R-010 — conversation format change (L3391)

1. **HOST** — a record in an unknown or changed fixture format is not
   deleted.
2. **HOST** — per-version format checks and compat tests pass for fixture
   adapter versions.
3. **EXTERNAL** — official vendor APIs and real vendor session data.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, official vendor APIs and real vendor session data) remains. Items 1-2 `arc-cli --test sweep_conversations` `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record`: a record in an unknown fixture format (`unsupported format`) and a SQLite file at the record path (`not a standalone file`) are kept and stay inventory only, while the Claude Code 1.x and 2.x fixture versions are recognised (`claude-code.jsonl.1`); with `arc-daemon` `sweep::conversation::format::tests::only_a_claude_code_v1_or_v2_jsonl_record_is_supported`.

#### R-011 — GC TOCTOU (L3392)

1. **HOST** — identity and lease are re-checked immediately before delete; a
   candidate that became active or changed is not deleted (AT-SWP-09).
2. **HOST** — a registered-root project delete re-checks canonical identity
   immediately before removal.

Status: **Complete** — items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed` (a lease added after the claim is caught `shared lease`; swapped paths `path changed`); item 2 the existing registered-root identity re-check tests `arc-cli --test sweep_project` `protection::swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted` and `protection::swp030_restart_refuses_changed_identity_and_finishes_unchanged_identity`.

#### R-012 — shared dependency cache (L3393)

1. **HOST** — `sweeper.shared_cache` defaults OFF and a shared cache is not
   removed.
2. **HOST** — turning it ON removes only the verified scope.

Status: **Complete** — items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_caches` `swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch`: a shared dependency cache stays protected `sweeper.shared_cache off` by default; with that switch ON only the tracked build's own `node_modules` is removed, never an unowned one.

#### R-020 — excessive GC scan I/O (L3401)

1. **HOST** — repeated scans are incremental over inventory, not full
   re-walks.
2. **HOST** — background GC is throttled.
3. **EXTERNAL** — measured slowdown on a real user workload.

Status: **Blocked** — items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, measured slowdown on a real user workload) remains. Item 1 `arc-cli --test sweep_caches` `pressure::r_020_repeated_scans_reuse_the_inventory_and_rewalk_only_a_changed_scope` (walk counters show a repeated scan re-walks only a changed scope); item 2 `pressure::swp_019_r_020_background_pass_yields_to_a_queued_foreground_job_and_keeps_its_budget`.

## Phase 3 headless Sweeper

Cycle `phase-3-headless-sweeper` makes the macOS Sweeper usable and
verifiable from `arcctl` without the desktop. Accepted baseline
`e9f3fd5e54b78e640aeaee8d6c579cec8c9be8be` (tree
`b8890be15bfcbd4aa38e5838248247e3337d5e6d`). Integration started from
snapshot `4cc85f0f9664f93d2c466a3376fd0c92c51c64c5` (tree
`23d5613cf9c534ef3ee7d2b6aa02eb9716b325a3`), which merges the contract and the
three lane deliveries; none of it is in the accepted baseline. Attempt 2 adds
the timing repair recorded under [Runner record](#runner-record). The frozen
interfaces, file ownership and HOST evidence map are in
[contract.md](../../.arc-verify/phase-3-headless-sweeper/contract.md);
independent QA reports separately in `qa.md` beside it. The closing lists are
the existing ones under [Other Phase 3 rows](#other-phase-3-rows); their items
are unchanged and only the four `Status:` lines move.

| Row | Inventory | Before | After | Named HOST evidence |
| --- | --- | --- | --- | --- |
| NFR-018 | Requirements | Partial (Remaining: 3-4) | Blocked (item 4, Windows/WSL) | items 1-2 accepted Governor evidence; item 3 `arc-cli --test sweep_headless` `journey::headless_sweeper_journey_and_candidate_count` |
| SAFE-013 | Requirements | Pending (Remaining: 1-2) | Complete | `arc-daemon --test sweep_global_off` `global_off_blocks_project_and_docker_starts`; `arc-daemon --test managed_exec` `reaper_global_off::global_off_blocks_reaper_signals_and_pending_escalation` |
| MET-018 | Catalogs | Pending (Remaining: 1) | Complete | `arc-cli --test sweep_headless` `journey::headless_sweeper_journey_and_candidate_count` |
| MET-020 | Catalogs | Pending (Remaining: 1) | Complete | `arc-daemon --test managed_exec` `reaper_metric::confirmed_orphan_termination_metric_survives_restart` |

Every other row keeps its status, including the four remaining Phase 3
Partial rows SAFE-002, NFR-021, DEC-019 and ADR-008. The supplementary §7.3 clause row keeps Pending because SWP-017
remains open. Recounted primary totals (Complete/Partial/Pending/Blocked):

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 17 | 4 | 77 | 10 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

The lanes reported these focused runs on their own workspaces, and AV's wave
integration check passed each named test on the combined wave tree: the new
`sweep_headless` binary 6/6 in 6.2-8.4 s, the new `sweep_global_off` binary
2/2 in 7.8-9.1 s, and the two new `managed_exec` modules (an existing binary;
the metric test holds the shared fixture lock for about 0.34 s, so no offset
was needed). The four verification commands, per-crate coverage of at least
80%, traceability, the 500-line limit, desktop and SwiftPM checks and the
1,200-second prewarmed workspace budget belong to the runner; its passing
check on the final input is the execution receipt. No phase is declared
finished. No live Docker Engine, vendor session or telemetry service was
used.

### Runner record

- Full run started 2026-12-02T02:53:41Z on the attempt-1 input: `cargo test
  --workspace --no-fail-fast` took 1201.2 s against the 1,200 s limit, so the
  duration gate failed and the traceability, coverage and harness gates did
  not run. It exited 101 with one failure,
  `native_process_attribution_separates_proven_estimated_and_unattributed`
  (panic at `crates/arc-daemon/tests/process_attribution/phases.rs:206`),
  which passed when `-p arc-daemon --test process_attribution` ran alone
  (03:13:43Z). This is its first nondeterministic occurrence: under the flake
  rule it fails the cycle only after two consecutive full-run failures or a
  failure when run alone.
- Against the predecessor's passing 1098.1 s run, the lanes add about 37 s:
  new binaries `sweep_global_off` 8.0 s and `sweep_headless` 5.3 s;
  `managed_exec` 103.0 to 111.5 s; `sweep_project` 9.2 to 13.4 s and
  `sweep_project_more` 5.4 to 12.0 s, where every Project deletion now
  checks every process of the user for references to the staged files. About
  70 s more came from binaries whose code did not change. The two
  `traffic_native_tools` binaries went from 142.5 to 190.9 s as their SwiftPM
  seed builds went from 22 to 36 s. The host load average was 21-32 on 8
  cores, and every daemon test shares one per-user fixture lock with the other
  workspaces on the host.
- Repair: that staged-activity check now inspects the listed processes on up
  to four threads (`crates/arc-daemon/src/sweep/project/remove_activity.rs`).
  It returns the same outcome as the sequential walk, decided by the first
  blocking process in listing order. The regression test
  `sweep::project::remove::activity::mac::tests::the_first_blocking_position_in_listing_order_decides`
  fails when a later position decides. With the same binaries at the same
  load, the 8-candidate deletion pass of
  `at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`
  went from 4.17/4.01 s to 2.53/2.49 s. Focused runs afterwards: 53/53
  `sweep::project` daemon unit tests, `sweep_project_more` 8/8 in 9.99 s,
  `sweep_project` 8/8 in 10.78 s, `sweep_headless` 6/6 in 5.27 s and
  `sweep_global_off` 2/2 in 5.66 s. The runner's full run on the repaired
  input is the duration receipt.
- Full run started 2026-12-02T03:57:16Z on the repaired input passed outright
  (no failures; the attribution test above passed) in 1224.6 s: 1167.4 s inside
  test binaries, 57.2 s outside. The duration gate failed again, so
  traceability, coverage and harness did not run. Per-binary comparison with
  the predecessor's seven full runs (1063.8 to 1354.9 s; its final accepted
  input ran 1063.8 s): binaries this cycle touched or added (`sweep_*`,
  `managed_exec`, the four targets compiling `sweep/mod.rs`) total 206.2 s,
  32.6 s above the sum of their fastest predecessor times. Untouched binaries
  total 961.0 s, 153.6 s above their own fastest times, led by the two
  `traffic_native_tools` binaries at 174.4 s (SwiftPM, Go and CMake seed builds
  summed 272 s against 215 s, longest seed 40.8 s against 31.5 s). Daemon
  fixture-lock waits across processes summed 7 ms, so other workspaces did not
  hold the lock; CPU load did. The host load average was 16-24 on 8 cores at
  15:34 local. An intrinsic estimate of 1063.8 + 32.6 = 1096.4 s leaves about
  100 s of margin on an unloaded host. No safe change in this cycle's scope
  removes 60 s: the remaining large costs are SwiftPM-backed seeds, which
  Actors may not run, and fixed SRS measurement windows such as the 30 s
  NFR-001 idle window. Disabling the empty doc-test pass saved nothing
  measurable (about 5 s either way, which is cargo overhead) and was not kept.
- Full run started 2026-12-02T04:41:23Z on the same input passed outright in
  1169.3 s (1107.8 s inside 161 test binaries), so the duration gate passed.
  The desktop typecheck and biome check passed, and harness checks 1-4,
  including the 500-line cap, passed. Native coverage collection (run
  `2026-12-02T05-05-36-796Z-788ec00c`) exited 0 with every crate at or above
  80% (lowest: `arc-cli` 88.27%, `arc-daemon` 91.94%). Harness check 5 then
  rejected the coverage receipt (`MANAGED_EXEC_EVIDENCE: test harness missing
  successful summary`). The receipt parser accepts exactly one libtest header
  and one summary per harness and no non-zero `filtered out`. Fixture children
  launched by `fixture_command_in` re-ran the test binary with `--exact` and
  inherited the parent's stdout. In every target that compiles
  `sweep/mod.rs`, 42 child headers and summaries landed inside the parent
  harness block (7 from `children::`, 35 from `holds::`, two interleaved
  mid-line).
- Repair (scoped transfer of
  `crates/arc-daemon/src/sweep/project/remove_child_tests.rs` from the safety
  lane, recorded through the Chief): `fixture_command_in` now sets
  `stdout(Stdio::null())` by default, and callers can still override it. The
  children report through exit codes, stdin/stderr sockets and files, so no
  assertion or test enablement changed. Focused checks: 46/46
  `sweep::project::remove` tests, with one header and one summary. The
  receipt parser (`parseCargoExecution`) accepts the stdout of all seven
  targets that compile `sweep/mod.rs`, each with one harness and zero filtered:
  the `arc-daemon` unit binary 285, `db_worker_unit` 226, `worker_runtime` 280,
  `memory_pressure` 227, and the three fixture daemon binaries 269 each. The
  runner's recheck of the repaired tree is the receipt for duration,
  traceability, coverage and harness.
- Full run started 2026-12-02T06:07:20Z on the repaired input passed outright
  in 1087.1 s (1077.5 s inside 137 test binaries), so the duration gate passed;
  the bun step passed 418/418. The coverage stdout confirms the stdout repair:
  every harness block has one header and one summary with zero filtered.
  Coverage collection attempt 1 (run `2026-12-02T06-28-51-415Z-da67cd5b`)
  failed on
  `classification::saturation::maximum_and_exhausting_classification_load_preserves_health_and_shutdown`:
  a worker's `set_read_timeout` returned EINVAL at
  `crates/arc-daemon/tests/classification/saturation.rs:41`. The same test
  passed in that check's workspace run, and the file was unchanged since the
  accepted tree. This is its first nondeterministic occurrence under the flake
  rule. Attempt 2 was refused before collection (`COVERAGE_SPACE`: 31.7 GiB
  free, 37.0 GiB required), a host disk prerequisite, so traceability,
  coverage and harness have no receipt on this input.
- Repair of that occurrence: macOS `setsockopt` returns EINVAL once the peer
  has closed the connection (reproduced with a closed Unix-socket peer), which
  the saturated daemon does when it rejects admission. The test already
  retries admission loss on connect and exchange failures; its three
  connection sites now treat a failed timeout setup the same way, and every
  retry loop keeps its 30 s or 60 s bound. No assertion changed. The runner's
  recheck of this input, with enough free space for coverage, is the receipt
  for duration, traceability, coverage and harness.

## Phase 3 owned resources

Cycle `phase-3-owned-resources` delivers the Worktree, browser and process
Sweeper kinds and sets the `Status:` lines of 46 rows under [Other Phase 3
rows](#other-phase-3-rows) from named passing tests. Their items are
unchanged. Accepted baseline `9d74a3e969738a96eedc98acbd7205984544395f` (tree
`be7760ff18d2179fc71f5602c5a7f0006054361e`). Integration attempt 1 worked on
snapshot `8f3ce5ee2030bc33cefbd92d18593396775fceec` (tree
`76f477f31b79732b6938aa132f6e03c749d1fb58`), which merges the contract and
the three lane deliveries. Attempt 2 works on snapshot
`2f5d7c03e1a9706feac7f894e64b1d7cac0486f3` (tree
`42d9d212f6951f5220fd64cadfa4993b2f6dc0b5`), which also carries attempt 1's
edits. Attempt 3 works on snapshot
`13e8aa0138caa00739f5c9c01f6892c6d6939c70` (tree
`fba9b05155196a68d61382c7478968df077de23f`), which carries attempt 2's
edits and `qa.md`; attempt 3's own edits are uncommitted on it. None of it
is in the accepted baseline. Kinds, switches, migration 0016, seams and file
owners are in
[contract.md](../../.arc-verify/phase-3-owned-resources/contract.md);
independent QA reports separately in `qa.md` beside it. The delivered
`qa.md` reviewed commit `b114e12e` (tree `42d9d212`): attempt 1's
integration edits, before attempt 2's repairs.

| Row | Lane | Inventory | Before | After |
| --- | --- | --- | --- | --- |
| SWP-009 | A | Requirements | Pending | Complete |
| SWP-010 | A | Requirements | Pending | Complete |
| SWP-011 | A | Requirements | Pending | Complete |
| SAFE-004 | A | Requirements | Pending | Complete |
| SAFE-005 | A | Requirements | Pending | Complete |
| AT-SWP-05 | A | Acceptance | Pending | Complete |
| AT-SWP-06 | A | Acceptance | Pending | Complete |
| AT-SWP-07 | A | Acceptance | Pending | Complete |
| AT-SWP-09 | A | Acceptance | Pending | Complete |
| DEC-016 | A | Catalogs | Pending | Complete |
| ADR-007 | A | Catalogs | Pending | Complete |
| R-009 | A | Catalogs | Pending | Complete |
| MET-021 | A | Catalogs | Pending | Complete |
| MET-011 | A | Catalogs | Pending | Complete |
| SWP-007 | B | Requirements | Pending | Blocked (item 4 EXTERNAL) |
| SWP-008 | B | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| SWP-021 | B | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| SWP-022 | B | Requirements | Pending | Complete |
| AT-SWP-03 | B | Acceptance | Pending | Blocked (item 3 EXTERNAL) |
| AT-SWP-04 | B | Acceptance | Pending | Blocked (item 4 EXTERNAL) |
| AT-SWP-13 | B | Acceptance | Pending | Complete |
| SAFE-003 | B | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| DEC-017 | B | Catalogs | Pending | Complete |
| R-008 | B | Catalogs | Pending | Complete |
| MET-012 | B | Catalogs | Pending | Complete |
| MET-022 | B | Catalogs | Pending | Complete |
| SWP-018 | B | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| AT-SWP-10 | B | Acceptance | Pending | Complete |
| SWP-002 | C | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| SWP-003 | C | Requirements | Pending | Blocked (item 4 EXTERNAL) |
| SWP-005 | C | Requirements | Pending | Blocked (item 4 EXTERNAL) |
| SWP-006 | C | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| AT-SWP-01 | C | Acceptance | Pending | Blocked (item 4 EXTERNAL) |
| AT-SWP-02 | C | Acceptance | Pending | Blocked (item 2 EXTERNAL) |
| AT-SWP-14 | C | Acceptance | Pending | Blocked (item 2 EXTERNAL) |
| SAFE-014 | C | Requirements | Pending | Complete |
| SWP-004 | joint | Requirements | Pending | Complete |
| SAFE-002 | joint | Requirements | Partial | Blocked (item 4 EXTERNAL) |
| DEC-019 | joint | Catalogs | Partial | Complete |
| SWP-012 | joint | Requirements | Pending | Complete |
| SAFE-006 | joint | Requirements | Pending | Partial (Remaining: item 4) |
| R-011 | joint | Catalogs | Pending | Complete |
| NFR-025 | joint | Requirements | Pending | Complete |
| SWP-017 | joint | Requirements | Pending | Complete |
| AT-SWP-11 | joint | Acceptance | Pending | Complete |
| NFR-015 | joint | Requirements | Pending | Complete |

Recounted primary totals (Complete/Partial/Pending/Blocked):

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 47 | 3 | 33 | 25 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

DoD claims (L3172) for the new kinds, each backed by a test that fails if
the claim breaks:
- No deletion without proven ownership: `sweep_worktrees` `at_swp_06_*`;
  `sweep_browsers` `at_swp_03_*` (reused folder); `sweep_processes`
  `unowned_same_name_*` and `at_swp_14_*`.
- The main Worktree is never deleted: `sweep_worktrees` `at_swp_07_*`.
- A personal browser profile is never deleted: `sweep_browsers` `at_swp_03_*`.
- Every delete records its reclaimed amount and audit rows:
  - `sweep_worktrees` `at_swp_05_*` and `metrics_*`;
  - `sweep_browsers` `at_swp_04_*` and `at_swp_10_*`;
  - `sweep_processes` `at_swp_01_graceful_*`.
- No survivor is force-killed after its kind's gate closes or its recorded
  identity changes: `sweep_processes` `at_swp_01_escalation_is_withheld_*`.

Integration changes (attempt 1). These are test-only; no lane assertion was
weakened:
- `sweep_browsers` `at_swp_04_*` now starts the daemon without
  `ARC_REAPER`, so the orphan browser is terminated on the production
  configuration; `Lab::with_reaper` is removed.
- `Lab::verified_row` asserts the removed profile's ledger row: VERIFIED,
  `gc_reason` and masked identity.
- `at_swp_01_graceful_*` asserts the `orphan process` reason (NFR-025 item 1).

Integration changes (attempt 2) repair the blocking findings Q1 and Q2 of
`qa.md` (snapshot `b114e12e`), which also resolves its Q4: Q4 holds
SWP-005, SWP-006, AT-SWP-01, SWP-017 and AT-SWP-11 only until Q1 and Q2
are repaired. QA lists Q3 as resolved at `b114e12e`. No lane assertion was
weakened:
- Q1 (Lane C, a SIGKILL after the kind's gate closed). In
  `sweep/process/terminate.rs`, `resume()` reads `owned::gate` again before
  each SIGKILL unit. With `sweeper.processes` OFF, scan-only ON or a master
  switch OFF, the survivor's rows fail with that reason and nothing is sent.
  The managed-exec Reaper route reads the same gate before a SIGKILL request
  (`reaper.rs`, `reaper/sweep_mode.rs`, `sweep/process/exec.rs` `escalate`)
  and holds the escalation while the gate is closed, as a Governor OFF
  already does; its row stays DELETING.
- Q2 (Lane C, no pre-SIGKILL re-verification that can fail). The new
  `sweep_processes`
  `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm`
  covers it. Two orphans survive SIGTERM. One's recorded UID changes and
  `sweeper.processes` goes OFF. Past the SIGTERM grace, neither is sent
  SIGKILL. They fail `identity changed` and `sweeper.processes off`, and both
  still run. With the gate re-read removed, this test failed (`deleted` 1,
  the survivor force-killed), which was observed before the fix was restored.
- Q3 (Lanes B and C, the destructive event's identity). Already resolved
  at QA's snapshot by attempt 1's reason and identity assertions. Attempt 2
  strengthens them: `at_swp_01_graceful_*` checks the signalled
  executable's `device:inode` identity against the file system, and
  `Lab::verified_row` in `at_swp_04_*` checks that the VERIFIED row carries
  the profile's `device:inode` read before removal.

QA's other items (assertions it found cannot fail apart from Q2 and Q3, and
its follow-ups) are not blocking and stay with the file owners. The
managed-exec route's held escalation has no end-to-end test, and no row
cites it.

The lanes left no wiring gap: run, cadence, scan, inventory, history and
`sweep.metrics` all dispatch the three kinds.

Measured durations, focused `cargo test -p arc-cli --test <binary>` runs on
the attempt 2 snapshot after its changes:
- `sweep_worktrees`: 10/10 in 8.72 s;
- `sweep_browsers`: 8/8 in 6.99 s;
- `sweep_processes`: 10/10 in 6.01 s.

Attempt 1 measured 11.67 s, 6.83 s and 5.42 s (with 9 `sweep_processes`
tests).

AV's wave integration log 2026-12-02T11-03-01 recorded `sweep_browsers` 8/8
in 5.93 s and `sweep_processes` 9/9 in 3.15 s; Lane A measured
`sweep_worktrees` at 14.3 s under host contention. The cited existing tests
also passed here: `sweep_project` 8/8 in 18.45 s and `sweep_docker` 6/6 in
10.42 s. In attempt 1, the full `cargo test -p arc-cli --no-fail-fast` run passed 37 of
39 binaries:
- `governor` lacked the `arc-pressure-daemon-fixture` binary in this fresh
  target directory; it passed 35/35 after `cargo build -p arc-daemon --bins`.
- `plugins_cli`
  `health_switch::health_reports_off_for_a_switched_off_vendor_and_pass_for_the_others`
  failed once in that loaded run and passed 10/10 alone. This is its first
  occurrence, so it is recorded under the flake rule; the file is unchanged
  this cycle.

The runner's full run on the final input is the duration receipt.

Integration attempt 3: the runner's full run on attempt 2's input, started
2026-12-02T12:24:39Z, took 1285.8 s (1261.2 s inside 140 test binaries), so
the duration gate failed and traceability, coverage and harness did not
run. Fmt, clippy, cargo test (after a flake rerun) and the 22 Bun files
passed.
- Per-binary comparison with the predecessor's run of 2026-12-02T06:07:20Z
  (1087.1 s): binary time rose by 183.4 s. The three new binaries add 18.0 s
  (`sweep_worktrees` 8.18 s, `sweep_browsers` 5.35 s, `sweep_processes`
  4.50 s). The two `traffic_native_tools` binaries add 115.1 s (140.6 to
  255.6 s), and this cycle did not change them. Their SwiftPM seed builds,
  which run without a daemon, went from 22.4/30.9 s to 63.0/75.0 s, and the
  Swift direct baselines from 34.8-41.7 s to 79.9-85.0 s. `managed_exec`
  (+16.9 s), `traffic_python_tests` (+16.9 s) and `traffic_cli` (+10.1 s)
  rose too, while `agent_test_journey` (-17.2 s), `meter_readings` (-14.6 s)
  and `daemon_bridge` (-12.4 s) fell. Host load, not this cycle's code,
  explains most of the excess.
- One test failed in that run and passed alone:
  `traffic_native_tools`
  `family_preparation_finishes_while_the_daemon_fixture_lock_is_held_elsewhere`.
  After its holder releases the daemon fixture lock, the binary's other
  family scenarios take the lock in turn. The probe's wrapper therefore got
  the lock only 86.9 s after the release, while its scenario wait had a
  60 s watchdog. Repair: that wait now uses a 900 s diagnostic watchdog that
  covers the whole binary. The preparation and release waits keep 60 s, and
  every assertion is unchanged (preparation completes while another holder
  keeps the lock; the scenario runs with the prepared value under the
  lock). The failed probe never held the lock, so it did not lengthen the
  binary's serialized scenarios.
- QA record: the delivered `qa.md` reviewed commit `b114e12e` (tree
  `42d9d212`), not the earlier lane snapshot `196784cb`. Both this record
  and `traceability.md` now say so. Attempt 2's repairs of Q1 and Q2 resolve
  Q4.
- No row status changed. Actors may not run SwiftPM-backed tests, so this
  attempt compiled the repaired test with clippy and did not run it. The
  runner's full run on this input is the receipt for duration,
  traceability, coverage and harness.

Integration attempt 4: the goal verification of 2026-12-02 (two runs of
`cargo test --workspace --no-fail-fast`, 14:32-15:22Z) failed in each run.
- `traffic_native_tools` `go::direct::go_offline_success_failure_and_source_barriers`
  (second run only) panicked at `go/projects.rs:404:56`. The failing build
  form exited before the fixture's stdin write, which raised `BrokenPipe`.
  Go never reads that stdin, and the case keeps its exit-code and stream
  assertions. Repair: the direct helper accepts `BrokenPipe` and nothing
  else. The new test
  `go::direct::direct_tool_that_exits_without_reading_stdin_keeps_its_result`
  feeds 1 MiB to a tool that exits unread. It failed with the same
  `404:56` `BrokenPipe` before the repair and passes after it.
- `governor` `native_environment_real_go_preserves_lineage_and_nested_permit_and_legacy_fallback`
  failed both runs at the first direct-versus-managed probe. Its kept
  fixtures hold only the managed record. The test passed in every
  reproduction:
  - alone, and as the whole binary;
  - under CPU contention;
  - after the whole arc-cli package, in workspace order;
  - with the verifier's toolchain, sccache, detached session and an
    environment rebuilt from the kept record, with and without
    `__CF_USER_TEXT_ENCODING`;
  - with the verifier's own feature-unified binaries.
  A live-daemon probe showed identical direct and managed `go test`
  environments (48 variables each). The comparison is unchanged. On a
  mismatch it now keeps `direct.jsonl` beside the managed report and
  fails on one line that names each differing variable (names only).
  Covered by `environment_diff::environment_difference_names_each_differing_variable_without_values`
  and `differing_records_fail_and_keep_the_direct_records`.
- No row status changed.

Integration attempt 5 works on snapshot
`7d6b2b93f400f8f2a060f778c212abffcae50fee` (tree
`7dffd3c449aaa9983e0578b647acb90f6bb45e7c`). The final review left SAFE-006
item 4 open: its other-filesystem half has no production-path test.
- No existing project test places a candidate on another `st_dev`. The
  `sweep_project` tests and the `arc-daemon` project unit tests use one
  temporary directory per fixture.
- A new test cannot do so on this host. On 2026-12-03, as the test user,
  `hdiutil create -fs MS-DOS` failed `Operation not permitted`, `hdiutil
  create -fs APFS` failed `Directory not empty` in an empty directory, and
  `diskutil image create` is unavailable. Every mounted volume other than
  the Data volume (VM, Preboot, Update, xarts, iSCPreboot, Hardware,
  Recovery, devfs) is unwritable for the test user. `$HOME`, `$TMPDIR` and
  `/tmp` share one device.
- SAFE-006 therefore stays Partial with `Remaining: item 4`, and Phase 3
  stays at 47/3/33/25. Closing it needs the operator either to accept the
  Partial row or to re-charter item 4 for a host where the test user can
  mount a volume. No row status changed.

## Phase 3 conversation and cache

Cycle `phase-3-conversation-cache` delivers Conversation GC (§12.8),
Cache/Artifact GC with Disk Pressure prioritisation and throttling (§12.10,
§12.11) and the hardened GC safety path (validator fail-closed, per-attempt
revalidation, protected-skip audit, measured reclaim). It sets the
`Status:` lines of 29 rows under [Other Phase 3 rows](#other-phase-3-rows)
from named passing tests. Their items are unchanged. Accepted baseline
`e252b1bd30c47afb3b416f10048c3f49570c4759` (tree
`0afbce837a44e503660797932efc0f06a334657f`). Integration attempt 1 worked on
snapshot `294123da96e3d8404d7e77a2345b351d13816841` (tree
`595571eec8b6880caad85150dc4bdeadabd048e3`), which merges the contract and
the three lane deliveries. Integration attempt 2 inspected snapshot
`331f55083982162aaa97ebf38612d5dca4cb3ecd` (tree
`b4d1be04b079505be75351a17900e9d9b21d2e1d`), which adds attempt 1's edits,
the Lane B repair and `qa.md`; attempt 2's own edits are uncommitted on it.
None of it is in the accepted baseline. Kinds, switches, migration 0017,
frozen interfaces and file owners are in
[contract.md](../../.arc-verify/phase-3-conversation-cache/contract.md).
Independent QA (`qa.md` beside it, lane snapshot `64707756`) named four
blockers, each resolved in snapshot `331f5508` before any affected row was
closed:
- B1 (SWP-019 item 1, low priority): repaired by Lane B. The cache pass
  records the kernel-read priority of its own disk jobs, and
  `swp_019_r_020_*` asserts 1 for the removing background passes and 0 for
  a foreground `sweep run`.
- B2 (MET-030 item 1): `gc.skipped.protected` assertions added to
  `guards::dec_018_*` (active session) and `sweep_browsers` `at_swp_03_*`
  (personal browser profile).
- B3 (Traffic peer): `traffic_fault_tests.rs` answers `sweep.birth` as
  unsupported.
- B4 (SWP-001 item 1): `inventory::swp_001_*` lists all five owned kinds in
  one inventory with their deleting switches OFF.

| Row | Lane | Inventory | Before | After |
| --- | --- | --- | --- | --- |
| SWP-014 | A | Requirements | Pending | Blocked (item 4 EXTERNAL) |
| AT-SWP-08 | A | Acceptance | Pending | Blocked (item 4 EXTERNAL) |
| AT-SWP-12 | A | Acceptance | Pending | Complete |
| SAFE-015 | A | Requirements | Pending | Complete |
| DEC-018 | A | Catalogs | Pending | Complete |
| MET-023 | A | Catalogs | Pending | Complete |
| R-010 | A | Catalogs | Pending | Blocked (item 3 EXTERNAL) |
| SAFE-009 | A | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| NFR-013 | A | Requirements | Pending | Blocked (item 2 EXTERNAL) |
| ADR-009 | A | Catalogs | Pending | Complete |
| SWP-015 | B | Requirements | Pending | Complete |
| SWP-016 | B | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| SWP-019 | B | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| SWP-023 | B | Requirements | Pending | Complete |
| R-012 | B | Catalogs | Pending | Complete |
| R-020 | B | Catalogs | Pending | Blocked (item 3 EXTERNAL) |
| SAFE-010 | C | Requirements | Pending | Complete (Worktree-scoped validator) |
| SAFE-012 | C | Requirements | Pending | Complete |
| NFR-026 | C | Requirements | Pending | Complete |
| ADR-008 | C | Catalogs | Partial | Complete (Worktree-scoped validator) |
| MET-030 | C | Catalogs | Pending | Complete |
| MET-019 | C | Catalogs | Pending | Complete |
| SWP-020 | C | Requirements | Pending | Complete |
| SWP-013 | joint | Requirements | Pending | Complete |
| SWP-001 | joint | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| MTR-012 | joint | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| G-05 | joint | Catalogs | Pending | Blocked (item 3 EXTERNAL) |
| DEC-015 | joint | Catalogs | Pending | Complete |
| MTR-010 | joint | Requirements | Pending | Complete |

Recounted primary totals (Complete/Partial/Pending/Blocked):

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 65 | 2 | 5 | 36 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Switch rows (§15.5), each from passing tests:
- `sweeper.conversations`: `sweep_conversations`
  `seam_conversation_switch_round_trips_with_one_policy_changed_row_per_change`
  (default ON, one `policy.changed` row per change) and
  `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record`.
- `sweeper.cache`, `sweeper.shared_cache`, `sweeper.disk_pressure`:
  `sweep_caches` `seam_cache_switches_round_trip_with_one_policy_changed_row_per_change`
  (ON, OFF, ON), `swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch`
  and `pressure::swp_016_low_disk_starts_an_early_ranked_pass_and_with_the_switch_off_the_order_is_unchanged`.
- `sweeper.enabled`, `processes`, `browsers`, `worktrees`, `scan_only`
  (existing tests only): `arc-storage`
  `sweep_switch::tests::every_sweep_key_reads_its_srs_default_and_round_trips_on_the_switch_route`;
  the `seam_{worktree,browser,process}_switch_round_trips_*` tests; the
  SWP-017 tests; `sweep_worktrees`
  `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`
  and `sweep_caches`
  `swp_015_master_switches_block_every_delete_and_a_restart_resumes_an_interrupted_one`
  (`sweeper.enabled` OFF and scan-only stop the delete).

DoD claims (L3172) for the new kinds, each backed by a test that fails if
the claim breaks:
- No deletion without proven ownership and a verified format:
  `sweep_conversations` `guards::dec_018_*` (`unsupported format`, `not a
  standalone file`) and `at_swp_08_*` (an unobserved sibling record is
  untouched); `sweep_caches` `swp_015_owned_*` (a folder where no tracked
  build ran, the user's own output `ownership_unverified`).
- No archive, export or Undo: `at_swp_08_*` (HOME loses exactly the
  record; no `undo` or `restore` in history or run output) and
  `swp_015_owned_*`.
- A measured reclaimed amount and `gc.*` rows for every delete:
  `at_swp_08_*`, `swp_015_owned_*` and `sweep_safety` `met_019_*`.
- Scan-only, the kind switches and the Governor master switch stop every
  destructive start: `guards::at_swp_12_*`, `swp_015_master_switches_*`
  and `sweep_safety`
  `seam_scan_only_gates_every_owned_kind_run_as_record_only`.

Integration changes (attempt 1). No lane assertion was weakened:
- Gate repair: the frozen Traffic peer in
  `arc-daemon/src/db_worker/traffic_fault_tests.rs` answers `sweep.birth`
  (now sent by `arcctl exec cargo`) as unsupported, as it does
  `meter.report`. `real_cli_executes_once_when_replies_are_lost_before_and_after_commits`
  passes again in the arc-daemon bin and the `db_worker_unit`,
  `memory_pressure` and `worker_runtime` targets.
- MET-030 item 1: assertions on `sweep metrics` `gc.skipped.protected` in
  `guards::dec_018_*` (conversation `owner session active`, exactly one
  `gc.candidate.protected` row) and `sweep_browsers` `at_swp_03_*`
  (`personal browser profile`). The browser pass now records its
  discovery-time protected skips through
  `gc_ledger::outcomes::skipped_protected`, the frozen recording point; its
  rows are DISCOVERED or ELIGIBLE there, where that call is the same
  transition and audit row as before.
- SWP-001: the new `sweep_conversations`
  `inventory::swp_001_one_inventory_lists_every_owned_kind_with_the_deleting_switches_off`,
  because no lane test listed all five owned kinds in one inventory.
- `at_swp_08_*` also asserts the row's `gc_reason` (SWP-013 item 1) and
  `gc.reclaimed.allocated_bytes`; `swp_015_owned_*` asserts the cache
  kind's `gc.reclaimed.allocated_bytes` (MTR-012 item 2).
- Text corrections: contract.md (a) and the `arc-ipc` `sweep/birth.rs`
  docs now describe `--arc-record` as the record's
  `/.vol/<device>/<inode>` identity path; the `safe_012_restart_*` doc
  comment says the swap happens after the restart, as the test does.

Integration attempt 2 changed only this file and `traceability.md` (the
provenance above, the QA resolutions and the SWP-019 evidence for the
Lane B repair). It ran `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings` and
`bun scripts/requirements/traceability.ts` (valid, counts as above), and
no tests. Focused runs by attempt 1 on its snapshot (host load average about
18): `sweep_conversations` 7/7 in 6.40 s, `sweep_browsers` 8/8 in 7.04 s,
`sweep_caches` 8/8 in 15.02 s and `sweep_safety` 8/8 in 15.29 s. AV's
integration log 2026-12-03T07-38-26 recorded `sweep_caches` in 11.75 s and
`sweep_safety` in 10.18 s on a quieter host. The runner's full run on the
final input is the duration receipt. Lanes recorded `agent_hooks_cursor`
`concurrency::settings_keep_large_integers_and_precise_decimals_in_both_scopes`
as a flake (failed in a full run, passed alone); its files are unchanged.

## Phase 3 closeout

Cycle `phase-3-closeout` closes the six Phase 3 rows that still had a HOST
item a test on this host can prove. It sets their `Status:` lines under
[Other Phase 3 rows](#other-phase-3-rows) from named passing tests; no item
is reworded, and the only added text is the SWP-025 scope statement.
Accepted baseline `3d883c7063ead41d7d8ece4cf650f329429ad9b3` (tree
`fbcfa6d5d2285dfba97454d171e7705094d123dd`). The integration task worked on
snapshot `e815e5d8a8a32697bd5fc3cf916ed45af487ade4` (tree
`9b38486bb8e5a8db4f6164f1a26d7fcca5b77c2c`), which merges the contract and
the three lane deliveries; its own edits are uncommitted on that snapshot,
and none of it is in the accepted baseline. File owners, frozen interfaces,
measured durations and the cited Docker documentation are in
[contract.md](../../.arc-verify/phase-3-closeout/contract.md). The three
lane reviews named no blocking finding. Independent QA (`qa.md` beside
contract.md) runs concurrently with this task and was not present in its
snapshot; a blocker it names reopens the affected row until the owning lane
repairs it.

| Row | Lane | Inventory | Before | After |
| --- | --- | --- | --- | --- |
| SWP-024 | A | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| NFR-021 | A | Requirements | Partial | Blocked (item 4 EXTERNAL) |
| SWP-025 | B | Requirements | Pending | Blocked (item 3 EXTERNAL) |
| AT-GUI-03 | C | Acceptance | Pending | Complete |
| NFR-008 | C | Requirements | Pending | Blocked (item 2 EXTERNAL) |
| G-06 | C | Catalogs | Pending | Blocked (item 2 EXTERNAL) |

Recounted primary totals (Complete/Partial/Pending/Blocked), from the rows
by `scripts/requirements/traceability.ts`:

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Phase 3's only Partial row is SAFE-006. Phase 3 still has open HOST items:
SAFE-006 item 4 and SWP-030 item 6, pending operator reclassification. Both
need a project candidate on a second mounted filesystem, which this host's
test user cannot provide. No phase is declared finished.

Phase 3 DoD claims (L3172) touched by this cycle, each backed by a named
test that fails if the claim breaks:
- No deletion without proven ownership: `sweep_container_artifacts`
  `cases::swp_025_item_2_*` (a same-named container created in the Job
  window is INFERRED and kept, so neither a name nor a time window is
  ownership); `sweep_owner_merge` `merge::swp_024_item_2_*` (a merged
  candidate waits for every owner); with the existing `sweep_worktrees`
  `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified` and
  `sweep_processes` `unowned_same_name_process_is_never_signalled`.
- No deletion of a main Worktree, a personal browser profile, an active
  session or a non-ARC container: `sweep_safety_suite`
  `nfr_008_g_06_safety_acceptances_together_delete_only_their_decoys`
  (AT-SWP-02, 03, 07 and 18 objects together, wrong-deletion count 0), the
  existing `sweep_worktrees`
  `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`,
  `sweep_browsers`
  `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`
  and `sweep_processes`
  `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`,
  `merge::swp_024_item_2_*` (the active Codex owner), and
  `cases::swp_025_item_2_*` (non-ARC containers get no `rm`).
- A reclaim plus `gc.*` audit rows for every delete:
  `merge::swp_024_item_2_*` (measured, VERIFIED, `gc.delete.started` and
  `gc.delete.completed`), `cases::swp_025_item_1_*` (labelled Estimated, one
  started/completed pair per delete) and the existing `sweep_safety`
  `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not`.

Integration changes. No lane assertion was weakened:
- Wiring (task-3 review follow-up): `arc-daemon/src/sweep/scan.rs`
  `read_inventory` now fills `InventoryEntry.origin` (`arc_created`) and
  `anonymous_volumes` for an ATTESTED container artifact through
  `arc_storage::container_artifacts::inventory_fields`, and lists fewer
  volumes per entry if a reply would exceed `MAX_RESULT_BYTES`.
  `cases::swp_025_item_1_*` now asserts the origin and both volume names,
  and `cases::swp_025_item_2_*` asserts that the INFERRED container
  carries neither.

Focused runs by this task on its snapshot (`cargo test -p` only; the runner
owns the workspace run): `sweep_container_artifacts` 3/3 in 10.90 s,
`sweep_owner_merge` 4/4 in 5.14 s, `sweep_safety_suite` 2/2 in 8.84 s,
`sweep_contract` 5/5, `registered_commands` `sweep_switch_refusal` 1/1,
`traffic_resilience` `at_trf_10` 1/1, `sweep_browsers` `at_swp_10` 1/1,
`arc-daemon` bin `sweep` 112/112, and `cargo clippy -p arc-daemon -p
arc-cli --all-targets -- -D warnings` clean. No live vendor session, real
Docker Engine, real browser or second filesystem was used, and the cycle
claims no customer or revenue effect.

## Phase 4 self-tuning and polish

Finite lists for the 20 selected Phase 4 rows and the §15.5 switch rows
`learning.enabled` and `traffic.adaptive`, opened at workspace HEAD
c95a0c88. Each list is derived only from the SRS lines it cites: the
requirement, its section (§11.1-§11.9, §9.11, §10.9, §15.5, §15.7) and its
acceptance tests (AT-POL-01 L2765, AT-POL-02 L2774, AT-POL-03 L2784,
AT-GUI-02 L3018). `HOST` means a production-path test on this macOS host
proves it: built `arcctl exec` or the installed hook, then the real daemon,
the registered desktop bridge commands, or the deterministic Bun files.
`EXTERNAL` is a real user-workload A/B experiment, an OS-raised pressure
event, another platform or human VoiceOver. Only the native memory pressure
and swap sample may be injected (`arc-pressure-daemon-fixture`,
`ARC_PRESSURE_CONTROL` and `ARC_SWAP_CONTROL`). The SRS pressure term
"High" is `MemoryPressure::Warning`. Thresholds, α, sample minimums and
rate limits are internal; a test sets them only through
`ARC_POLICY_TUNING_FILE`. The seam is frozen in
`.arc-verify/phase-4-self-tuning/contract.md`; the planned named tests are
`arc-cli --test policy_learning` (Lane A), `arc-cli --test policy_adaptive`
(Lane B), and `arc-cli --test meter_trends`, `arc-desktop --test
registered_commands` and the existing Bun files (Lane C).

**§11.6 Safety Envelope (L1221-L1231), each part a HOST item with a named
test that can fail:** (a) no learned value admits a memory-intensive job
under Critical pressure — POL-006 item 4, Lane A; (b) a learned window never
exceeds its L0 safe bound, never falls below 1 and changes by at most one
step per rate-limit interval — POL-005 items 4-5 and R-013 item 1, Lane B;
(c) low-confidence estimates never raise concurrency — POL-006 item 2 and
R-013 item 3, Lanes A and B; (d) a failure-rate or swap anomaly returns to
the static L0 policy with a recorded `fallback_reason` — POL-007 items 1-3,
Lane B, and AT-POL-02 item 1, Lane A; (e) no learned decision terminates a
running job — POL-006 item 5 and TRF-016 item 3, Lane A.

Status at the contract (wave 1): every row below was **Pending**, its
`Remaining:` naming every item. The integration task (wave 3) replaced each
row's `Remaining:` line with its outcome and the named passing tests per
item; a Blocked row names only its EXTERNAL items. Named binaries:
`arc-cli --test policy_learning` (Lane A), `arc-cli --test policy_adaptive`
(Lane B), `arc-policy --test learning_isolation` (task-2d), `arc-cli --test
meter_trends`, `arc-desktop --test registered_commands` and the Bun files
`dashboard.test.ts` and `meter.test.ts` (Lane C), and `arc-cli --test
policy_fair_turn` (integration, MTR-013, MET-028 and AT-POL-02). The SRS citations
L1155 (§11.1, running job), L1192 (§11.3, vendor signature) and L1205
(§11.4, P95 and uncertainty) correct the contract's offsets L1153, L1190 and
L1203; no item's meaning changed.

#### POL-002 — cost statistics and quantile model (§11.9 L1254; §11.4 L1194-L1205; AT-POL-01)

1. **HOST** — each completed job's measured CPU core-seconds, peak RSS and
   duration, from its existing job Meter readings, fold into its
   `WorkloadSignature` statistics as an EWMA (§11.4 L1198-L1201).
2. **HOST** — a bounded peak-RSS histogram gives the P95 tail estimate
   (L1205).
3. **HOST** — below the internal sample minimum an uncertainty penalty
   applies (L1205).
4. **HOST** — statistics key on the workload signature (job class,
   build-tool family, project key digest, OS/architecture), never on the
   vendor name or a raw path (§11.3 L1192).
5. **HOST** — the model is Rust plus SQLite aggregates; no LLM, GPU, Python
   ML service or model runtime, and no data leaves the host (§11.2 L1168,
   §11.1 L1157).

**Integration: Complete.** 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`) folds three completed Builds into one signature (sample count 1 to 3, EWMA CPU and duration read through `arcctl policy learning --json`); EWMA arithmetic: `arc-policy` `learning::cost_model::tests::the_ewma_follows_alpha_and_the_memory_estimate_is_the_p95_not_the_mean`. 2: same test, `p95_peak_rss_bytes` covers each measured peak and the reservation equals the P95; bound: `learning::cost_model::tests::the_histogram_stays_bounded_and_restarts_when_the_tuning_changes`. 3: same test, one sample gives confidence 0.5 and keeps the static reservation; the penalty value: `learning::cost_model::tests::a_low_confidence_estimate_is_penalized_and_never_replaces_the_static_reservation`. 4: same test asserts the key `BUILD|CARGO|<digest>|<os-arch>` with no path; `learning::signature::tests::commands_that_differ_only_in_vendor_or_raw_path_share_one_signature`. 5: `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime` and `learning_isolation::learning_modules_use_no_network_process_or_model_calls` (`arc-policy --test learning_isolation`).

#### POL-006 — predicted CPU/RAM cost model (§11.9 L1258; §11.4, §11.6)

1. **HOST** — at admission a confident learned estimate replaces the static
   per-class estimate; the memory reservation uses the P95, never the mean
   (L1205).
2. **HOST** — a low-confidence estimate never raises concurrency and keeps
   the static estimate (§11.6 L1230).
3. **HOST** — each learned value writes a policy decision audit row with
   before and after values, sample count, estimate, confidence and policy
   version (POL-004 L1256).
4. **HOST** — no learned value admits a memory-intensive job under Critical
   pressure (§11.6 L1226).
5. **HOST** — no learned decision terminates a running job (§11.1 L1155).

**Integration: Complete.** 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`), learning ON again: the confident estimate replaces the static Build reservation, memory equals the P95 and differs from the mean, and a Test runs beside it. 2: same test, one sample keeps the static reservation and a Test still waits on the CPU budget. `policy_fair_turn::a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence` (`a_trained_test_backfills_past_an_untrained_waiter`) evaluates each queued candidate under its own policy. An untrained Test of another project waits at its static window of 1 and later receives its static 1000 millicores and 1 GiB. A trained Test queued after it is backfilled under its own learned window of 2. 3: same test, three fold audit rows carry before and after reservations, sample count, confidence and `arc-l1-learning-v1`. 4: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `safety`), under Critical no confident learned Build is admitted. 5: same phase, every running job reaches its normal end, never signalled.

#### MET-028 — `policy.prediction.error` (§10.2 L1046)

1. **HOST** — every completed learned or static job records actual minus
   predicted cost in percent and in bytes.
2. **HOST** — the values are served through a typed read in `arcctl policy
   learning --json`.
3. **HOST** — an unknown prediction or measurement is `null`, never 0.

**Integration: Complete.** 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`, checked in `cost_model::verify`) asserts static and learned rows, actual minus predicted in bytes and percent; `arc-storage` `learning_stats::tests::prediction_errors_are_actual_minus_predicted_and_unknowns_stay_null`. 2: same test reads them from `arcctl policy learning --json`. `policy_fair_turn::a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence` checks that the typed read reports `basis=learned`, the original P95 and an actual measured peak above the prediction for a fair-turn grant. 3: the lane test checks that an unknown CPU prediction and its error are `null`, and that the OFF Build has no error row.

#### POL-010 — static policy when learning is OFF (§11.9 L1262; §11.7 L1238; §15.5 L2135)

1. **HOST** — with `learning.enabled` OFF no learned estimate, statistics
   row, prediction error or adaptive window is updated.
2. **HOST** — admission uses the last safe static (L0) policy.
3. **HOST** — turning learning ON resumes updates on the next completed job.

**Integration: Complete.** 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`), the Build completed while OFF adds no statistics row or prediction error and changes no estimate; `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, with `learning.enabled` OFF a sampled completed build writes no observation and creates or changes no window. 2: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`), the OFF Build is admitted with the static reservation and recorded `learning_disabled`. 3: same test, after ON the next completed job folds (three samples: B1, B2, B3).

#### AT-POL-03 — Learning OFF (L2784-L2790)

1. **HOST** — with Learn Local Workloads OFF, a new Build through built
   `arcctl exec` and the real daemon adds no statistics row and changes no
   estimate.
2. **HOST** — that Build is admitted under the static safe policy.

**Integration: Complete.** 1-2: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`) through built `arcctl exec -- cargo` and the real daemon, as POL-010 items 1-3.

#### TRF-016 — block new jobs when a running job is under-predicted (§9.11 L988; AT-POL-01, AT-POL-02)

1. **HOST** — when a running job's measured RSS exceeds its reservation, its
   active reservation is raised to the observed value and audited.
2. **HOST** — new memory-intensive jobs then wait on the existing memory
   budget.
3. **HOST** — the running job is never signalled (§11.1 L1155).

**Integration: Complete.** 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `safety`), the running Build's reservation is raised to its measured RSS and audited `reservation_raised`. 2: same phase, a new Lint waits on `memory_budget`. 3: same phase, the raised job runs to its normal end, never signalled.

#### AT-POL-02 — model under-prediction recovery (L2774-L2782)

1. **HOST** — after a learned estimate under-predicted a job's RAM and an
   injected Critical memory-pressure sample, a new Test job's admission
   returns to the conservative L0 policy with `fallback_reason`
   `under_prediction_critical` recorded.
2. **HOST** — jobs already running keep running; none is terminated by
   guess.
3. **EXTERNAL** — the same under an OS-raised Critical pressure event.

**Integration: Blocked.** 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `safety`), under-prediction plus an injected Critical sample records `fallback_l0` with `under_prediction_critical`, and a new Test of a confident signature is admitted with the static reservation and the recorded reason. 2: same phase, running jobs keep running. `policy_fair_turn::a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence` grows a Test window to 2 with adaptation ON, then triggers Critical fallback through a learned fair-turn Build. The first Test during fallback receives the static reservation. The second Test records `class_window`, `under_prediction_critical` and the effective window change from 2 to 1, then receives a static reservation after the first exits. The running Build exits normally after release and the trained signature's next Build receives the static reservation. Remaining: 3 (EXTERNAL).

#### POL-005 — dynamic window increase/decrease with hysteresis (§11.9 L1257; §11.6)

1. **HOST** — repeated overlapping runs of a signature that coincide with
   Warning ("High") or Critical pressure, swap growth or lower throughput
   shrink its class window by one step.
2. **HOST** — clean runs with sufficient confidence grow it by one step.
3. **HOST** — hysteresis: one outcome alone never changes the window.
4. **HOST** — at most one step per signature per rate-limit interval
   (§11.6 L1229).
5. **HOST** — the window stays within [1, L0 safe bound].
6. **HOST** — each change is audited with before and after values, learned
   evidence and policy version (POL-004).

**Integration: Complete.** 1: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, two overlapping Gradle-like builds under injected Warning with swap growth shrink the Build window by one step while the other build keeps running. The same test's Normal-pressure rounds (`policy_adaptive/signals.rs`, `CompletedTrials::assert_shrinks`) separate the other two triggers. Swap alone: two overlapping Test runs whose swap grows from 0 to 64 MiB shrink the Test window 2 to 1. Throughput alone: two overlapping Typecheck runs with flat swap, each slower than the measured serial duration, shrink the Typecheck window 2 to 1. Each shrink has a `window_shrunk` audit with pressure `normal`, confidence 1000 and no `fallback_reason`. 2: same test, two clean builds grow the Build window 1 to 2 once confidence reaches 1.0, audited, while one clean Lint (1 of 2 samples) does not grow. 3: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, one outcome never moves a window; `learning::adaptive::tests::hysteresis_confidence_and_bounds_gate_each_single_step`. 4: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, alternating outcomes cannot step again inside the interval. 5: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, ceiling: a confident rested run at the L0 bound keeps window 2, version 2, no new audit; floor: two stressed Lint outcomes at window 1 keep window 1, version 1, no audit. 6: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, `window_grown` and `window_shrunk` audits with window before and after, sample count, confidence and policy version.

#### POL-007 — policy regression guard (§11.9 L1259; §11.6 L1231; §11.7 L1240)

1. **HOST** — a candidate window whose recent failure rate regresses against
   the previous version is rejected and new admissions return to L0.
2. **HOST** — swap growth beyond the regression threshold does the same.
3. **HOST** — each return records its `fallback_reason`
   (`failure_rate_regression`, `swap_growth_regression`).

**Integration: Complete.** 1: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, a grown Lint candidate whose failure rate regresses returns to the static window with `failure_rate_regression`. 2: same test, a grown Gradle Build candidate with 600 MiB swap growth returns with `swap_growth_regression`. 3: same test, both returns are audited and the next admission records the fallback and its reason. The return to L0 is immediate (§11.7 L1240) and is not rate-limited. 1-2, static grants: in the same test, `guard::assert_static_window_grants_after_anomalies` runs with `CHECK_FULL_L0_GRANTS = true` (`policy_adaptive/rate.rs`). Each signature has a confident learned model with a P95 below static and a prior learned window of 2. After either regression, a Lint holder and contender are admitted `fallback_l0` at 1000 millicores and 1 GiB, and a Build holder and contender at 2000 millicores and 2 GiB. The permit values are read before any TRF-016 raise. Each contender first waits on `class_window` without a permit, with the fallback evidence (window 2 to 1). `arc-storage` `learning::admission::tests::a_window_regression_restores_the_static_reservation_and_window` and `critical_underprediction_takes_precedence_over_a_window_regression` cover the composition.

#### AT-POL-01 — Gradle parallelism learning (L2765-L2772)

1. **HOST** — two concurrent Gradle-like stub builds of one project,
   repeatedly overlapping with injected Warning or Critical samples and swap
   growth, reduce the next Gradle build's admission window within the safe
   range.
2. **HOST** — the learned evidence (window before and after, sample count,
   confidence, reason) is in the policy decision audit.
3. **EXTERNAL** — real Gradle builds of a real user project causing real swap
   and throughput loss.

**Integration: Blocked.** 1: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`: build `a` carries one Warning sample with swap growth, `b` overlaps it under Warning and receives the repeated Warning samples, the window shrinks one step and the next build's admission waits on it. 2: same test, the `window_shrunk` audit and the waiting decision carry window before and after, sample count, confidence and reason. Remaining: 3 (EXTERNAL).

#### TRF-011 — dynamic window by available memory and pressure (§9.11 L983; AT-POL-01, AT-POL-02)

1. **HOST** — injected Warning or Critical samples and swap growth during
   overlapping runs shrink the next admission's window (Lane B path).
2. **HOST** — `traffic.adaptive` OFF keeps the static windows and
   `learning.enabled` OFF freezes adaptation.
3. **HOST** — a fresh Critical sample holds new supported roots and recovery
   resumes them (existing GV-N06 evidence).
4. **EXTERNAL** — real OS memory-pressure transitions.

**Integration: Blocked.** 1: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`. 2: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, `traffic.adaptive` OFF keeps the static Test window (1) although the learned one is 2 and adds no observation; `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, `learning.enabled` OFF freezes every window row. 3: `arc-desktop --test memory_pressure` `native_launch_races::reserved_before_critical_is_held_without_target_execution_then_runs_once_after_recovery`; `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `safety`), under Critical no job is admitted. Remaining: 4 (EXTERNAL).

#### R-013 — learned policy instability (§25 L3394)

1. **HOST** — under alternating samples the window changes by at most one
   step per rate-limit interval.
2. **HOST** — hysteresis: a single outcome never moves the window.
3. **HOST** — confidence bound: low confidence never grows the window.
4. **HOST** — safe fallback: a regression returns to L0 with
   `fallback_reason`.

**Integration: Complete.** 1: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, the injected samples alternate Normal, Warning, Normal for one Test signature. Clean Normal runs grow its window 1 to 2 (one step). The two overlapping Warning runs then reach the hysteresis (`shrink`, 2) inside the interval and the window stays 2. The recovered Normal Test turns the pending direction to `grow`, 1, and the window still stays 2. The signature has exactly one `window_grown` audit throughout. 2: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`; `learning::adaptive::tests::hysteresis_confidence_and_bounds_gate_each_single_step`. 3: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, the one-sample Lint does not grow. 4: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, both regressions return to L0 with `fallback_reason`.

#### AT-GUI-02 — Switch-only (L3018-L3025; §15.5 L2122-L2158; §15.7 L2178-L2186)

1. **HOST** — the desktop Settings view shows every §15.5 key the daemon
   implements, grouped Build/Test/Traffic, Learning and GC, as switches only.
2. **HOST** — each switch changes through the registered bridge commands and
   commits only after the daemon's acknowledgement; a refusal restores the
   previous value (§15.7 L2184).
3. **HOST** — no CPU%, TTL, concurrent-job, window or GB input exists in the
   UI.
4. **HOST** — keys the daemon does not implement are not shown as working
   controls, and the locked safety policies are shown as locked text
   (L2157).
5. **HOST** — a Settings switch round trip through the registered bridge
   commands against a real daemon.

**Integration: Complete.** 1 and 3-4: `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)", "groups every implemented key as a switch in Build/Test/Traffic, Learning, GC order and nothing numeric exists in the UI" (no number, range, spinbutton or slider; unimplemented keys as "Not available in this version" text; the five locked policies as "Always on (locked)" text). 2: same describe, "Learning OFF is shown only after the acknowledgement, is busy while pending and pauses adaptive windows" and "a refused acknowledgement restores the confirmed value and announces the cause"; "Auto Sweep ON before the first-run acknowledgement sends nothing". 5: `arc-desktop --test` `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands` (defaults, commit, conflict and `REVISION_EXHAUSTED` refusal with the `policy.changed` count).

#### MTR-013 — policy decision and measurement rationale in the UI (§10.9 L1127; Phase 4 L3180)

1. **HOST** — the selected-job panel shows the recorded decision reason with
   its measured evidence: learned estimate, window and its reason,
   `fallback_reason` and pressure.
2. **HOST** — the Traffic panel shows the same reasons.
3. **HOST** — the reasons are read through the existing decision-history
   read, extended only by the frozen reason variants, via a registered
   bridge command against a real daemon.
4. **HOST** — an unknown value is shown as unknown, never 0.

**Integration: Complete.** 1-2: `dashboard.test.ts` "policy decision explanation (MTR-013)", "a learned decision leads with its sentence and shows labelled evidence, unknown never 0" and "a fallback decision names the safe defaults, its reason and the pressure, never Unknown" on the selected-job memory panel and the Traffic admission panel; "every learning and fallback reason has its own sentence"; "a fair-turn grant leads with its fairness sentence and shows its learned reservation, or says none was recorded" on both panels. The fair-turn grant's recorded evidence: `arc-cli --test policy_fair_turn` `a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence`, through built `arcctl exec -- cargo` and the real daemon, admits a confident learned Build on a project fair turn and asserts its `project_fair_turn` row, its launch-time re-record and its `arcctl job diagnostics --json` decision-history entry each carry the learned evidence (signature, sample count, P95, reservation before and after, pressure); `arc-storage` `jobs::traffic::tests::project_key::a_fair_turn_grant_keeps_its_learned_evidence_when_recorded_again`. 3: `arc-desktop --test` `registered_commands::phase4_settings::phase4_meter_trend_and_decision_history_through_registered_commands`. 4: the first two tests above. A window regression grant records `fallback_l0` with the window's `fallback_reason`, its before and after values and the rejected learned estimate (`arc-storage` `learning::admission::tests::a_window_regression_restores_the_static_reservation_and_window`). A CPU or memory budget wait under a learned reservation keeps that estimate's evidence (`learning::admission::tests::a_budget_wait_under_a_learned_reservation_keeps_its_evidence`). A recorded fallback window change is shown with its default window and cause, and a learned window change without an invented cause (`dashboard.test.ts` "a recorded class wait in fallback shows the default window and its cause" and "a learned estimate reports a recorded window change without inventing a cause").

#### MTR-011 — Hour/Day/Week/Month graphs (§10.9 L1125; Phase 4 L3180)

1. **HOST** — a typed trend read returns Hour, Day, Week and Month buckets
   from the existing rollups, served by the daemon and `arcctl meter trend
   --json`.
2. **HOST** — the same read through a registered bridge command.
3. **HOST** — the Meter view draws it as a chart for the four ranges.

**Integration: Complete.** 1: `arc-cli --test meter_trends` `mtr_011_arcctl_trend_reads_seeded_rollups_for_every_range_with_null_gaps` (edge, outside and other-granularity rows; exact buckets; null gaps), `mtr_011_arcctl_trend_aggregates_recent_samples_for_every_range` (recent Meter samples not yet rolled up) and `mtr_011_arcctl_trend_combines_rolled_and_raw_buckets`. 2: `arc-desktop --test` `registered_commands::phase4_settings::phase4_meter_trend_and_decision_history_through_registered_commands` and `registered_commands::phase4_live_trend::phase4_meter_trend_shows_live_samples_through_registered_command`, which reads live Hour and Day buckets from normal daemon sampling. 3: `meter.test.ts` "Meter Hour/Day/Week/Month trend (MTR-011)": "each range reads its window and draws its buckets; gaps are no data, never zero" and "a failed trend read is announced and never drawn as zero".

#### DEC-014 — Self-Tuning without an LLM (§0 L98)

1. **HOST** — online measurement and statistics (POL-002, Lane A).
2. **HOST** — constrained policy learning: adaptive windows inside the safe
   bounds (POL-005, Lane B).
3. **HOST** — no LLM call or model runtime in the learning path.

**Integration: Complete.** 1: POL-002 items 1-4 (`policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`)). 2: POL-005 items 1-6 (`policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`). 3: `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime` and `learning_isolation::learning_modules_use_no_network_process_or_model_calls` (`arc-policy --test learning_isolation`).

#### ADR-010 — online learning with rules and statistics, no LLM call (§4.4 L322)

1. **HOST** — learning is EWMA/P95 statistics and window rules in Rust over
   SQLite (Lanes A and B).
2. **HOST** — no LLM call and no learning data leaves the host.

**Integration: Complete.** 1: POL-002 and POL-005 tests above. 2: `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime` and `learning_isolation::learning_modules_use_no_network_process_or_model_calls` (`arc-policy --test learning_isolation`).

#### ADR-004 — switch-only policy UI, thresholds decided by Self-Tuning (§4.4 L316)

1. **HOST** — the policy UI is switch-only (AT-GUI-02, Lane C).
2. **HOST** — thresholds, α, sample minimums and rate limits are internal,
   never UI or CLI inputs (Lane B tuning through the explicit file only).
3. **HOST** — windows are decided by self-tuning within the safe bounds
   (POL-005, Lane B).

**Integration: Complete.** 1: AT-GUI-02 items 1-5. 2: `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)" (no numeric input) and the tuning reaches tests only through `ARC_POLICY_TUNING_FILE` (`policy_daemon.rs` `with_tuning`); no CLI flag sets it. 3: POL-005 item 5 (`policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, ceiling and floor).

#### DEC-020 — switch-only settings (§0 L104)

1. **HOST** — no TTL, core-count or GB threshold input in the UI
   (AT-GUI-02 item 3, Lane C).
2. **HOST** — no YAML editing is needed: policies change by switches and
   thresholds stay internal (Lane C with Lane B).

**Integration: Complete.** 1: AT-GUI-02 item 3 (`dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)"). 2: policies change through switches only (AT-GUI-02 items 2 and 5) and thresholds stay internal (ADR-004 item 2).

#### G-09 — easy UX: no policy value input besides switches (§1.2 L145; L3373)

1. **HOST** — AT-GUI-02 items 1-5 (Lane C).
2. **HOST** — the existing AT-GUI-01, AT-GUI-03 and AT-GUI-04 named tests.
3. **EXTERNAL** — AT-GUI-01 on Windows (tray), another platform.

**Integration: Blocked.** 1: AT-GUI-02 items 1-5. 2: the existing AT-GUI-01, AT-GUI-03 and AT-GUI-04 named tests (traceability rows AT-GUI-01, AT-GUI-03, AT-GUI-04). Remaining: 3 (EXTERNAL).

#### `learning.enabled` — Learn Local Workloads (§15.5 L2135)

1. **HOST** — default ON at revision 0 on the existing policy switch route.
2. **HOST** — compare-and-set with exactly one `policy.changed` row per
   change.
3. **HOST** — OFF stops online cost-model updates (POL-010).
4. **HOST** — a switch in the Settings Learning group with §15.7
   acknowledgement and rollback.

**Integration: Complete.** 1-2: `arc-storage` `learning::tests::learning_keys_default_on_and_round_trip_with_one_policy_changed_row_per_change`; `policy_learning::seam_learning_switch_round_trips_and_the_learning_read_answers` through built `arcctl`; `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`. 3: POL-010 items 1 and 3. 4: `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)" acknowledgement and refusal tests.

#### `traffic.adaptive` — Adaptive Execution Windows (§15.5 L2132)

1. **HOST** — default ON at revision 0 on the existing policy switch route.
2. **HOST** — compare-and-set with exactly one `policy.changed` row per
   change.
3. **HOST** — OFF keeps the static windows (no dynamic concurrency).
4. **HOST** — a switch in the Settings Traffic group with §15.7
   acknowledgement and rollback.

**Integration: Complete.** 1-2: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0` (default ON at revision 0, one `policy.changed` row per change); `learning::tests::learning_keys_default_on_and_round_trip_with_one_policy_changed_row_per_change`; `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`. 3: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, OFF keeps the static Test window and adds no observation. 4: `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)" (Traffic group switch, shared acknowledgement and rollback path).

## Other Phase 4 rows

Written by the Phase 4 self-tuning integration task (wave 3) for every
Phase 4 row the selection above does not cover, and for the §15.5 switch
rows `traffic.start_rate_control`, `traffic.foreground_priority`,
`notifications.critical_pressure` and `diagnostics.local`. Each list is
derived only from the SRS lines it cites, with the same `HOST`/`EXTERNAL`
meaning as above. A status is set only from existing named passing tests;
every other item stays open under `Remaining:`.

Cycle `phase-4-learning-foreground` (seam:
[contract.md](../../.arc-verify/phase-4-learning-foreground/contract.md))
adds the evidence for TRF-010, TRF-022, MTR-016, MTR-017, POL-008,
POL-009, POL-011, POL-012, POL-013 and POL-014 and for the switch rows
`traffic.foreground_priority` and `traffic.start_rate_control`. No item is
reworded. Its named tests are `policy_foreground::…` (`arc-cli --test
policy_foreground`), `policy_exploration::…` (`arc-cli --test
policy_exploration`), `meter_learning_effect::…` (`arc-cli --test
meter_learning_effect`) and `phase4_learning_effect::…` (`arc-desktop
--test registered_commands`). Each runs built `arcctl` (`exec`, the
installed hook route, `switch`, `policy rollback`, `meter`) or the
registered bridge commands against a real daemon; only the native pressure
and swap sample is injected. The MTR-017, MTR-016 and POL-013 tests
(`meter_learning_effect::…`, `phase4_learning_effect::…`) read seeded
recorded rows: the completed jobs, Meter reports, admission decisions,
pressure audits and observations are inserted by the test into the
daemon's database, and the read, the arithmetic, the `arcctl` JSON and the
bridge command are production code; no job in those tests is run through
`arcctl exec`. The §11.6 Safety Envelope evidence of each new
learned decision is listed under POL-008 (foreground preference), POL-011
(bandit exploration), POL-012 (rolled-back version), POL-009 (rebuild-cost
ordering) and POL-014 (host-profile scaling).

Cycle `phase-4-traffic-polish` (seam:
[contract.md](../../.arc-verify/phase-4-traffic-polish/contract.md))
adds the evidence for TRF-020, TRF-021, TRF-012, TRF-017, NFR-020,
NFR-019 and NFR-027 and for the switch row
`notifications.critical_pressure`. No item is reworded. Its Rust tests run
built `arcctl` (`exec`, `switch`, `meter pressure-alerts`) or the
registered bridge commands against a real daemon: `job_identity::…`
(`arc-cli --test job_identity`, a fixture git repository and an offline
fixture test runner), `admission_resources::…` and `pressure_alerts::…`
(`arc-cli`, the pressure fixture daemon whose only injected inputs are the
native memory and disk I/O samples), `stalled_subscriber::…` (`arc-daemon
--test bounded`) and `phase4_pressure_alerts::…` (`arc-desktop --test
registered_commands`). Every job, permit, decision and audit row in them is
production code. The Bun tests are in existing files. No new admission rule
signals a running job, adds a permit or a start, or lets an unverifiable
claim block a job: each hold, coalesce and supersede test counts permits
and starts, and the TRF-017 negatives show unrecognized flags and a
Build's exported URL claim nothing.

Cycle `phase-4-closeout` (seam:
[contract.md](../../.arc-verify/phase-4-closeout/contract.md)) adds the
evidence for MET-029, G-04, NFR-011, R-015 and NFR-006 and for the switch
row `diagnostics.local`. No item is reworded. Its `arc-cli` and
registered-command tests run built `arcctl` (`bench responsiveness`,
`metrics responsiveness`, `exec`, `switch`, `plugins update`) or the
registered bridge commands against a real daemon; its two desktop window
tests use no daemon: `bench_responsiveness::…` (`arc-cli --test
bench_responsiveness`, an offline fixture workload that burns a fixed
amount of CPU), `diagnostics_local::…` (`arc-cli --test
diagnostics_local`), `phase4_sample_delay::…` (`arc-desktop --test
registered_commands`), `lifecycle_support::window::…` (`arc-desktop --test
lifecycle`, the real `TauriShell` over Tauri's mock runtime) and
`tray_resources::measure::…` (`arc-desktop --test tray_resources`, the
built production `arc-desktop` binary launched tray-only with a cleared
environment, a temporary HOME and an explicit socket path). Its Bun tests
are in existing files. Every number below is measured on a runner or task
fixture and is reported as measured: no test asserts that ARC ON is faster
or better, and no test bounds a latency or memory value. The cycle claims
no performance, customer or revenue effect.

#### TRF-010 — user foreground work first (§9.11 L982; Phase 4 L3178)

1. **HOST** — a verified foreground job of the user's terminal is admitted
   before queued agent background jobs, and an unverified signal never jumps
   the queue: `project_fairness::phase1_fairness::trf_013_item_3_verified_foreground`,
   `project_fairness::phase1_fairness::trf_013_unknown_signal_barrier_before_foreground_other_project_turn`.
2. **HOST** — the preference follows the `traffic.foreground_priority`
   switch (§15.5 L2133):
   `policy_foreground::priority::foreground_priority_off_gives_the_foreground_job_its_fair_turn_and_on_restores_the_preference`
   (OFF: the verified foreground Build takes its fair turn behind the queued
   agent background Build from the installed hook route; ON again: it is
   admitted first with `foreground_preference`) and
   `policy_foreground::priority::an_unverified_signal_never_jumps_the_queue_with_the_switch_on_or_off`.
3. **EXTERNAL** — the responsiveness of a real interactive user workload.

Blocked. Remaining: 3 (EXTERNAL).

#### TRF-012 — new jobs wait under disk I/O pressure (§9.11 L984)

1. **HOST** — new jobs wait while measured disk I/O pressure is high:
   `admission_resources::trf012_new_build_and_test_wait_under_high_disk_io_and_resume_when_it_drops`
   (a new Test and Build wait QUEUED with `wait/disk_io_pressure`, no
   permit and no start, while the running Build exits 0 unsignalled; once
   the rate drops each is granted and started once) and
   `admission_resources::trf012_trf017_a_held_job_never_stalls_unrelated_jobs_queued_behind_it`
   (a Lint queued behind the held Build runs); the native reader:
   `arc-platform`
   `macos::disk_io::tests::iokit_disk_io_counters_are_monotonic_across_two_reads_on_this_host`.
   Only the disk I/O rate is injected; the sampler, classifier, hold and
   grant are production code.
2. **EXTERNAL** — disk I/O pressure raised by a real workload on the OS.

Blocked. Remaining: 2 (EXTERNAL).

#### TRF-014 — start-rate limit and burst handling (§9.11 L986; §9.4 L862)

1. **HOST** — a start beyond the class's tokens waits QUEUED with the
   `start_rate` reason and is granted once when its token is due, with one
   permit and one start:
   `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit`.
2. **HOST** — a configured burst starts at once and the next start waits for
   the refill: the same test (Build burst 1), `long_lease`
   `trf_019_watch_beyond_the_burst_is_queued_then_granted_and_a_cancelled_start_never_runs`
   (WATCH burst 1); the refill arithmetic for burst 2: `arc-traffic`
   `start_rate::tests::the_bucket_holds_after_its_burst_and_refills_at_its_rate`.
3. **HOST** — the unconfigured daemon reports a bounded default rate and
   burst for every class: the `dec_013` test above.

Complete.

#### TRF-017 — port, test-database and emulator collisions (§9.11 L989)

1. **HOST** — two jobs that would bind the same local port are detected
   before the second starts:
   `admission_resources::trf017_port_database_and_simulator_collisions_wait_redacted_and_are_granted_once_on_release`
   (`wait/resource_conflict`, one `job.queued` audit row naming the kind
   and the redacted key, granted and started once on release, one permit
   per job),
   `admission_resources::trf017_distinct_claims_run_concurrently_and_non_port_flags_or_build_urls_never_wait`
   (`go test -p`, `cargo test -p`, a Build with `DATABASE_URL` exported
   and a Lint claim nothing; a distinct port runs concurrently) and
   `admission_resources::trf012_trf017_a_held_job_never_stalls_unrelated_jobs_queued_behind_it`
   (a Lint and a claimless Test queued behind the held Test run); the
   extractor: `arc-detector`
   `claims::tests::ports_come_from_long_flags_the_short_flag_allowlist_and_port_for_tests`.
2. **HOST** — two jobs that would share one test database are detected:
   the same collision test (a credentialed URL; a byte scan of the
   database, WAL and every `arcctl` output finds no credential) and
   `arc-detector`
   `claims::tests::database_urls_normalize_without_credentials_queries_or_fragments`
   (a password holding `/`, `?` or `#` yields no key and no claim).
3. **HOST** — two jobs that would share one emulator or simulator are
   detected: the same collision test (`xcodebuild -destination id=`) and
   `arc-detector`
   `claims::tests::devices_come_from_destinations_simctl_adb_flutter_emulator_and_android_serial`.

Complete.

#### TRF-020 — safe coalescing of identical jobs (§9.11 L992)

1. **HOST** — an identical queued job is coalesced with the running one only
   when that is proven safe, and its result is delivered to both callers:
   `job_identity::joiner_replays_the_twins_stdout_stderr_and_exit_status`,
   `job_identity::joiner_starts_no_child_takes_no_permit_and_adds_no_learning_sample`,
   `job_identity::joiner_falls_back_once_when_the_source_tree_changed`,
   `job_identity::joiner_falls_back_once_when_the_twins_spool_overflowed`,
   `job_identity::a_stdin_pipe_job_is_never_coalesced`,
   `job_identity::a_tree_changed_fallback_never_supersedes_a_check_queued_for_the_current_tree`
   and `job_identity::an_interrupted_joiner_releases_its_link_and_the_twins_spool`.

Complete.

#### TRF-021 — cancel waiting checks invalidated by a code change (§9.11 L993)

1. **HOST** — a queued verification whose inputs a later code change
   invalidated is cancelled before it starts:
   `job_identity::a_queued_check_is_superseded_by_a_newer_source_tree`
   (exit 75 with the `SUPERSEDED` notice naming the newer job, no start,
   `cancel/superseded`), `job_identity::a_running_check_is_never_superseded`
   and `job_identity::a_queued_build_job_is_never_superseded`.

Complete.

#### TRF-022 — backfill by expected completion time (§9.11 L994)

1. **HOST** — a short job is backfilled ahead of a waiting job only when its
   expected completion time fits before that job's start. The existing
   TRF-013 item 5 backfill is size-based and does not prove this:
   `policy_foreground::backfill::a_short_job_is_backfilled_only_when_its_expected_completion_fits_before_the_waiting_start`.
   After the unchanged size-based backfill passes the waiting Build twice,
   at its aged turn a Lint whose confident learned P95 ends before the
   Build's earliest start (the running Test's expected completion) is
   admitted with `expected_time_backfill`, `estimate_basis` `learned` and
   both times. A Lint with no learned sample uses the static 1 h class
   estimate, which fits before that start, yet waits with
   `estimate_basis` `static` and both times recorded: a static estimate
   never passes the aged waiter, because passing it is a learned decision
   and low confidence never raises concurrency (§11.6). The fit rule is
   held on its own: once the Test ends, the Build's earliest start becomes
   the learned Typecheck's start plus its P95, and a Lint whose confident
   learned P95 (`estimate_basis` `learned`, confidence 500 permille, one
   sample) ends after it waits, with `expected_completion_at_ms` after
   `waiting_start_at_ms` and no permit while the Build is queued. Removing
   the fit rule fails that learned wait; removing the basis rule fails the
   static wait. Training is ordered by test-controlled barriers, never by
   host speed. Rules: `arc-policy`
   `learning::backfill::tests::the_learned_p95_is_used_only_when_confident_and_otherwise_the_static_estimate`
   and `learning::backfill::tests::the_earliest_start_follows_the_running_jobs_expected_completions`;
   display: `dashboard.test.ts` "an expected-time backfill shows its
   expected finish and the waiting job's start as two labelled lines,
   distinct from size-based backfill".

Complete.

#### MTR-016 — model-based savings estimate (§10.9 L1130)

1. **HOST** — a savings estimate derived from the learned model is served
   and shown with its basis:
   `meter_learning_effect::pol_013_mtr_016_arcctl_learning_effect_splits_at_the_activation_and_labels_the_estimate`
   (`arcctl meter learning-effect --json`: static L0 versus learned
   reservations of the recorded admit decisions, label `Estimated`, sample
   count, confidence, policy version and inputs);
   `phase4_learning_effect::phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate`
   (registered `meter_learning_effect` bridge command, real daemon);
   `arc-storage` `learning::estimate::tests::mtr_016_estimate_compares_static_l0_with_learned_reservations_and_serves_its_basis`
   and `learning::estimate::tests::mtr_016_estimate_without_its_basis_is_unavailable_with_a_reason`;
   `meter.test.ts` "the Meter view shows jobs per core-hour, the Estimated
   subsection apart from the measured Performance line, and the
   before/after table" and "null core-hours, an estimate without a basis
   and an unrecorded split are No data or Unavailable, never 0";
   `contracts.test.ts` "the estimate is always labelled Estimated and never
   validates as a measured SavingsReport".
2. **EXTERNAL** — the estimate checked against a real ON/OFF workload.

Blocked. Remaining: 2 (EXTERNAL).

#### MTR-017 — completed jobs per CPU core-hour (§10.9 L1131)

1. **HOST** — completed jobs per CPU core-hour are computed from the Meter
   and served through a typed read:
   `meter_learning_effect::mtr_017_arcctl_core_hours_json_is_exact_on_seeded_completions_and_null_without_core_hours`
   (`arcctl meter core-hours --json`: 5 completed, 3 measured, 2.0
   core-hours, 1.5 jobs per core-hour exactly; zero CPU and an empty window
   are null, never infinity);
   `phase4_learning_effect::phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate`
   (registered `meter_jobs_per_core_hour` bridge command);
   `arc-storage` `meter_core_hours::tests::mtr_017_counts_completed_jobs_and_divides_by_measured_core_hours_exactly`,
   `meter_core_hours::tests::mtr_017_zero_or_unknown_core_hours_is_no_data`
   and `meter_core_hours::tests::mtr_017_refuses_a_window_outside_the_trend_contract`;
   `contracts.test.ts` "jobs per core-hour is exact, and zero or unknown
   core-hours is null, never Infinity or 0".

Complete.

#### POL-008 — learned foreground priority (§11.9 L1260)

1. **HOST** — the foreground preference is adjusted from recorded
   observations inside the safety envelope:
   `policy_foreground::headroom::the_foreground_headroom_grows_one_step_per_interval_and_never_on_low_confidence`
   and
   `policy_foreground::headroom::the_kept_headroom_serves_foreground_work_inside_its_bound_falls_back_on_a_wait_regression_and_freezes_with_learning_off`
   (verified foreground `arcctl exec` jobs in a real terminal; the headroom
   kept for verified foreground work moves from recorded foreground waits
   and running-job pressure, each change one `foreground_headroom_raised`
   or `fallback_l0` row with before/after, sample count, confidence, wait
   and policy version). Lowering without pressure: `arc-policy`
   `learning::foreground::tests::one_step_per_interval_inside_the_bound_and_lower_without_pressure`.

   §11.6 Safety Envelope for the foreground preference:
   - no learned admit under Critical: the kept-headroom test (under
     Critical a verified foreground job is held with no permit) and
     `learning::foreground::tests::kept_headroom_never_admits_more_and_still_validates`;
   - inside its bound, one step per interval: both headroom tests (one
     100-permille step, none again inside the interval; clamped at the
     200-permille bound with exactly one audit row) and
     `learning::foreground::tests::one_step_per_interval_inside_the_bound_and_lower_without_pressure`;
   - low confidence never raises concurrency: the first headroom test
     (confidence 500: headroom 0, no audit) and
     `learning::foreground::tests::low_confidence_never_changes_the_headroom_in_either_direction`;
   - anomaly to static L0 with `fallback_reason`: the kept-headroom test
     (`fallback_l0`, `foreground_wait_regression`, headroom 200 → 0) and
     `learning::foreground::tests::a_grown_foreground_wait_after_a_step_returns_to_l0_with_its_reason`;
   - `learning.enabled` OFF freezes updates: the kept-headroom test (a
     Normal sample and a foreground wait leave the stored state and the
     audit count unchanged);
   - no learned decision terminates a running job: both headroom tests
     (the holder stays ACTIVE or RUNNING under every change and under
     Critical).

Complete.

#### POL-009 — GC reuse-cost prediction (§11.9 L1261)

1. **HOST** — the predicted cost of rebuilding a cleanup candidate is learned
   and orders cleanup:
   `policy_exploration::rebuild::pol_009_learned_rebuild_cost_orders_disk_pressure_cleanup_and_never_admits_an_unsafe_candidate`
   (producers are tracked `arcctl exec -- cargo` builds whose cost the real
   sweep daemon measures; under Disk Pressure the cheaper-to-rebuild
   `target` is removed first and the costly test cache later, each learned
   cost one audited `rebuild_cost_ordered` sample); `arc-daemon`
   `sweep::cache::rank::tests::pressure_orders_by_rebuild_cost_then_use_and_otherwise_by_creation`
   and `sweep::cache::rank::tests::rebuild_cost_follows_the_l1556_sequence`.

   §11.6 Safety Envelope for rebuild-cost ordering (it orders removal of
   already-eligible candidates and changes no window or admission):
   - no learned admit under Critical, and no unsafe candidate made eligible:
     the POL-009 test (an unowned cache stays ineligible and keeps every
     byte; ordering admits and signals no job);
   - window bound and rate: not applicable, no window is changed; the
     static SWP-023 tier is the bound;
   - low confidence: `arc-policy`
     `learning::rebuild_cost::tests::low_confidence_keeps_the_static_tier_and_nominal_costs_keep_the_static_order`;
   - anomaly to static with `fallback_reason`: the POL-009 test (a cache
     whose producer failed returns to its static tier) and
     `learning::rebuild_cost::tests::samples_fold_into_a_running_mean_and_a_failed_producer_is_an_anomaly`;
   - `learning.enabled` OFF: the POL-009 test (static order, nothing
     learned);
   - no termination: the POL-009 test.

Complete.

#### POL-011 — constrained bandit (§11.9 L1263; §11.7 L1238)

1. **HOST** — an L3 bandit explores only inside the declared safe region:
   `policy_exploration::bandit::pol_011_explores_one_seeded_step_inside_the_safe_region_until_the_pol_012_budget_is_spent`
   (built `arcctl exec`; one step from the learned window inside
   `[1, L0]` under Normal pressure with confidence above the internal
   threshold, chosen by the seeded SplitMix64 generator whose stored state
   replays; each exploration one audited `exploration` row);
   `arc-policy` `learning::explore::tests::splitmix64_matches_the_reference_sequence_and_the_state_round_trips`,
   `learning::explore::tests::alternatives_are_one_step_inside_the_l0_bound`,
   `learning::explore::tests::exploration_stays_in_the_safe_region_and_is_seeded`
   and `learning::explore::tests::exploration_waits_a_full_interval_after_a_window_change_or_an_exploration`;
   `arc-storage` `learning::admission::tests::explored_and_rebased_windows_name_their_reason_and_stay_bounded`.

   §11.6 Safety Envelope for bandit exploration, all in the POL-011 test:
   - no learned admit under Critical: the queued job waits on memory
     pressure and is never explored; Warning refuses and is audited;
   - inside `[1, L0]`, one step per interval: every explored window is one
     step inside the L0 bound; under a 600 s interval the job after
     `window_grown` and the second job of a rested Build signature are not
     explored (schema 0019 also refuses `chosen > l0_bound`);
   - low confidence never raises concurrency: a signature with no confident
     sample explores nothing; on another host profile exploration is
     refused as low confidence
     (`policy_exploration::rollback::pol_012_rollback_restores_the_previous_learned_version_and_pol_014_rescales_it_on_a_smaller_host`);
   - anomaly to static L0 with `fallback_reason`: the running job's
     failure-rate regression returns the window to L0 and the held job is
     admitted at L0 with no exploration;
   - `learning.enabled` OFF: nothing is explored, recorded or versioned;
   - no termination: every job exits released.

Complete.

#### POL-012 — exploration budget and policy version rollback (§11.9 L1264)

1. **HOST** — exploration is bounded by a budget:
   `policy_exploration::bandit::pol_011_explores_one_seeded_step_inside_the_safe_region_until_the_pol_012_budget_is_spent`
   (budget 2 → 1 → 0; the next eligible admission is refused and audited
   as `budget_exhausted`).
2. **HOST** — a policy version can be rolled back to the previous version.
   POL-007 returns to the static L0 policy, not to a previous learned
   version:
   `policy_exploration::rollback::pol_012_rollback_restores_the_previous_learned_version_and_pol_014_rescales_it_on_a_smaller_host`
   (`arcctl policy rollback`: a stale expected version is refused with
   nothing changed; the current Lint version 4 rolls back to version 2,
   window 2, not L0's 1, with exactly one `policy_rolled_back` row) and
   `policy_exploration::rollback::pol_012_rollback_against_an_older_daemon_reports_unsupported_and_changes_nothing`;
   `arc-storage` `learning::versions::tests::each_learned_step_is_a_version_and_rollback_is_a_compare_and_set_to_the_parent`;
   `arc-ipc` `learning::rollback::tests::rollback_is_a_compare_and_set_and_replies_must_match_the_request`.

   §11.6 Safety Envelope for a rolled-back version:
   - no learned admit under Critical: the rollback test's host-profile
     phase (a new job waits on memory pressure under Critical with the
     rolled-back and the rescaled window alike);
   - inside `[1, L0]`, one step per interval: the rollback test (one step
     back inside the bound; a rollback inside a 600 s interval switches
     versions by compare-and-set with `window_after` equal to
     `window_before`),
     `learning::versions::tests::a_rollback_inside_the_rate_limit_interval_switches_versions_but_keeps_the_window`
     and `arc-policy`
     `learning::adaptive::tests::a_rollback_restores_one_step_within_the_bound_and_never_rises_on_low_confidence`;
   - low confidence never raises concurrency, and no rollback out of an
     anomaly:
     `learning::versions::tests::a_rollback_never_raises_concurrency_on_low_confidence_or_out_of_an_anomaly`;
   - anomaly to static L0 with `fallback_reason`: the same storage test and
     the POL-011 test's regression phase;
   - `learning.enabled` OFF freezes every learned update: no version is
     recorded (the POL-011 test), and a rollback is refused before any
     write. In the rollback test, `arcctl policy rollback
     --expected-version 4 --json` with learning OFF returns
     `LEARNING_DISABLED` with a non-zero exit and the actionable message,
     and the recorded versions, the stored Lint window and the
     `policy_rolled_back` count are unchanged; with learning ON again the
     same compare-and-set rolls back.
     `learning::versions::tests::a_rollback_is_refused_while_learning_is_off_and_changes_nothing`
     asserts the same from the stored rows;
   - no termination: the rollback test (the first job keeps running while
     the restored window holds the next).

Complete.

#### POL-013 — before/after learning dashboard (§11.9 L1265)

1. **HOST** — the desktop shows recorded metrics before and after learning:
   `meter.test.ts` "the Meter view shows jobs per core-hour, the Estimated
   subsection apart from the measured Performance line, and the
   before/after table" (a semantic table with a caption naming the split
   and the active and rolled-back-from versions, sample counts per cell,
   no improvement wording) and "null core-hours, an estimate without a
   basis and an unrecorded split are No data or Unavailable, never 0";
   served by
   `meter_learning_effect::pol_013_mtr_016_arcctl_learning_effect_splits_at_the_activation_and_labels_the_estimate`
   (split at the `learning.enabled` OFF→ON change made through `arcctl
   switch set`; prediction error, jobs per core-hour, pressure and swap
   events and queue wait before and after) and
   `phase4_learning_effect::phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate`;
   `arc-storage` `learning::effect::tests::pol_013_splits_at_the_recorded_activation_and_reports_the_five_metrics`,
   `learning::effect::tests::pol_013_activation_period_ends_at_deactivation_and_versions_split_otherwise`
   and `learning::effect::tests::pol_013_without_a_recorded_split_every_cell_is_no_data`.
2. **EXTERNAL** — an improvement on a real user workload.

Blocked. Remaining: 2 (EXTERNAL).

#### POL-014 — device architecture features, no upload (§11.9 L1266)

1. **HOST** — learned statistics are kept per OS and architecture:
   `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope`
   asserts the key `BUILD|CARGO|<digest>|<os-arch>`.
2. **HOST** — architecture characteristics beyond the key (for example core
   count and memory size) are considered when learned values are applied:
   `policy_exploration::rollback::pol_012_rollback_restores_the_previous_learned_version_and_pol_014_rescales_it_on_a_smaller_host`
   (versions record the OS-read profile, `sysctl` `hw.logicalcpu` and
   `hw.memsize`; after a restart on a smaller profile presented only
   through `ARC_POLICY_TUNING_FILE`, the learned window is rescaled down
   toward its target one step per `adaptive_interval_ms`, 3 → 2 and then
   2 → 1, each step one `host_profile_rescaled` row with both profiles and
   `window_before`/`window_after` one apart; it never grows on the other
   profile). Inside the interval of the window's last change a window
   learned on another profile is applied at its stored size, never higher,
   and is not rescaled; a row at its static L0 size or in its anomaly
   fallback only takes this host's profile, with no audit row.
   `arc-policy`
   `learning::host_profile::tests::a_smaller_host_rescales_and_any_other_difference_is_low_confidence`,
   `learning::host_profile::tests::a_different_profile_never_applies_unchanged_growth_or_raises_concurrency`
   and
   `learning::host_profile::tests::a_host_profile_change_moves_one_step_per_interval_toward_its_target`;
   `arc-platform` `host_profile::tests::this_host_reports_at_least_one_core_and_some_memory`.

   §11.6 Safety Envelope for host-profile scaling, in the POL-014 phase of
   the rollback test unless named:
   - no learned admit under Critical: a new job waits on memory pressure;
   - inside `[1, L0]`, one step per interval: with a 600 s interval an
     admission and its completion move nothing and write no row; after a
     restart with a 1 ms interval the window steps 3 → 2 with exactly one
     audit row ("one step, not the floor"), then 2 → 1 with its own row;
     the rescaled window is at least 1 and never above the learned one.
     `learning::host_profile::tests::a_host_profile_change_moves_one_step_per_interval_toward_its_target`
     asserts 4 → 3 (not 2) at ratio 0.5, no move inside the interval, low
     confidence 3 → 2 → 1, and one step at a time on a much smaller host;
   - low confidence never raises concurrency: a larger or mixed profile is
     capped at the static window and reservations never fall below the
     static ones
     (`learning::host_profile::tests::a_different_profile_never_applies_unchanged_growth_or_raises_concurrency`);
     exploration on the other profile is refused as low confidence;
   - anomaly: a window in its anomaly fallback keeps its static window;
     the anomaly-to-L0 guard is the POL-011 test's regression phase;
   - `learning.enabled` OFF: the learned row stays frozen on the new
     profile (admitted with `learning_disabled`, no `host_profile_rescaled`
     row);
   - no termination: the first job keeps running while the rescaled window
     holds the next.
3. **HOST** — no learning data leaves the host:
   `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime`,
   `learning_isolation::learning_modules_use_no_network_process_or_model_calls`.
4. **EXTERNAL** — learning on a second device of another architecture.

Blocked. Remaining: 4 (EXTERNAL).

#### NFR-006 — interactive UI update (§18 L2430)

1. **HOST** — a received sample or committed state updates the UI
   deterministically (existing Governor desktop interaction checks).
2. **HOST** — the delay from a received sample to the UI is measured
   (MET-029 proxy):
   `phase4_sample_delay::nfr_006_registered_meter_snapshot_records_a_finite_sample_to_bridge_delay`
   (the registered `meter_snapshot` against a real daemon returns
   `received_at_ms` between wall-clock reads taken around the call and the
   daemon's monotonic sample-to-bridge delay `age_ms` as a non-negative
   integer; 39 ms, measured on the integration task's fixture) and `meter.test.ts` "Meter
   display delay (ui.sample_to_render_ms)" (the exact delay from the
   bridge's receipt to the committed render, read from an injected clock and
   shown as a secondary "Display delay (measured)" line; a render clock
   behind the receipt shows no value instead of a clamped one).
3. **EXTERNAL** — user-perceived latency.

Blocked. Remaining: 3 (EXTERNAL).

#### NFR-011 — desktop resources with the window closed (§18 L2435)

1. **HOST** — hidden-window polling stops (existing Governor desktop checks).
2. **HOST** — WebView and rendering work with the window closed is measured
   and minimal:
   `tray_resources::measure::built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss`
   (the built desktop binary starts tray-only and never opens a window; its
   production diagnostic file reports 0 webview windows at Ready, the
   daemon socket path is never created, and the tray process's
   `desktop.tray.rss_bytes` and CPU time are read through `arc-platform`
   and printed as measured, with no upper bound: 80,789,504 bytes on a
   debug build, measured on the integration task's fixture) and
   `lifecycle_support::window::lazy_window_is_created_on_open_destroyed_on_close_and_reopened_as_one`
   (no webview window at startup and exactly one after open). In that
   headless test the Destroyed event and the code-None exit request are
   delivered by the test itself, and its `no_bridge_read` check cannot fail
   because Tauri's mock runtime runs no WebView JavaScript, so it does not
   prove destroy-on-close or a fresh reopen. Completion rests on the
   built-binary measurement above (0 webview windows from the production
   diagnostic file, `desktop.tray.rss_bytes` measured through
   `arc-platform`, measured on the runner fixture) and on `"create": false`
   for `main` with the `TauriShell` create-on-open and destroy-on-close code
   path (`src/window.rs`, `src/lifecycle.rs`).

Complete.

#### NFR-019 — accessibility (§18 L2443)

1. **HOST** — keyboard operation and screen-reader names and states: the
   existing Governor checks and `dashboard.test.ts` "Settings switch-only
   catalogue (AT-GUI-02)" (named switches, `aria-busy`, `role=status`
   announcement).
2. **HOST** — rendered contrast is verified: `governor.test.ts` "WCAG
   contrast of applied theme tokens (NFR-019 item 2)" ("text pairs meet
   4.5:1 (WCAG 1.4.3), in the light and the identical dark state",
   "state-identifying UI boundaries meet 3:1 (WCAG 1.4.11): switch track
   and thumb, control borders, focus rings", "dark state equals light: no
   dark: utility, no dark palette, color-scheme is light"), computed from
   `desktop-theme.css` and the class strings of `src/**/*.tsx`.
3. **EXTERNAL** — human VoiceOver.

Blocked. Remaining: 3 (EXTERNAL).

#### NFR-020 — localization (§18 L2444)

1. **HOST** — UI strings are externalized: `dashboard.test.ts` "NFR-020
   localization of the production Dashboard" ("ko-KR: no English catalog
   text and no un-externalized sentence remains in any view", "ko-KR: the
   Plugins view shows no English catalog text around the vendor records")
   and `contracts.test.ts` "NFR-020 localization catalogs"; the tray labels:
   `phase4_pressure_alerts::phase4_tray_labels_are_set_through_the_registered_command`
   and `bridge-client.test.ts` "ko-KR sends the Korean labels as one exact
   tray_set_labels payload".
2. **HOST** — English is the default and Korean is supported:
   `contracts.test.ts` "NFR-020 localization catalogs" (key, placeholder
   and translation parity; "the locale resolves from navigator languages")
   and `dashboard.test.ts` "%s: Dashboard, the pressure alert and Settings
   render in the resolved language" (ko-KR, en-US), "an unsupported locale
   falls back to English text and en-US formats" and "%s: no control
   chooses the language".

Complete.

#### NFR-027 — backpressure (§18 L2451)

1. **HOST** — the bounded writer and single-flight clients (existing GV-N08,
   GV-N13).
2. **HOST** — a slow GUI event subscriber never stalls the scheduler's
   admissions:
   `stalled_subscriber::stalled_subscriber_never_stalls_a_build_admission_and_is_closed_and_audited`
   (`arc-daemon --test bounded`: a non-reading client fills its socket
   buffer; meanwhile a built `arcctl exec` Build is granted and exits 0,
   and the stalled connection is closed by the write limit, counted once in
   `write_timeouts` and audited once as `stalled_connection_closed`).

Complete.

#### G-04 — keep the machine responsive (§1.2 L140)

1. **HOST** — an ARC ON/OFF comparison on a proxy workload measures
   completion rate and response latency together:
   `bench_responsiveness::bench_on_off_reports_exact_completions_and_records_latency_samples_in_ms`
   (`arcctl bench responsiveness --runs 3`: the OFF arm runs the fixture
   directly and the ON arm through built `arcctl exec` and the real daemon;
   each arm reports completed 3 of 3 with exit codes `[0,0,0]`, wall time
   and finite CPU core-seconds, taken from the child's `wait4` rusage in
   both arms (peak RSS is reported from the same source but not asserted),
   and exactly 25 finite, non-negative latency samples in ms whose P50/P95
   are read back from the daemon; only the ON arm adds 3 jobs; every
   stored switch row and the `policy.changed` count are unchanged, the count
   exactly with `learning.enabled` OFF),
   `bench_responsiveness::bench_reports_a_failing_workload_with_the_same_exit_codes_in_both_arms`
   (exit codes `[3,3]` and completed 0 of 2 in both arms; the output is
   labelled a proxy measurement) and
   `bench_responsiveness::an_older_daemon_without_the_capability_gets_a_clear_unsupported_result`.
   No test compares the arms or states an improvement.
2. **EXTERNAL** — the same A/B on a real user workload.

Blocked. Remaining: 2 (EXTERNAL).

#### G-07 — automatic policy optimization (§1.2 L143)

1. **HOST** — concurrency changes from accumulated observations:
   `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`,
   `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`.
2. **HOST** — each change and its reason are traceable: the same tests'
   `window_grown`, `window_shrunk` and `fallback_l0` audit rows, and
   `dashboard.test.ts` "policy decision explanation (MTR-013)".
3. **EXTERNAL** — the optimization's effect on a real user workload.

Blocked. Remaining: 3 (EXTERNAL).

#### MET-029 — `interactive.response.latency_ms` (§10.2 L1047)

1. **HOST** — the latency is measured with a verifiable proxy workload and
   recorded in milliseconds:
   `bench_responsiveness::bench_on_off_reports_exact_completions_and_records_latency_samples_in_ms`
   (the `arcctl` probe requests a wake every fixed interval, does a fixed
   small unit of work and records the delay from the requested wake to its
   completion; the interval and sample count are internal defaults set in
   the test only through the `ARC_BENCH_TUNING_FILE` configuration file;
   each arm's samples go to the daemon's SQLite writer in one batch, and the
   typed `arcctl metrics responsiveness` read returns
   `interactive.response.latency_ms` with the exact sample count and
   P50/P95, matching the stored rows and one `meter.responsiveness.arm`
   audit row per arm) and
   `bench_responsiveness::seam_schema_21_and_the_on_arm_route_runs_a_workload_once_with_its_exit_code`.
   The probe takes a fixed number of samples, so a workload that runs
   longer than the probe is not covered for its whole duration.

Complete.

#### R-015 — tray WebView RAM (§25 L3396)

1. **HOST** — hidden polling stops (existing Governor desktop checks).
2. **HOST** — the native tray is separated from a lazily loaded window and
   the tray's memory is measured:
   `tray_resources::measure::built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss`
   (`"create": false` for `main`; the built binary runs tray-only with 0
   webview windows and its `desktop.tray.rss_bytes` is measured through
   `arc-platform`) and
   `lifecycle_support::window::lazy_window_is_created_on_open_destroyed_on_close_and_reopened_as_one`
   (the window is created only by the open action, exactly once, and the
   tray keeps its persisted Korean labels across close, reopen and a
   restart before any window exists). As under NFR-011 item 2, that
   headless test delivers the Destroyed event and the code-None exit
   request itself and its `no_bridge_read` check cannot fail, so it does not
   prove destroy-on-close or a fresh reopen; completion rests on the
   built-binary tray measurement (measured on the runner fixture) and on
   `"create": false` with the `TauriShell` create-on-open and
   destroy-on-close code path.

Complete.

#### `traffic.start_rate_control` — Smooth Job Bursts (§15.5 L2134)

1. **HOST** — default ON at revision 0:
   `traffic_policy::pol_004_every_policy_change_writes_before_and_after_audit`;
   `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`.
2. **HOST** — compare-and-set with one `policy.changed` row per change:
   `traffic_policy::audit_resource::policy_changed_commits_with_switch_and_survives_restart`.
3. **HOST** — OFF lifts the start-rate hold and ON restores it:
   `policy_foreground::start_rate::start_rate_control_off_lifts_the_hold_and_on_restores_it_with_one_permit_and_one_start`
   (Build bucket of one token: with the switch OFF, set by compare-and-set
   through `policy.set_switch`, the operation behind the Settings switch,
   the next Build is granted at once without a `start_rate` hold; ON
   again, the next Build is held QUEUED with no permit or start; OFF again,
   its own poll is granted once; one permit and one child start per job).
4. **HOST** — a switch in the Settings Traffic group with §15.7
   acknowledgement and rollback: `dashboard.test.ts` "Settings switch-only
   catalogue (AT-GUI-02)".

Complete.

#### `traffic.foreground_priority` — Prioritize Foreground Work (§15.5 L2133)

1. **HOST** — default ON on the policy switch route with compare-and-set:
   `policy_foreground::seam_foreground_priority_defaults_on_and_changes_by_compare_and_set`
   (`arcctl switch get|set`: ON at revision 0, one `policy.changed` row per
   change, no row for an unchanged set) and `arc-storage`
   `learning::tests::foreground_priority_defaults_on_and_is_a_compare_and_set_with_one_row_per_change`.
2. **HOST** — OFF stops the foreground preference:
   `policy_foreground::priority::foreground_priority_off_gives_the_foreground_job_its_fair_turn_and_on_restores_the_preference`
   and
   `policy_foreground::priority::an_unverified_signal_never_jumps_the_queue_with_the_switch_on_or_off`.
3. **HOST** — a working Settings switch: `dashboard.test.ts` "Prioritize
   Foreground Work is a working switch: OFF and back ON are acknowledged, a
   refusal rolls back, and learning OFF shows its default-headroom line",
   and "Settings switch-only catalogue (AT-GUI-02)" (the key is no longer
   in the unavailable list).

Complete.

#### `notifications.critical_pressure` — Resource Pressure Alerts (§15.5 L2154)

1. **HOST** — default ON on the switch route with compare-and-set:
   `pressure_alerts::seam_the_switch_defaults_on_and_the_alert_read_answers`,
   `arc-storage`
   `pressure_alerts::tests::critical_pressure_switch_defaults_on_and_is_a_compare_and_set_with_one_row_per_change`,
   `phase4_pressure_alerts::phase4_pressure_alert_command_and_switch_are_registered_and_typed`
   and `dashboard.test.ts` "Resource Pressure Alerts switch" (acknowledged
   change, refusal rollback, conflict; never 'Not available').
2. **HOST** — a Critical pressure sample raises an alert when ON and none
   when OFF:
   `pressure_alerts::critical_pressure_on_records_one_deduplicated_alert_and_clears_it`,
   `pressure_alerts::critical_pressure_off_records_no_alert_and_on_again_records_the_next`,
   `phase4_pressure_alerts::phase4_pressure_alert_is_served_through_the_registered_bridge_command`
   and `meter.test.ts` "Resource pressure alert view".
3. **EXTERNAL** — an OS-raised Critical event delivered as a system
   notification.

Blocked. Remaining: 3 (EXTERNAL).

#### `diagnostics.local` — Keep Local Diagnostics (§15.5 L2155)

1. **HOST** — default ON on the switch route with compare-and-set:
   `diagnostics_local::seam_the_switch_defaults_on_and_each_change_writes_one_policy_changed_row`
   (`arcctl switch get|set`: ON at revision 0, one `policy.changed` row per
   change),
   `diagnostics_local::diagnostics_local_refuses_a_stale_revision_and_writes_no_policy_changed_row`
   and `dashboard.test.ts` "Keep Local Diagnostics switch" (ON from the
   daemon, a change shown only after acknowledgement with one
   compare-and-set write, rollback on a stale revision and on a refusal,
   its ON/OFF help text; never 'Not available').
2. **HOST** — a redacted local audit is kept when ON and not written when
   OFF:
   `diagnostics_local::diagnostics_local_keeps_one_redacted_entry_while_on_and_none_after_off`
   (a refused unsigned `arcctl plugins update` writes exactly one entry
   while ON, whose subject has the home path as `~` and the credentialed
   URL and `TOKEN=` value masked, and none of the planted values appears in
   the file bytes; after OFF the refusal is still audited and the log bytes
   do not change),
   `diagnostics_local::diagnostics_local_log_is_bounded_by_rotation` (30
   refusals with a 2048-byte limit leave exactly three files, each within
   the limit) and the `arc-daemon` `entry::diagnostics_log::…` unit tests
   (secret-like argv, JSON and environment members, Bearer, Cookie and
   Authorization values and conversation fields masked; oversized detail
   and entity cut). The planted environment secret never reaches the
   log writer in the built-binary test, so environment masking is covered by
   the unit test
   `entry::diagnostics_log::redact::tests::json_members_argv_and_environment_are_masked`.

Complete.

## Phase 5 stable release

Finite lists for the ten selected Phase 5 rows (SRS L3186-L3194), opened at
workspace HEAD 59376024 by the contract task. Each list is derived only from
the SRS lines it cites. `HOST` means a production-path test on this macOS
host can prove it: built `arcctl`, a real daemon (`arc-daemon` or
`arc-pressure-daemon-fixture`, whose only injected input here is the power
sample), the registered desktop bridge commands, or the listed Bun files, in
a temporary HOME with a launchctl stub, fixture vendor configuration and a
test signing key. `EXTERNAL` means only: Windows or Linux, a real login, a
real launchd bootstrap of the account, Developer ID signing and
notarization, marketplace submission or publication (including the published
license text, a live advisory-database audit and provenance attestation from
a release pipeline), a real battery transition, and the live performance
budget on another platform. The seam is frozen in
`.arc-verify/phase-5-install-release/contract.md`. Planned named binaries:
`arc-cli --test setup_lifecycle` (Lane A), `arc-cli --test
release_integrity` (Lane B), `arc-cli --test power_capability` (Lane C),
`arc-desktop --test registered_commands`, and the Bun files
`lifecycle.test.ts` (A), `dashboard.test.ts` (B) and `meter.test.ts` (C).

Status at the contract (wave 1): no row status changed. The integration
task (wave 3) records each item's named passing test; a row whose only
remaining items are EXTERNAL is Blocked and names them.

#### §7.4 — complete uninstall (L628-L634; attached to NFR-016 and DEC-023)

1. **HOST** — after the same consent as install, uninstall boots out and
   removes only ARC's user LaunchAgent (through the configured launchctl
   stub), the ARC IPC socket and anchor, ARC-only hook entries of every
   installed adapter (through the existing transactional `plugins
   uninstall`) and ARC files; no ARC file, plist, socket or hook entry
   remains (L630). Lane A.
2. **HOST** — fixture user project, browser-profile and chat/transcript
   files are byte-identical after uninstall (L631). Lane A.
3. **HOST** — a running `arcctl exec` child is not signalled and exits
   normally after uninstall (L632). Lane A.
4. **HOST** — another product's plugin settings (fixture other-vendor hooks
   and unrelated settings) are byte-identical (L633). Lane A.
5. **HOST** — the uninstall diagnostic exists only with `--keep-history`
   and holds ARC history only: no home path, argv secret or conversation
   text (L634). Lane A.
6. **EXTERNAL** — `launchctl bootout` of the account's real `gui/<uid>`
   domain.

#### NFR-016 — install/uninstall damage 0 (L2440; AT-PLG-03 L3067-L3073)

1. **HOST** — `arcctl setup install` then `arcctl setup uninstall` leaves
   every non-ARC file in the temporary HOME byte-identical, including
   unrelated user settings inside fixture vendor configuration (L2440,
   "사용자 설정 손상 0"). Lane A.
2. **HOST** — other vendors' hook entries are byte-identical after install
   and after uninstall (L2440, "다른 Vendor Hook 손상 0"). Lane A.
3. **HOST** — AT-PLG-03 (L3070-L3073): a vendor install cancelled midway
   restores the previous hook settings and leaves other vendors unaffected —
   existing `arc-cli --test binary`
   `install_transaction::at_plg_03_sigint_and_sigterm_at_the_held_lock_leave_the_previous_bytes`
   and
   `install_transaction::at_plg_03_a_real_signal_in_the_masked_window_restores_the_previous_pair`.
4. **HOST** — §7.4 items 1-5 above.
5. **EXTERNAL** — §7.4 item 6; install/uninstall on Windows and Linux.

#### NFR-017 — macOS and Windows core UI/Daemon/GC E2E (L2441)

1. **HOST** — macOS core Daemon E2E: existing `arc-daemon --test resident`
   `resident_contract_holds_until_sigterm`.
2. **HOST** — macOS core UI E2E: existing `arc-desktop --test
   daemon_bridge` `records_exit_zero` and `daemon_survives_desktop_exit`,
   and `arc-desktop --test lifecycle` `close_request_hides_existing_window`
   and `reopen_reuses_window`.
3. **HOST** — macOS core GC E2E: existing `arc-cli --test sweep_headless`
   `headless_sweeper_journey_and_candidate_count`.
4. **EXTERNAL** — the same UI, Daemon and GC E2E on Windows.

#### NFR-024 — packaging: signing, notarization, checksum verification (L2448; §20.1 L2531-L2541; §20.5 L2583-L2590)

1. **HOST** — `arcctl release manifest <dir> --out <file>` lists every
   release artifact (macOS `arcctl`/`arc-daemon` binaries, desktop bundle
   files, adapter packages) with SHA-256, size, version and protocol major
   (L2448, L2536, L2539 checksum, L2587). Lane B.
2. **HOST** — `arcctl release verify` refuses a changed byte, a missing and
   an extra file, naming the file and exiting non-zero (L2448). Lane B.
3. **HOST** — a missing, malformed, unpinned or invalid detached Ed25519
   signature over the manifest is refused, with a test key only (L2587
   "서명"). Lane B.
4. **HOST** — a file or manifest naming another release version is refused
   (L2590, one release version); the manifest's protocol-major field is
   checked the same way (mission requirement, no further SRS item). Lane B.
5. **HOST** — the release-dir completeness gate requires LICENSE, CHANGELOG,
   SBOM, the install/uninstall guide and the compatibility matrix (L2539,
   L2540). Lane B.
6. **HOST** — the SBOM is generated from `Cargo.lock` and `bun.lock`
   (L2539). Lane B.
7. **HOST** — a lockfile pin in the manifest refuses lockfile drift (L2586
   "lockfile diff"). Lane B.
8. **HOST** — the Cargo workspace version and `package.json` version are one
   release version (L2590). Lane B.
9. **HOST** — the manifest covers every adapter package `arcctl plugins
   package` generates (L2537). Lane B.
10. **HOST** — each adapter's permission disclosure is carried in the
    release metadata (L2588). Lane B.
11. **HOST** — `arcctl setup install --manifest` refuses a failing release
    before its first write (L2448). Lanes A and B.
12. **EXTERNAL** — Developer ID signing and notarization of the macOS app
    and LaunchAgent helper (L2448, L2533, L2587).
13. **EXTERNAL** — Windows signed installer/MSIX and Linux packages and
    binaries (L2534-L2536).
14. **EXTERNAL** — marketplace metadata, icons and screenshots, and the
    published license text (L2538-L2539).
15. **EXTERNAL** — a live crate/npm/Bun advisory-database audit in CI
    (L2586).
16. **EXTERNAL** — provenance attestation and reproducibility from a
    release pipeline (L2589).
17. **EXTERNAL** — npm/Bun publish and Cargo release tied to one tag
    (L2590).

#### NFR-028 — power/thermal as a learning input on supported OS (L2452)

1. **HOST** — `arc-platform` reads AC/battery and the battery level through
   IOKit `IOPSCopyPowerSources`; a unit test shows a valid state on this
   host; no battery is absent, never 0. Lane C.
2. **HOST** — Low Power Mode and thermal pressure are read through
   documented OS APIs, `unsupported` when unreadable. Lane C.
3. **HOST** — the daemon samples power on the existing sampler cadence,
   serves `power.state` and `arcctl meter` JSON shows it. Lane C.
4. **HOST** — an injected battery, Low Power Mode or serious/critical
   thermal sample holds window growth, pauses exploration and records
   `power_reason` on each decision row. Lane C.
5. **HOST** — an injected AC/nominal sample leaves growth and exploration
   unchanged. Lane C.
6. **HOST** — Learning OFF freezes the power input like every learned
   update. Lane C.
7. **EXTERNAL** — a real battery or thermal transition; Windows and Linux
   power input.

#### DEC-023 — prior approval and least privilege (L107; §7.1 L598-L609)

1. **HOST** — before its first write, install prints the notice stating the
   OS residency (login service), process termination and deletion
   (automatic cleanup) approvals, what ARC measures and the plugin hooks
   (L107, L602). Lane A.
2. **HOST** — install proceeds only with `--yes` or an interactive yes
   (default No); without a TTY and `--yes` it writes nothing; `--dry-run`
   prints the plan and writes nothing (L107). Lane A.
3. **EXTERNAL** — §7.1 item 1: the OS installer's signature and
   system-requirement check (L601).
4. **HOST** — §7.1 item 3: `arc-daemon` and `arcctl` are copied into a
   user-scope prefix under HOME; an `arc-desktop` bundle is copied when a
   bundle path is supplied (L603). Lane A.
5. **HOST** — §7.1 item 4: a user LaunchAgent plist is written and
   registered by `launchctl bootstrap gui/<uid> <plist>` through the
   configured launchctl stub, never sudo or a system domain (L604). Lane A.
6. **EXTERNAL** — §7.1 item 4 against the account's real launchd and a
   real login.
7. **HOST** — §7.1 item 5: the ARC database and protocol version are
   initialized (L605). Lane A.
8. **HOST** — §7.1 item 6: vendor detection and per-vendor switches —
   existing Phase 2 tests `arc-cli --test binary`
   `plugin_switch::vnd_014_cursor_off_passes_through_unchanged_and_claude_code_and_codex_are_managed`
   and `arc-daemon --test plugins_detection`; setup installs adapters only
   through `plugins install` for vendors the user selects (L606). Lane A.
9. **HOST** — §7.1 item 7: hook trust prompts stay the vendor's — the
   existing Phase 2 hook tests that never set the vendor's permission
   decision (`arc-cli --test agent_hooks_cursor`, case
   `approval-decisions`), confirmed by the integration task (L607).
10. **HOST** — §7.1 item 8: after install a real daemon reports meter
    samples and the initial conservative policy (L608). Lane A or a named
    existing test.
11. **HOST** — §7.1 item 9: an initial owned-resource inventory (L609). Lane
    A or a named existing test.
12. **HOST** — §7.4 items 1-5. **EXTERNAL** — §7.4 item 6.

#### G-08 — low self cost (L144; L3372: NFR-001~006, 028)

1. **HOST** — idle CPU: existing `arc-daemon --test phase0_targets`
   `nfr_001_idle_daemon_cpu_below_half_percent_of_one_core`.
2. **HOST** — idle RSS on macOS: existing `arc-daemon --test bounded`
   `native_probe_then_full_100000_attempt_workload`.
3. **HOST** — hook latency: existing `phase0_targets`
   `nfr_003_installed_hook_bypass_p95_overhead_within_50_ms`.
4. **HOST** — IPC round trip: existing `bounded`
   `native_probe_then_full_100000_attempt_workload`.
5. **HOST** — classifier latency: existing `phase0_targets`
   `nfr_005_cached_ordinary_classification_p95_within_50_ms`.
6. **HOST** — UI update: existing `arc-desktop --test registered_commands`
   `phase4_sample_delay::nfr_006_registered_meter_snapshot_records_a_finite_sample_to_bridge_delay`.
7. **HOST** — power/thermal input: NFR-028 items 1-6.
8. **EXTERNAL** — the same budgets on Windows and Linux; user-perceived UI
   latency (NFR-006); a real battery transition.

#### G-10 — marketplace visibility (L146; L3374: VND-003, 011~017; AT-PLG-01~04)

1. **HOST** — each of the 11 catalogue vendors (`claude-code`, `codex`,
   `cursor`, `antigravity`, `grok-build`, `kiro`, `qwen-code`,
   `deepseek-harness`, `pi`, `command-code`, `opencode`) carries
   `install_routes` in `arcctl plugins list --json` and text: a marketplace
   or catalogue search/install route cited from official documentation
   where the vendor offers one, and the local fallback `arcctl plugins
   install <vendor>`, primary where no usable marketplace exists (L146).
   Lane B.
2. **HOST** — every route reports `listing_status` `not_submitted`; no
   listing is claimed (L146). Lane B.
3. **HOST** — the desktop Plugins view shows the routes (`dashboard.test.ts`).
   Lane B.
4. **HOST** — `docs/install.md` documents each vendor's route (L146
   "문서"). Lane B.
5. **HOST** — the local fallback installs and uninstalls offline for each
   vendor — existing `arc-cli --test vendor_lane_a`, `vendor_lane_b`,
   `vendor_lane_c` and `vendor_packages_a` tests (AT-PLG-03, VND-005,
   VND-008 Complete), named by the integration task.
6. **HOST** — the L3374 rows keep their recorded outcomes (VND-012, 014,
   015, 017 and AT-PLG-01~04 Complete).
7. **EXTERNAL** — marketplace submission and publication, and the EXTERNAL
   items of VND-003, VND-011, VND-013 and VND-016.

#### ADR-012 — hard limits advertised only where supported (L324; §6 L554, L582-L586; §18.2 L2468-L2472)

1. **HOST** — `daemon.capabilities` on macOS: `hard_ram_limit`
   `unsupported` (L554, L585), `hard_process_group_limit` `unsupported` (no
   hard cap is advertised, L324, L584), `process_group_control` `partial`
   (identity re-check plus OS signal, L584, L586) and
   `admission_priority_control` `supported` (L2470). Lane C.
2. **HOST** — `arcctl status --json` and `arcctl daemon status --json`
   show those states, never a percent (L2472). Lane C.
3. **HOST** — the desktop shows `unsupported`, never 0%
   (`meter.test.ts`, L2472). Lane C.
4. **HOST** — a reply advertising a partial hard limit is refused by the
   shared decoder (L324): `arc-ipc` unit test
   `resource_control::tests::the_reply_names_every_control_and_never_a_partial_hard_limit`.
5. **EXTERNAL** — Windows Job Object and Linux cgroup v2 values and their
   conservative hard-cap use (L584-L585, L2471). L582 (LaunchAgent) and
   L583 (API-based measurement) are not resource controls; L582 is DEC-023
   item 5.

#### R-017 — marketplace policy change (L3398)

1. **HOST** — every vendor keeps the maintained local install route
   `arcctl plugins install <vendor>` in `install_routes` (G-10 item 1).
   Lane B.
2. **HOST** — that route installs and uninstalls offline for every vendor
   (G-10 item 5).
3. **HOST** — each official route cites official documentation (G-10 item
   1). Lane B.
4. **EXTERNAL** — an actual marketplace policy change or refusal.

#### R-019 — insufficient install approval (L3400)

1. **HOST** — `arcctl setup install --no-login-service` completes in
   least-privilege mode (reason `flag`). Lane A.
2. **HOST** — a refusing launchctl stub completes install in
   least-privilege mode (reason `launchctl_refused`). Lane A.
3. **HOST** — `arcctl setup status --json` and `arcctl status --json` report
   `least_privilege`, the reduced `login_service` and the recovery command
   `arcctl setup install --yes`. Lane A.
4. **HOST** — the desktop shows the same warning as a banner with en and ko
   strings (`lifecycle.test.ts`). Lane A.
5. **EXTERNAL** — a real login and a real launchd refusal on the account.

#### Phase 5 integration results (wave 3)

The integration task (task-5) recorded each HOST item's named passing test
on the merged contract, Lane A (task-2, repaired by task-8), Lane B
(task-3, completed by task-7) and Lane C (task-4, repaired by task-9)
deliveries. QA blockers B1-B4 in
`.arc-verify/phase-5-install-release/qa.md` are repaired: B1 by task-8
(`uninstall_consent`), B2 by task-9 (Low Power Mode assertions), B3 and B4
by task-7 (permission disclosure; hook-only local route and default user
scope). Binaries: `arc-cli --test setup_lifecycle` (7 tests),
`arc-cli --test release_integrity` (8 tests), `arc-cli --test
power_capability` (5 tests). Every row's remaining items are EXTERNAL, so
all ten rows are **Blocked**; no row has an untested HOST item.

- **§7.4** items 1-5: `setup_lifecycle::nfr_016_install_uninstall_round_trip_keeps_every_non_arc_byte_and_running_jobs`
  (launchctl log exactly bootstrap then `bootout gui/<uid>/dev.arc.daemon`;
  no plist, socket, anchor, setup state, database or hook entry left; the
  `arcctl exec` child survives and exits 0; project, browser-profile,
  transcript and other-product hooks byte-identical; the `--keep-history`
  diagnostic carries no home path, argv secret or conversation text; a
  second uninstall is a no-op). Item 1's "same consent as install":
  `setup_lifecycle::uninstall_consent::nfr_016_dec_023_uninstall_after_install_refuses_without_consent_and_writes_nothing`
  (after a real full install: no TTY without `--yes`, an interactive `n`
  and `--dry-run` change nothing and call no launchctl; `--yes` then
  removes everything). Remaining: 6 (EXTERNAL).
- **NFR-016** items 1-2 and 4: the round trip above, the uninstall-consent
  test and
  `setup_lifecycle::hook_vendor::dec_023_setup_installs_and_removes_a_hook_only_vendor_through_plugins_install`;
  item 3: `binary::install_transaction::at_plg_03_sigint_and_sigterm_at_the_held_lock_leave_the_previous_bytes`
  and `binary::install_transaction::at_plg_03_a_real_signal_in_the_masked_window_restores_the_previous_pair`.
  Remaining: 5 (EXTERNAL). **Blocked.**
- **NFR-017** item 1: `arc-daemon --test resident`
  `lifecycle::resident_contract_holds_until_sigterm`; item 2: `arc-desktop
  --test daemon_bridge` `records_exit_zero` and
  `daemon_survives_desktop_exit`, `arc-desktop --test lifecycle`
  `close_request_hides_existing_window` and `reopen_reuses_window`; item 3:
  `arc-cli --test sweep_headless`
  `journey::headless_sweeper_journey_and_candidate_count`. Remaining: 4
  (EXTERNAL). **Blocked.**
- **NFR-024** items 1, 6, 8, 9:
  `release_integrity::manifest_cases::release_manifest_round_trip_lists_every_artifact_and_verifies_signed`;
  items 2, 3, 4, 5, 7:
  `release_integrity::manifest_cases::release_verify_refuses_each_case_naming_the_file_and_exiting_non_zero`
  (16 refusals, each naming the file and exiting non-zero), with items 5
  and 8 at generation in
  `release_integrity::manifest_cases::release_manifest_refuses_split_versions_and_incomplete_releases_writing_nothing`;
  item 10:
  `release_integrity::disclosure_cases::nfr_024_item_10_adapter_permission_disclosure_is_carried_and_verified`;
  item 11: the refusal in
  `setup_lifecycle::dec_023_consent_precedes_the_first_write_and_refusals_write_nothing`
  and the success path in
  `setup_lifecycle::manifest_install::nfr_024_setup_install_verifies_a_complete_signed_release_then_installs`
  (a complete release built with `plugins package` and `release manifest
  --source`, signed with a test key, verifies before the notice; a changed
  byte is then refused naming the file). The lockfile and per-file
  version/protocol-major refusals compare values recorded in the release
  (manifest pins against the release `SBOM.json`), not a separately
  supplied source workspace. Remaining: 12-17 (EXTERNAL). **Blocked.**
- **NFR-028** item 1: `arc-platform` `power::tests::the_native_reader_returns_a_valid_state_on_this_host`
  and `power::tests::unsupported_is_never_zero_and_holds_follow_the_reading`;
  item 2: the same native-reader test (macOS asserts Low Power Mode is not
  `unsupported`) and
  `power_capability::adr_012_status_json_advertises_macos_resource_controls_and_the_native_power_sample`
  (the daemon serves `low_power_mode` and `thermal_pressure`, not
  `unsupported`); item 3: that test's `arcctl meter power` read; item 4:
  `power_capability::nfr_028_battery_and_thermal_samples_hold_growth_pause_exploration_and_record_the_reason`,
  with the Low Power Mode and critical mappings in `arc-daemon` bin
  `connection::install_release_dispatch::power::tests::the_learning_holds_match_the_wire_reasons_for_every_reading`
  and `arc-policy` `learning::power::tests::holds_name_the_stable_reasons_in_order`;
  item 5: `power_capability::nfr_028_an_ac_sample_grows_and_explores_as_before`;
  item 6: `power_capability::nfr_028_learning_off_freezes_the_power_input`.
  Remaining: 7 (EXTERNAL). **Blocked.**
- **DEC-023** items 1-2: `setup_lifecycle::dec_023_consent_precedes_the_first_write_and_refusals_write_nothing`;
  items 4, 5, 7, 10, 11: the round trip (binaries byte-equal to the built
  ones, bundle copied, exact plist and launchctl argv, database
  initialized, meter samples, no learned window, an empty inventory);
  item 8: `binary::plugin_switch::vnd_014_cursor_off_passes_through_unchanged_and_claude_code_and_codex_are_managed`,
  `arc-daemon --test plugins_detection`, and the selected-vendor installs in
  the round trip (`--vendor claude-code`) and
  `setup_lifecycle::hook_vendor::dec_023_setup_installs_and_removes_a_hook_only_vendor_through_plugins_install`
  (`--vendor cursor`); item 9: `arc-cli --test agent_hooks_cursor` case
  `approval-decisions`; item 12: §7.4 items 1-5 above, including the
  uninstall-consent test. Remaining: 3, 6 and item 12's §7.4 item 6
  (EXTERNAL). **Blocked.**
- **G-08** items 1, 3, 5: `arc-daemon --test phase0_targets`
  `nfr_001_idle_daemon_cpu_below_half_percent_of_one_core`,
  `nfr_003_installed_hook_bypass_p95_overhead_within_50_ms` and
  `nfr_005_cached_ordinary_classification_p95_within_50_ms`; items 2 and 4:
  `arc-daemon --test bounded`
  `native_probe_then_full_100000_attempt_workload`; item 6: `arc-desktop
  --test registered_commands`
  `phase4_sample_delay::nfr_006_registered_meter_snapshot_records_a_finite_sample_to_bridge_delay`;
  item 7: NFR-028 items 1-6 above, including task-9's Low Power Mode
  assertions. Remaining: 8 (EXTERNAL). **Blocked.**
- **G-10** items 1-2: `release_integrity::routes::plugins_list_serves_install_routes_for_all_eleven_vendors`
  and `arc-daemon` bin
  `connection::plugins_dispatch::assembly::descriptors::install_routes::tests::every_vendor_has_a_local_fallback_and_cited_official_routes_only`;
  item 3: `dashboard.test.ts` "G-10 install routes in the Plugins view";
  item 4: `docs/install.md` §7 (per-vendor route table); item 5:
  `release_integrity::routes::local_fallback_installs_and_uninstalls_offline_with_a_byte_exact_undo`
  (reads each route from a real daemon's `plugins list --json` and runs that
  exact `arcctl plugins install <vendor>` for all 11 vendors, then
  `plugins uninstall <vendor>` restores HOME byte for byte) and
  `release_integrity::routes::hook_only_local_route_refuses_a_package_and_honours_dry_run_and_workspace_scope`;
  item 6: the L3374 rows are unchanged by this cycle (VND-012, VND-014,
  VND-015, VND-017, AT-PLG-01, AT-PLG-03 and AT-PLG-04 Complete; AT-PLG-02
  stays Blocked on its own EXTERNAL item). The cited Cursor page
  `cursor.com/docs/plugins` answered with the vendor's own redirect to
  `docs.grok.com` on 2026-12-07; the Qwen Code route is the Gemini CLI
  gallery that Qwen's own extension documentation names. Remaining: 7
  (EXTERNAL). **Blocked.**
- **ADR-012** items 1-2:
  `power_capability::adr_012_status_json_advertises_macos_resource_controls_and_the_native_power_sample`
  (exact macOS JSON; `status --json` equals `daemon status --json`), with
  `arc-daemon` bin
  `connection::install_release_dispatch::power::tests::no_platform_advertises_a_hard_limit_and_macos_is_partial_and_supported`;
  the composed report (protocol, `least_privilege`, `resource_control`) is
  also asserted after a real install in
  `setup_lifecycle::manifest_install::nfr_024_setup_install_verifies_a_complete_signed_release_then_installs`;
  item 3: `meter.test.ts` "Resource controls and power hold (ADR-012,
  NFR-028)"; item 4: `arc-ipc`
  `resource_control::tests::the_reply_names_every_control_and_never_a_partial_hard_limit`.
  Remaining: 5 (EXTERNAL). **Blocked.**
- **R-017** items 1 and 3: G-10 items 1-2 above; item 2: G-10 item 5
  above (`release_integrity::routes::local_fallback_installs_and_uninstalls_offline_with_a_byte_exact_undo`).
  Remaining: 4 (EXTERNAL). **Blocked.**
- **R-019** items 1-3:
  `setup_lifecycle::r_019_least_privilege_for_the_flag_and_a_refusing_launchctl_and_a_failed_bootout_rerun`;
  item 4: `lifecycle.test.ts` "least-privilege banner (R-019)". Remaining:
  5 (EXTERNAL). **Blocked.**

## §15.5 switch catalogue and §7.3 Governor clauses

Finite lists for the thirteen selected rows (eight §15.5 toggle keys, the
`governor.enabled` row and four Governor clauses), opened at workspace HEAD
3066fde3 by the contract task. Each list is derived only from the SRS lines
it cites: §15.5 L2122-L2160, §7.3 L620-L626, §15.4 L2107-L2120, §7.1-§7.2
L599-L619, §15.7 L2178-L2186 and AT-GUI-02 L3018-L3024. `HOST` means a
production-path test on this macOS host can prove it: built `arcctl`, a real
`arc-daemon`, the registered desktop bridge commands or the listed Bun files,
in a temporary HOME with an explicit PATH, offline build/test/lint stubs,
fixture-installed hooks and a launchctl stub recording argv. `EXTERNAL`
means only: a real login or launchd bootstrap of the account, delivery
through the OS notification centre, a signed app bundle or SMAppService
registration, and Windows or Linux. The seam is frozen in
`.arc-verify/switch-catalogue/contract.md`. Planned named test submodules:
Lane A `crates/arc-cli/tests/binary/switch_catalogue.rs` (`arc-cli --test
binary`, module `switch_catalogue`), Lane B
`crates/arc-cli/tests/setup_lifecycle/login_items.rs` (`arc-cli --test
setup_lifecycle`), Lane C
`crates/arc-daemon/tests/sweep_global_off/cleanup_master.rs` (`arc-daemon
--test sweep_global_off`), and the contract's table-driven tests: `arc-storage`
lib test `learning::catalogue_tests` and the Bun file
`apps/desktop/tests/dashboard.test.ts`.

Status at the contract (wave 1): no row status changed. The wave-3
integration task records each item's named passing test under
"Outcomes (wave 3 integration)" at the end of this section. A row whose
only remaining items are EXTERNAL is Blocked and names them. Wave 3 added
item 5 to each `traffic.detect_*` list: Lane A's test asserts it, and the
list had ended at item 4.

#### Shared switch items (S1-S7)

Every switch row below (`traffic.enabled`, the three `traffic.detect_*`
keys, `meter.enabled`, `startup.daemon`, `startup.desktop`,
`notifications.cleanup`, `governor.enabled`) lists "S1-S7" as one HOST item.
S1-S3 are proven for all eight new keys by the contract task's table-driven
tests (`learning::catalogue_tests`, `dashboard.test.ts`); the lanes prove the
key-specific items.

1. **S1** — absent from storage, the key reads its §15.5 default at
   revision 0 (L2126-L2155).
2. **S2** — `policy.set_switch` is compare-and-set: a stale revision is
   refused and nothing changes (L2184).
3. **S3** — each committed change writes exactly one `policy.changed` row;
   a refusal writes none (L2184).
4. **S4** — turning the key OFF never signals or terminates a running job
   (L623, L2116 "기존 Job 유지").
5. **S5** — the desktop Settings view shows the key as a working switch:
   committed state only after the acknowledgement, the previous state
   restored and the cause shown on refusal (L2184, AT-GUI-02 L3021-L3024).
6. **S6** — no numeric input exists for the key (AT-GUI-02 L3024).
7. **S7** — remote CI exclusion, active-session protection,
   personal-browser protection, owner proof and main-Worktree protection
   stay locked text and are not weakened in either switch state (L2157).
   No new key shows the Sweeper first-ON notice: L2159 and L2185 apply to
   Auto Sweep and project roots only.

#### `traffic.enabled` — Control Build & Test Traffic (L2128)

1. **HOST** — S1-S7, default ON (L2128). Contract task and Lane A.
2. **HOST** — OFF: a new Build, Test or Lint/Typecheck job gets no
   admission or queue hold; its original command runs once with arguments,
   cwd, environment, streams and exit status unchanged, and no permit is
   held (L2128 "local job admission/queue"). Lane A.
3. **HOST** — OFF: the job is still recorded for the Meter while
   `meter.enabled` is ON (L2127). Lane A.
4. **HOST** — OFF leaves running jobs and existing permits as they are
   (L623). Lane A.
5. **HOST** — ON restores admission for the next job (L2128). Lane A.

#### `traffic.detect_build` — Detect Builds (L2129)

1. **HOST** — S1-S7, default ON (L2129). Contract task and Lane A.
2. **HOST** — OFF: a build command is not classified Build; it is recorded
   UNKNOWN/OBSERVE and passes through once, unchanged, without queueing
   (L2129 "Build 분류"). Lane A.
3. **HOST** — OFF: Test and Lint/Typecheck commands still queue (L2130,
   L2131). Lane A.
4. **HOST** — `arcctl classify` names the switch as the reason, and the gate
   applies after client-side refinement, so `arcctl classify`, `arcctl
   exec`, `hook-exec` and the installed hook agree (L2129). Lane A.
5. **HOST** — ON again restores the class: `arcctl classify` and a
   refined script report it again and the next job is admitted on a permit
   (L2129). Lane A.

#### `traffic.detect_test` — Detect Tests (L2130)

1. **HOST** — S1-S7, default ON (L2130). Contract task and Lane A.
2. **HOST** — OFF: a test command is recorded UNKNOWN/OBSERVE and passes
   through once, unchanged, without queueing (L2130 "Test 분류"). Lane A.
3. **HOST** — OFF: Build and Lint/Typecheck commands still queue (L2129,
   L2131). Lane A.
4. **HOST** — the same four routes agree and `arcctl classify` names the
   switch (L2130). Lane A.
5. **HOST** — ON again restores the class: `arcctl classify` and a
   refined script report it again and the next job is admitted on a permit
   (L2130). Lane A.

#### `traffic.detect_lint` — Detect Lint & Typecheck (L2131)

1. **HOST** — S1-S7, default ON (L2131). Contract task and Lane A.
2. **HOST** — OFF: a lint or typecheck command is recorded UNKNOWN/OBSERVE
   and passes through once, unchanged, without queueing (L2131
   "lint/typecheck 분류"). Lane A.
3. **HOST** — OFF: Build and Test commands still queue (L2129, L2130).
   Lane A.
4. **HOST** — the same four routes agree and `arcctl classify` names the
   switch (L2131). Lane A.
5. **HOST** — ON again restores the class: `arcctl classify` and a
   refined script report it again and the next job is admitted on a permit
   (L2131). Lane A.

#### §7.3 L622 — stop new Build/Test/Lint admission/queue (L622; L2116)

1. **HOST** — with `governor.enabled` committed OFF, a named test per class
   (Build, Test, Lint/Typecheck) on each route (`arcctl exec`, `hook-exec`,
   the installed hook) shows no admission and no queue hold, and the
   original command runs once, unchanged (L622, L2116 "새 Job scheduling
   ... 중단"). Lane A.
2. **HOST** — no permit is held for those jobs and a job already running
   when OFF is committed is not signalled (L623). Lane A.

#### §7.3 L625 — minimal plugin forwarding/original command passthrough (L625)

1. **HOST** — with the global Governor switch OFF and each vendor's plugin
   switch ON, an installed Claude Code hook forwards no admission request
   and the original command runs once, unchanged (L625). Lane A.
2. **HOST** — the same for an installed Codex hook (L625). Lane A.
3. **EXTERNAL** — the same on Windows and Linux. Other vendors' live
   sessions are not required.

#### `meter.enabled` — Measure Agent Usage (L2127)

1. **HOST** — S1-S7, default ON (L2127). Contract task and Lane B.
2. **HOST** — OFF: no new job Meter reading, usage rollup or learning sample
   is recorded, and existing data is kept (L2127 "usage 계측/집계"). Lane B.
3. **HOST** — OFF: host pressure sampling needed for admission safety
   continues, so Traffic still holds jobs under pressure (L2127, L2128).
   Lane B.
4. **HOST** — OFF: the typed Meter read, `arcctl meter` JSON and the desktop
   Meter view report "measurement paused", not zero (L2127). Lane B.
5. **HOST** — ON resumes recording on the next sample (L2127, L608).
   Lane B.

Scope notes (wave 3; none of these is a closing item): while OFF, the
TRF-016 reservation raise, which is computed from per-job RSS samples,
also pauses; host-pressure admission does not. Native vendor process
attribution (MTR-007, `arc-daemon/src/process_attribution.rs`) is not one
of the three writers that item 2 lists and keeps recording. `rollup.rs`
also skips raw retention and bucket expiry while OFF, so raw rows older
than 72 h stay until ON (consistent with "existing data is kept").

#### `startup.daemon` — Start Governor at Login (L2151)

1. **HOST** — S1-S7, default ON (L2151). Contract task and Lane B.
2. **HOST** — the key controls ARC's user LaunchAgent written by `arcctl
   setup install` (L604, L614, L2117). Lane B.
3. **HOST** — OFF runs `launchctl disable gui/<uid>/<label>` through the
   configured launchctl executable and the running daemon stays alive;
   ON runs `launchctl enable` (L2151 "사용자 서비스 시작"). Lane B.
4. **HOST** — when launchctl refuses, the stored switch is unchanged and
   the refusal cause is returned (L2184). Lane B.
5. **HOST** — `arcctl setup status` reports the login item's state
   (L2151). Lane B.
6. **EXTERNAL** — a real login or launchd bootstrap of the account starting
   or not starting the daemon (L614, L2117); Windows and Linux (L604).

#### `startup.desktop` — Show ARC in Menu Bar / Tray (L2152)

1. **HOST** — S1-S7, default ON (L2152). Contract task and Lane B.
2. **HOST** — `arcctl setup install` writes a user LaunchAgent that starts
   the installed desktop app at login when a desktop app path is
   configured; `arcctl setup uninstall` removes it (L2117, L2152). Lane B.
3. **HOST** — OFF runs `launchctl disable` and ON runs `launchctl enable`
   for that label through the configured launchctl executable (L2152
   "UI 자동 시작"). Lane B.
4. **HOST** — a launchctl refusal leaves the stored switch unchanged and
   returns the cause (L2184). Lane B.
5. **HOST** — `arcctl setup status` reports the item (L2152). Lane B.
6. **EXTERNAL** — a real login starting the app (L2117); a signed app
   bundle or SMAppService registration; Windows and Linux.

#### `notifications.cleanup` — Cleanup Summary Notifications (L2153)

1. **HOST** — S1-S7, default ON (L2153). Contract task and Lane C.
2. **HOST** — ON: a GC pass with at least one VERIFIED delete records one
   deduplicated cleanup summary (count per kind; reclaimed bytes measured
   or labelled estimate), served by a typed read, `arcctl` JSON and a
   registered bridge command, and shown in-app (L2120 "알림 ON인 경우 요약
   표시", L2153 "디스크 회수 요약"). Lane C.
3. **HOST** — OFF: `gc.*` counters still update and no summary is recorded
   (L2120 "조용히 Counter 업데이트"). Lane C.
4. **HOST** — a scan-only pass records no summary (L2144, L2120). Lane C.
5. **EXTERNAL** — delivery through the OS notification centre.

#### `governor.enabled` — Agent Resource Control (L2126)

1. **HOST** — S1-S7, default ON (L2126). Contract task and Lane C.
2. **HOST** — OFF stops new admission per the §7.3 L622 list items 1-2
   (L2126 "모든 제어"). Lane A.
3. **HOST** — OFF stops new destructive GC per the §7.3 L624 list items 1-4
   (L2126 "자동 정리의 master enable"). Lane C.
4. **HOST** — OFF minimizes plugin forwarding per the §7.3 L625 list items
   1-2 (L625). Lane A.

#### §7.3 L624 — global OFF stops new destructive GC (L624; L2116)

1. **HOST** — with `governor.enabled` committed OFF before a pass, every
   sweeper kind switch ON, `sweeper.scan_only` OFF and eligible fixtures
   present, the browser kind starts no destructive step: nothing deleted,
   no ledger row enters DELETING (L624 "global governor OFF가 우선"). Lane C.
2. **HOST** — the same for the process kind: no signal sent (L624). Lane C.
3. **HOST** — the same for the conversation, cache and container artifact
   kinds: no file deleted, no ledger row enters DELETING (L624, L2116 "GC
   중단"). Lane C.
4. **HOST** — after ON, the next pass proceeds for those kinds (L2126).
   Lane C.

#### §15.5 — `governor.enabled` master / default ON (L2126)

1. **HOST** — absent, the key reads ON at revision 0 (L2126). Contract task.
2. **HOST** — full master scope: the `governor.enabled` row items 2-4
   (L2126 "모든 제어 및 자동 정리의 master enable"). Lanes A and C.
3. **HOST** — OFF is a switch with acknowledgement-then-commit and rollback
   on refusal, and the locked safety policies stay locked (L2157, L2184).
   Contract task.

#### Outcomes (wave 3 integration)

The integration task (task-5) mapped every item to a named test over the
merged lanes (task-2 Lane A, task-3 Lane B, task-4 Lane C) on workspace
HEAD 3066fde3, uncommitted. "Passing" means the test passed in the runner's
check of its lane and in task-5's targeted runs; the runner's final check
gives the full execution evidence. Abbreviations:

- **A**: `arc-cli --test binary`
  `switch_catalogue::lane_a_switches_on_the_user_job_path`, one test that
  runs four named cases on one daemon: `traffic::traffic_enabled_off_…`,
  `detect::each_detect_switch_records_only_its_class_unknown_observe_on_every_route`,
  `governor_off::l622_…` and `governor_off::l625_…`.
- **CT**: `arc-storage` lib
  `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`.
- **RC**: `arc-desktop --test registered_commands`
  `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`
  (catalogue keys read and set through the registered bridge; the cleanup
  summary and Meter measurement reads, including a stored, non-empty
  summary).
- **D5**: `dashboard.test.ts` "switch catalogue keys" › "$key is a switch
  with its label, changes only after the daemon acknowledges it, rolls back
  with its cause, and never opens the Sweeper notice" (all eight keys).
- **D6**: `dashboard.test.ts` "Settings has only switches: no textbox,
  spinbutton, combobox or slider, no unavailable text, and the locked
  policies stay text" and "with every catalogue key committed OFF the locked
  policies stay locked text and no numeric input appears".
- **LB**: `arc-cli --test setup_lifecycle`.
- **LC**: `arc-daemon --test sweep_global_off`
  `cleanup_master::master_kinds::l624_master_off_holds_every_remaining_kind_and_cleanup_summaries_follow_their_switch`.

For the eight new keys, S1-S3 are CT. Each Lane A and Lane B test also
checks revision 1 at OFF, revision 2 at ON and one `policy.changed` row per
change. S5 is D5 plus RC, and S6-S7 are D6.

- `traffic.enabled`: **Complete**. 1: CT, D5, D6, RC; S4 and 4: A (the
  `traffic` case: the holder stays RUNNING with its ACTIVE permit, never
  signalled). 2: A (Build and Lint through `arcctl exec`, Test through
  `hook-exec`: each runs unqueued with no permit, `UNRESERVED`, and the
  same argv, cwd, environment, streams and exit status as a run without
  ARC; no installed-hook run for this key) and `arc-storage` lib
  `jobs::traffic::catalogue_switch::tests::each_switch_withholds_admission_only_for_its_own_classes`.
  3: A (one Meter row per job). 5: A (the next Test queues, then gets a
  permit).
- `traffic.detect_build`, `traffic.detect_test`, `traffic.detect_lint`:
  **Complete** each. 1: CT, D5, D6, RC. 2-5 and S4: A (the `detect` case
  runs once per key: UNKNOWN/OBSERVE with `DETECTION_DISABLED_BY_SWITCH`
  and zero queue entries or permits on `arcctl exec`, `hook-exec` and the
  installed Claude Code hook; `arcctl classify` agrees, including a
  project script refined client-side; the other two classes queue and then
  get a permit; ON detects and admits again), plus `arc-cli` bin
  `exec::governor::admission::tests::only_an_uncommitted_unknown_bypass_of_a_new_enqueue_is_detection_disabled`.
- §7.3 L622: **Complete**. 1-2: A, case
  `governor_off::l622_governor_off_admits_and_queues_no_build_test_or_lint_job_on_any_route`.
  Build, Test and Lint on `arcctl exec` and `hook-exec` run unqueued with
  no permit and match a run without ARC. On the installed hook route
  (Claude Code for Build and Lint, Codex for Test), the hook exits 0 with no
  output and no ARC table changes. Over the vendor's whole tool call
  (`Rig::tool_call`), the hook starts no stub and the command it leaves
  starts the stub exactly once, with argv, cwd, environment, streams and
  exit status equal to a run without ARC. The holder keeps its ACTIVE
  permit and is not signalled.
- §7.3 L625: **Blocked**. 1-2: A (the `governor_off::l625` case: with each
  plugin switch ON and the Governor committed OFF, the installed Claude
  Code and Codex hooks exit 0 with no output, including Claude Code's
  SessionStart, and change no ARC table; over each vendor's whole tool call
  (`Rig::tool_call`) the hook starts no stub and the command it leaves
  starts the stub exactly once, equal in argv, cwd, environment, streams
  and exit status to a run without ARC; full name
  `governor_off::l625_governor_off_installed_claude_code_and_codex_hooks_forward_nothing`)
  and `arc-cli` bin
  `hooks::vendor_gate::tests::an_unadvertised_socket_is_never_queried_and_the_hook_proceeds`.
  Remaining: 3 (EXTERNAL: Windows and Linux).
- `meter.enabled`: **Complete**. 1: CT, D5, D6, RC. 2, 5 and S4: LB
  `login_items::meter::meter_enabled_off_pauses_job_readings_reports_and_learning_keeps_data_pressure_and_jobs_and_on_resumes`
  and
  `login_items::meter::meter_enabled_off_pauses_usage_rollups_and_keeps_raw_rows_then_on_rolls_them_up`.
  3: the first LB test (the pressure reading keeps publishing) and
  `arc-cli --test pressure_alerts`
  `meter_paused::meter_enabled_off_a_critical_reading_still_holds_a_new_job_and_normal_admits_it`
  (added in wave 3: with metering paused, a Critical reading QUEUES a new
  `arcctl exec` job with a `memory_pressure` wait and no permit, Normal
  admits it on a permit, and the job adds no Meter sample). 4: the first LB
  test (`arcctl meter measurement --json` reports `enabled:false` with the
  pause time), RC, and `meter.test.ts` "Meter measurement paused
  (meter.enabled)" (no zero value cell).
- `startup.daemon` and `startup.desktop`: **Blocked** each. 1: CT, D5
  (including the `LOGIN_ITEM_*` causes), D6, RC. 2-5 and S4: LB
  `login_items::startup::startup_switches_drive_launchctl_disable_enable_and_refusals_roll_back`.
  It covers: `setup install --desktop-app` writes `dev.arc.desktop.plist`
  and bootstraps only the daemon; `setup status` reports both login items;
  OFF and ON issue exactly `launchctl disable|enable gui/<uid>/<label>`
  through the configured stub; a refusal returns `LOGIN_ITEM_REFUSED` with
  value and revision unchanged and no audit row; a running managed job is
  never signalled; uninstall boots out and removes the desktop item. 4 is
  also covered by
  `login_items::switch_catalogue_seam_lane_b_login_items_keys_and_measurement_before_install`
  (`LOGIN_ITEM_UNAVAILABLE` before install). Wave 3 makes `setup install`
  carry an explicit `ARC_LAUNCHCTL` into the daemon plist's
  `EnvironmentVariables` (LB `nfr_016_install_uninstall_round_trip_…`
  compares the plist byte for byte). Citation: launchctl(1), `enable |
  disable service-target` ("persists across boots"), from `man 1 launchctl`
  on this host and https://keith.github.io/xcode-man-pages/launchctl.1.html,
  in `crates/arc-platform/src/launchctl.rs`. Remaining: 6 (EXTERNAL: a real
  login or launchd bootstrap of the account; for `startup.desktop` also a
  signed app bundle or SMAppService registration; Windows and Linux).
- `notifications.cleanup`: **Blocked**. 1: CT, D5, D6, RC. 2-4 and S4: LC
  (on one daemon, each kind's first destructive pass after ON records
  exactly one summary for that kind, measured or labelled estimate; the
  managed job is never signalled), `sweep_global_off`
  `cleanup_master::switch_catalogue_seam_lane_c_cleanup_summary_read_follows_its_own_switch`,
  the `cleanup_summaries` checks LC runs (the typed read equals `arcctl
  sweep cleanup-summary --json`; a pass with no delete and a scan-only pass
  record none; OFF updates `gc.conversation.removed` without a summary),
  `arc-storage` lib `cleanup_summary::tests::*`, RC (bridge transport of a
  stored summary) and `dashboard.test.ts` "Cleanup summary view
  (notifications.cleanup)". Remaining: 5 (EXTERNAL: OS notification-centre
  delivery).
- `governor.enabled`: **Complete**. 1: S1-S2 `arc-storage --test
  governor_runtime`
  `default_noop_replay_conflict_rollback_and_historical_readback`; S3
  `arc-daemon --test traffic_policy`
  `pol_004_every_policy_change_writes_before_and_after_audit` (pause and
  resume each write one audit row); S4 A (`governor_off::l622`) and LC; S5
  `governor.test.ts` "Governor master switch" G02-G05 and "saved OFF resumes
  with Enter and stays Paused until a committed acknowledgment"; S6-S7 D6.
  2: §7.3 L622 above (A, `governor_off::l622_…`). 3: §7.3 L624 below
  (LC and the cache test). 4: §7.3 L625 items 1-2 above (A,
  `governor_off::l625_…`).
- §7.3 L624: **Complete**. 1-4: LC, which covers browser, process,
  conversation and container artifact (Docker) on one daemon, and
  `sweep_global_off`
  `cleanup_master::master_kinds::l624_master_off_keeps_an_inactive_owned_cache_and_on_removes_it`, which
  covers cache. With `governor.enabled` committed OFF, every kind switch ON
  and scan-only OFF, each pass reports gate `governor off`: no new
  `gc.delete.started` row, no row in DELETING, files and containers intact,
  and no signal or destructive engine call. After ON, the next pass
  deletes. `governor.test.ts` "Sweeper held while Agent Resource Control is
  paused" shows the held line in-app.
- §15.5 `governor.enabled` master / default ON: **Complete**. 1: the
  `governor.enabled` S1 test. 2: `governor.enabled` items 2-4 (A cases
  `governor_off::l622_…` and `governor_off::l625_…`, LC and the cache
  test). 3: `governor.test.ts` G02-G05 and D6.

Independent QA (`.arc-verify/switch-catalogue/qa.md`) named two blocking
findings. Both are resolved in this tree:
- **B1** (the installed-hook leg of L622 item 1 and L625 items 1-2, and so
  `governor.enabled` items 2 and 4 and master item 2). The old assertions
  re-ran the raw command apart from the hook. task-2's repair replaced them
  with `Rig::tool_call` (`crates/arc-cli/tests/binary/switch_catalogue/rig.rs`),
  which counts stub starts across the whole tool call. The runner then
  passed A, with the `binary` target at 165 tests in 14.53 s. The four rows
  keep the statuses above.
- **B2** (`meter.enabled` item 3). This is the wave-3 `pressure_alerts`
  `meter_paused` test cited above.

Not selected, but closed by an existing test: R-018 item 2 (native
no-bundle build smoke) is `arc-desktop --test tray_resources`
`measure::built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss`.
Cargo builds the native `arc-desktop` binary with no bundle, and the test
launches it tray-only in a temporary HOME. R-018 moves Partial → Blocked,
with Remaining: 3 (EXTERNAL multi-OS smoke).

## Owner reclassification of the last four Partial rows

Recorded on 2026-12-08. After the switch-catalogue cycle four primary rows
were still Partial: VND-009, POL-003, MET-007 and SAFE-006. Each has a
named passing test for every case this host can exercise and one open case
that it cannot. Those open cases were marked HOST, and under the rule at
the top of this document a missing HOST test is work remaining, not
Blocked, so the rows stayed Partial. The owner reviewed the four open cases
on 2026-12-08 (ARC #11) and ruled that each is an external condition that
this host cannot provide. This section applies that ruling: the open case
moves from HOST to EXTERNAL and the row from Partial to Blocked. It adds no
test, changes no product code and claims no new result. No external case
was run.

| Row | Inventory, phase | Open case | External condition |
| --- | --- | --- | --- |
| VND-009 | Requirements, Phase 2 | Items 1-2, for Kiro only | Kiro's documented hook payload carries a session id but no tool-call id, so one tool call cannot be told from the next. It needs Kiro to publish such an id. |
| POL-003 | Requirements, Phase 1 | Item 2 | A Critical memory-pressure event raised by the OS itself. It needs a host whose memory the run may exhaust, or administrator rights to simulate OS pressure. |
| MET-007 | Catalogs, Phase 1 | Item 2 | A Warning or Critical level raised by the OS itself: the same condition as POL-003 item 2. |
| SAFE-006 | Requirements, Phase 3 | Item 4, other-filesystem half | A project candidate on a second mounted filesystem. It needs a host where the test user can mount a volume at a fixture-owned directory, as recorded for SWP-030 item 6. |

What each row still rests on is unchanged:

- VND-009: ten of the 11 vendors pass items 1-2 through the installed hook,
  built `arcctl` and a real daemon. Kiro's test asserts the documented
  limit: its payload gives an unkeyed managed command that is not
  attributed to Kiro.
- POL-003: item 1 passes with an injected Critical reading. Actual macOS
  sampling observed Normal only, and no OS-raised Critical event is
  claimed.
- MET-007: item 1 passes; the daemon reads `host.memory.pressure` from the
  OS.
- SAFE-006: items 1-3 and the symlink half of item 4 pass. The daemon's
  same-`st_dev` check has `arc-daemon` unit tests only, which are not
  production-path evidence.

The item lists above carry the new classes: [POL-003 and
MET-007](#remaining-phase-1-inventories), [VND-009](#other-phase-2-rows)
and [SAFE-006](#other-phase-3-rows). Earlier passages that say these rows
stay Partial, or that SAFE-006 item 4 awaits operator reclassification,
describe their own cycle and are kept as written.

Counts recomputed from the matrix rows by
`scripts/requirements/traceability.ts`:

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 0 | 0 | 18 |
| Phase 1 | 71 | 67 | 0 | 0 | 4 |
| Phase 2 | 43 | 32 | 0 | 0 | 11 |
| Phase 3 | 108 | 66 | 0 | 0 | 42 |
| Phase 4 | 44 | 31 | 0 | 0 | 13 |
| Phase 5 | 10 | 0 | 0 | 0 | 10 |

Phase 1 moves from 67/2/0/2 to 67/0/0/4, Phase 2 from 32/1/0/10 to
32/0/0/11 and Phase 3 from 66/1/0/41 to 66/0/0/42. All 316 primary rows are
218 Complete, 0 Partial, 0 Pending and 98 Blocked. No phase is declared
finished: a Blocked row is not a completed row, and every one of the 98
still has an EXTERNAL case that nobody ran.
