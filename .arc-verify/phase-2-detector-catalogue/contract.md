# Phase 2 detector catalogue — contract seam (wave 1)

Rows DET-003, DEC-011, DET-010, DET-013, DET-015. Closing lists:
`docs/requirements/closing.md` § "Phase 2 detector catalogue".

## Registry (DET-013)

`crates/arc-detector/src/registry.rs`. `Entry { family, heads, subcommands,
recognize, vocabulary }`; `Recognize = fn(&[String], &mut Context) ->
Result<Classification, Reason>`. `heads` are executable basenames;
`subcommands` are argument keys after the program (a key may span words,
`"-m build"`); empty claims every form. `Context` gives `charge/eq/one_of`,
`project_file(kind)`, `classify_leaf(words)` (one level deeper through the
core classifier and registry, same endpoint facts and files),
`classify_line(recipe line)` (bounded shell grammar, each invocation a leaf)
and `aggregate(leaves)` (single class, COMPOUND_LOCAL/REMOTE, COMPOUND_MIXED or
UNRESOLVED_COMPOUND). Public constructors: `Classification::recognized`,
`Classification::unresolved`.

`CORE` registers go, swiftpm, cmake, ctest, cargo, pytest, python, bun-test,
bun-scripts, gh, ssh, docker unchanged. Dispatch (`registry::leaf`): endpoint
programs and local wrappers first when facts exist (as before), then the
frozen core chain (Go/SwiftPM/CMake, Python, `bun test`, protocol-1 rules)
with identical outputs and charges, then the lane entry claiming the head and
key. On a core-owned head a lane result replaces only a core UNKNOWN, and only
with a non-UNKNOWN; on any other head the claiming lane decides. Unclaimed
heads: UNKNOWN/UNRESOLVED_COMMAND/OBSERVE. `Registry::conflicts()` must stay
empty (no shared head+key; no all-forms entry beside another on its head).
The literal DET-001 item 7 Makefile fact still decides `make test` first;
any other Makefile reaches the registry.

