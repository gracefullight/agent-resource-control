# Phase 2 detector catalogue — independent QA (task-6)

Reviewed snapshot: HEAD `d7c3f9fb454f9e4b982fa7795897cb012aab4fa4`, tree
`009d8bdd24084913dfeb4bf33fdc2f634ae3c1af` (baseline `8a4c626f` / `aa437dc2`),
the merged task-1 to task-4 deliveries. Its `crates/` and `closing.md` match
the integrated workspace byte for byte (`diff -rq` empty). Runner evidence:
`target/av-runner/gates/cargo-test-scoped.failed-2026-11-26T06-15-37-012Z.json`
(exit 101, input `a7050ac1…`) and its stdout log. Read-only review; no test
run by QA. `traceability.md` is unchanged (Phase 2 4/8/30/1); task-5 pending.

**Verdict: FAIL.** Four blocking production-path gaps, all owned by task-5.

## Review points

| # | Result |
|---|---|
| 1 | Pass. 85 DET-003 + 19 DET-010 cases, each HOST, one lane or `existing`; detekt 61, ktlint 62, gotestsum 41, golangci-lint 43, staticcheck 44, cargo check/doc/package/nextest 31-33/35, go install 39, dotnet publish 83/format 85, bare make 72, make test 77. Gradle wildcards are a prefix rule with finite AGP names. Cites match SRS L685-L693, L698-L699, L764, L771, L774, L776, L3090-L3091, L3212, L3531 (corpus `source` slips: F1). |
| 2 | Pass. Classes follow the SRS column; TYPECHECK only `TSC_NOEMIT`, `MYPY`, `PYRIGHT` (`vocabulary.rs`). Product names map to documented invocations (checkstyleMain, spotbugsMain, `mvn checkstyle:check`/`spotbugs:check`, `./gradlew lint`, `swiftformat --lint`); Error Prone/.NET analyzers add no case. |
| 3 | Partial: B1, B2, B3. Lane tests assert `arcctl classify`, the stored `arcctl exec` record and (Lane A) `job diagnostics`. |
| 4 | Pass with F4. `h.starts()==0` after every classify; Makefile/Justfile/Taskfile via `project_files.rs` (identity + SHA-256), `project_file_edits_invalidate_the_cache_and_change_the_result` ok. |
| 5 | Pass. A 3, B 3, C 4 admission tests ok: zero starts while held, one start, argv/cwd/stdin/stdout/stderr/env (instrumentation helper)/exit equal, permits released. |
| 6 | Partial: B1. `detector_corpus.rs` counts through built `arcctl classify`, fails on mismatch, asserts remote-as-local empty. Runner: **5 / 98** misclassified, **0 / 6** remote-as-local. |
| 7 | Partial: B4. Lane entries added only in their slices; `an_unregistered_tool_is_unknown_observe` and corpus item 78 ok. |
| 8 | Pass. `only_v2_admits_catalogue_vocabulary_and_v1_is_not_widened`, `pre_v2_and_protocol_1_readers_receive_existing_vocabulary_only` ok; no `apps/` file changed. |
| 9 | Pass with F3. `Sandbox::command` `env_clear`, temp HOME, explicit config, `instrumentation::forward`; `child_watchdog::WATCHDOG` 60 s; `Harness`/`OwnedChild`/`Fixture` drop stop/remove (`native_fixture.rs:72-83`); 0 ignored in every result. |
| 10 | Pass with F2. Every new/changed file is 497 lines or fewer; no handoff/hash/timing/README file added. |

Durations (runner): `detector_catalogue_native` 4.55 s, `_graphs` 3.67 s,
`_scripts` 4.33 s, `detector_corpus` 1.09 s — all under 15 s.

## Blocking (owner task-5)

**B1 (gap a) — open.** The corpus is missing these DET-003 items:
1, 9, 22, 23, 34, 36, 38, 40, 42, 65, 67, 70 and 76.
`detector_corpus.rs:17-22` DATA = remote(9) + lane_a(36) + lane_b(28) + lane_c(25).
Corpus ids cover only 2-8, 10-21, 24-33, 35, 37, 39, 41, 43-64, 66, 68, 69 and 71-75, 77-85.
Items 1, 22, 23, 34, 36, 42, 65 and 67 also have no classify-route test.
- Their named tests (`traffic_bun_scripts`, `traffic_python_tests`, `traffic_native_tools`, `traffic_cli`) never invoke `"classify"`.
- The seams cover only `bun run test` (not `bun run build`), go build/test and cmake/ctest.
- This blocks DET-015 item 1 and the DET-003 HOST rule.