Lane slices: `catalogue/native_tools/mod.rs` (A), `catalogue/build_graphs/mod.rs`
(B), `catalogue/scripts_python/mod.rs` (C), each `pub const ENTRIES: &[Entry]`,
delivered empty. The shell-route classification (protocol-1 and locality-v1) is
unchanged; the registry serves argv: `arcctl exec`, and `arcctl
classify` for one invocation whose head a non-shell family claims, or `make`,
`just`, `task`, when the daemon answered UNKNOWN (`classify/workspace.rs`, using exec's classifier).

## Vocabulary

`catalogue/vocabulary.rs` `VOCABULARY: [(Reason, JobClass); 56]`, one reason
per (family, class): Lane A GRADLE_{BUILD,TEST,LINT}, MAVEN_*, DOTNET_*,
MSBUILD_BUILD, XCODEBUILD_{BUILD,TEST}, SWIFTLINT_LINT, SWIFTFORMAT_LINT,
DETEKT_LINT, KTLINT_LINT, CARGO_{CHECK,DOC,PACKAGE} (BUILD), CARGO_NEXTEST,
GO_INSTALL, GOTESTSUM_TEST, GOLANGCI_LINT, STATICCHECK_LINT; Lane B
BAZEL_{BUILD,TEST}, BUCK2_{BUILD,TEST}, NINJA_BUILD, MESON_BUILD, CLANG_BUILD,
GCC_BUILD, CLANG_TIDY_LINT, CPPCHECK_LINT; Lane C VITE/WEBPACK/ESBUILD/TSUP
_BUILD, VITEST/JEST/PLAYWRIGHT/CYPRESS _TEST, BIOME/ESLINT/OXLINT _LINT,
TSC_NOEMIT, PYTHON/UV/POETRY/HATCH _BUILD, TOX/NOX _TEST, RUFF_LINT,
PYLINT_LINT, MYPY, PYRIGHT. TYPECHECK only for TSC_NOEMIT, MYPY, PYRIGHT.
Graph families add no reason: a traced recipe reports its leaf reason or the
compound reasons; refusals reuse UNRESOLVED_EXPANSION, UNRESOLVED_SCRIPT and
*_LIMIT. `is_consistent`, `legacy`, `is_catalogue_tool` and the route read the
table. Not in `native::CLASSIFICATIONS`. `arc-traffic::decide` maps a
catalogue record to its class window.

## Negotiated route and projections

`crates/arc-ipc/src/traffic/catalogue.rs`: capability `traffic.native-tools.v2`
(`traffic.native-tools.v2.capabilities`, `.v2.job`) and
`traffic.native-tools.diagnostics.v2` (`.diagnostics.v2.capabilities`,
`.diagnostics.v2.job`); Governor envelopes as v1; a v2 enqueue must be
`is_catalogue_tool()`. v1 is not widened (v1, governor, traffic and bun
decoders reject catalogue reasons). Daemon: `governor_dispatch.rs`,
`traffic_diagnostics_dispatch.rs`. CLI: `Route::Catalogue` (governor.rs,
traffic.rs, transport.rs), exact caller environment (native_environment.rs),
`arcctl job` re-reads a COMPOUND_LOCAL native-v1 reply via diagnostics v2.

Exact projections:
- protocol-1 peers, job snapshots, v1 admission fallback: `legacy()` =
  UNKNOWN/UNKNOWN/UNRESOLVED_COMMAND/OBSERVE; with no v2 the job is not
  admitted under a class window.
- diagnostics readers before v2 (native v1 — the desktop's first choice —
  Python, Bun-script): `catalogue_projection()` = (same class, HOST_LOCAL,
  COMPOUND_LOCAL, NONE), admission kept; then each reader's existing rule.
  Every pair is already in the desktop union, so `traffic-scripts.generated.ts`,
  `traffic-scripts-wire.json` and `traffic-scripts-contract.ts` are unchanged.
Proof: arc-ipc `traffic::catalogue::tests::{only_v2_admits_catalogue_vocabulary_and_v1_is_not_widened,
pre_v2_and_protocol_1_readers_receive_existing_vocabulary_only}`.

## Project-file cache (DET-010 seam)

`scripts/cache.rs`: `ProjectFileKind {Makefile, Justfile, Taskfile}`, names in
selection order (GNUmakefile, makefile, Makefile; justfile, Justfile,
.justfile; Taskfile.yml, Taskfile.yaml), `of_program` (make/gmake, just,
task), `ProjectFile {kind, name, contents}` (transient), 64 KiB cap,
`ENTRY_VERSION` 6. CLI `exec/metadata/project_files.rs`: the selected file read
by `fresh.rs`, entry = relative name + identity (dev, inode, size, mtime,
ctime) + SHA-256 + absent higher-precedence names, under a separate key
domain; reuse re-reads and compares the digest; rechecked at the decision
boundary. Reached from `exec::metadata::classify` and `arcctl classify`.
`--diagnostics` shows `analysis.cache`. No tool or source scan.

## Corpus (DET-015)

`crates/arc-daemon/tests/detector_corpus.rs` + `detector_corpus/harness.rs`:
one daemon per test; each case via built `arcctl classify --json
--diagnostics`, cleared env, temporary HOME, explicit config paths, stubs
recording starts. Case schema (JSON array): `{id, command, files?:
{name: contents}, expected: [class, locality, reason, uncertainty], remote?,
source}`. Data: `remote.json` (9), `lane_a.json`, `lane_b.json`,
`lane_c.json` (empty arrays for the lanes). Test
`fixture_scope_misclassification_rate_is_zero` prints numerator/denominator
and remote-as-local, fails on any mismatch, any remote case local, or a start.

## Targets and seam tests

`detector_catalogue_native::seam_registry_go_forms_classify_on_the_production_route`,
`detector_catalogue_graphs::seam_cmake_ctest_and_project_file_cache_on_the_production_route`,
`detector_catalogue_scripts::seam_bun_forms_classify_on_the_production_route`;
arc-detector `registry_contract` (5 tests). Lane test and admission names:
closing lists. Fixtures reuse `tests/support`.

## Ownership (one owner per file per wave)

| Wave | Owner | Files |
|---|---|---|
| 1 | contract | all files above, incl. registry.rs, catalogue/mod.rs, vocabulary.rs, lib.rs, rules.rs, native/mod.rs, types.rs, argv.rs, locality.rs, scripts/cache.rs; arc-ipc traffic.rs, traffic/{capabilities,catalogue,catalogue_tests,diagnostics}.rs; arc-daemon governor_dispatch.rs, traffic_diagnostics_dispatch.rs, tests/detector_corpus{.rs,/harness.rs,/remote.json}; arc-cli classify/workspace.rs, exec.rs, exec/{governor,traffic,transport,native_environment,metadata}.rs, exec/metadata/{project,project_files,project_files_tests}.rs, job/diagnostics.rs; arc-traffic lib.rs; closing.md |
| 2 | Lane A | catalogue/native_tools/**, tests/detector_catalogue_native.rs, tests/detector_catalogue_native/**, tests/detector_corpus/lane_a.json |
| 2 | Lane B | catalogue/build_graphs/**, tests/detector_catalogue_graphs.rs, tests/detector_catalogue_graphs/**, tests/detector_corpus/lane_b.json |
| 2 | Lane C | catalogue/scripts_python/**, src/python.rs, src/scripts/commands.rs, src/scripts/resolver.rs, tests/detector_catalogue_scripts.rs, tests/detector_catalogue_scripts/**, tests/detector_corpus/lane_c.json |
| 3 | integration | closing.md, traceability.md, any repair |
| 3 | QA | .arc-verify/phase-2-detector-catalogue/qa.md |

Wave 2 edits no shared file; a needed change goes to the Chief.