Fix: add the 13 cases to `remote.json` or a lane file with the labels in `closing.md`, and keep the denominator printed.

**B2 (gap b) — open.** `go install ./...` returns UNKNOWN/UNRESOLVED_COMMAND.
- `crates/arc-detector/src/registry.rs:371`: `let core = core_chain(words, cx.budget)?;` passes the Go grammar refusal through before `lane_claim`.
- Evidence: `detector_catalogue_native/routes.rs:105` panics in `remaining_go_forms_classify_on_both_routes`, and the corpus reports `lane-a-go-install`.

Fix:
```rust
let core = match core_chain(words, cx.budget) {
    Err(r) if !matches!(r, Reason::WorkLimit | Reason::TokenLimit
        | Reason::InvocationLimit | Reason::NestingLimit | Reason::InputLimit)
        => Classification::unknown(r),
    other => other?,
};
```

**B3 (gap c) — open.** `crates/arc-cli/src/classify/workspace.rs:108-109` returns the daemon's `UNRESOLVED_SCRIPT` when the refined graph result is UNKNOWN.
- Runner: det010-09, -11, -12 and -15 fail (`detector_catalogue_graphs/cases.rs:71`, corpus).
- `managed_exec closing_shell::actual::makefile_selection_and_post_capture_changes_fail_closed_on_both_routes` fails at `actual.rs:129`. This is an existing test, so the "existing tests pass unchanged" rule is broken.
- Items 13 and 14 pass on classify only because their label equals the daemon fallback.

Fix: `if refined.classification == JobClass::Unknown && !graph`, and update the doc comment at `:89-90`.

**B4 (gap d) — open.** `registry.rs:370-389`: `dispatch` runs the hard-coded `core_chain` (native, python, bun test, rules) and never calls `CORE[].recognize`. The `native`, `python`, `bun_test` and `rules` wrappers (`:57-70`) are unused on the production route.
- `registry_contract::every_existing_family_resolves_through_the_registry_unchanged` (`tests/registry_contract.rs:19-87`) checks `claim().family` and `classify_argv` separately. It would pass even if a CORE recognizer were wrong.
- So DET-013 item 1 holds for lane families only, not for core families (SRS L701: not a hard-coded list).

Fix: for a claimed CORE head, call `(entry.recognize)(words, cx)`, with `rules` as the fallback for unclaimed heads. Keep NFR-005 charges identical, and add an assertion that each CORE entry's `recognize` equals the production result. If the Chief instead accepts the frozen chain, record DET-013 item 1 as lane-scope in `closing.md`.

## Follow-ups

- F1 (task-3 file, task-5 may repair): `lane_b.json` cites C/C++ as "SRS L694"; it is L692 (L694 is Dart/Flutter). DET-010 make/just/task cases cite L698 (Bazel); they belong to L699.
- F2 (task-5): `detector_corpus.rs:45` `assert_eq!(tally.denominator, cases.len())` cannot fail, because `measure` increments once per case.
- F3 (task-3): `detector_catalogue_graphs/admission.rs:36-44` polls a nonblocking accept with `thread::sleep(1 ms)` under a 60 s deadline. A blocking accept with a socket timeout would avoid the sleep.
- F4 (task-5): npm/pnpm/yarn shorthand `package.json` is read through `FreshMetadata` (`exec/metadata.rs:103-104`), not the project analysis cache. `project::supports` (`metadata/project.rs:71-80`) admits only `bun run` and fan-out.
- F5 (task-5): on a daemon UNKNOWN, `catalogue()` calls `exec::classify_with_project`, which captures endpoint facts a second time for claimed shorthands. No test covers this.
- F6 (task-2): the Gradle prefix rule classifies custom `testReport` and `lintFix` tasks by their prefix. This follows the contract.
- F7 (task-3): bazel/buck2 are HOST_LOCAL from argv only; `.bazelrc` or a remote-exec config is a DET-005/DET-011 follow-up. clang/gcc `-fsyntax-only`/`-E`/`-S` classify as BUILD.
- F8 (record): Lane C's families needed `scripts/resolver.rs` and `commands.rs` edits, which the contract assigned. Lanes A and B touched only their slices.

## Row readiness (this snapshot)

DET-003 Partial (B1, B2). DEC-011 Partial (inherits B1-B3). DET-010 Partial (B3). DET-013 Partial (item 1, B4). DET-015 Partial (items 1-2, B1-B3). The remote-as-local count is 0. No EXTERNAL item found. No customer or revenue claim.

Skill: oma-qa. Commands: git rev-parse/diff/log, reads of the named files, SRS lines and runner receipts. No product file edited.
