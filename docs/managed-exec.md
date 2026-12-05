# Direct execution and lifecycle tracking

Run a program directly:

```sh
arcctl exec -- cargo test
arcctl exec -- bun test
arcctl exec -- printf '%s\n' 'two words'
arcctl exec -- '/path/with spaces/tool' '' '--help' '|'
```

The daemon is optional for execution. ARC attempts the command once when an outage leaves lifecycle tracking unavailable or unconfirmed. Cancellation, invalid arguments, explicit authenticated rejection, invalid protocol replies and local preparation failures do not start a child; a native spawn failure is reported separately.

Pass the executable and each argument separately after `--`. Your shell handles quoting. ARC passes native arguments directly to the process API, without interpreting pipes, redirections or substitutions; the one exception is the Bash source of the two mixed compounds described in [Mixed command stages](#mixed-command-stages). An executable name containing spaces stays one name. Unsupported classification, including native non-UTF-8 arguments, becomes UNKNOWN and still executes.

The CLI owns one child and inherits the caller's working directory, environment and standard descriptors. Scheduled Go, SwiftPM and CMake/CTest commands receive `ARC_TRAFFIC_LINEAGE` exactly as supplied by the caller, including when it is absent or empty. For other scheduled families ARC retains the legacy behavior of adding an opaque value only when the variable is absent; an existing value is preserved. ARC records scheduled lineage in a private sidecar. A new nested CLI prefers a live ancestor's sidecar and may fall back to an inherited environment value when no live sidecar is found. A nested eligible job can reuse its ancestor's permit only after the daemon verifies its process ancestry; the value alone does not grant admission. Child exit codes, including 17, are preserved; native signal termination is re-raised after bookkeeping. With a controlling terminal, ARC keeps its child in the caller's process group and does not change foreground ownership. Terminal signals reach the whole job without duplicate forwarding. Without a controlling terminal, the child gets a separate process group. Wrapper-directed nonterminal signals, including SIGTERM and SIGHUP, are forwarded to the child. A stopped child suspends the wrapper; the shell's background and foreground controls apply to the whole terminal job. Inherited ignored signal dispositions and terminal modes are preserved.

## Remote endpoint classification

For supported invocations, `arcctl exec` captures bounded, fresh facts from the command, environment and local configuration before deciding whether work uses a local permit. It resolves the selected public GitHub host for `gh`, an explicit Git push destination or the configured destination of a bare `git push`, SSH destination, Docker context and Buildx builder, and kubectl context. Git selection accounts for branch and push defaults, push URLs and supported URL rewrites. Explicit options and supported environment overrides are considered in their respective selection order. Endpoint capture does not run Git, SSH, Docker, kubectl or project code, make network requests, or start a background refresh. Raw endpoint facts are not saved in job records.

An endpoint can be unknown when configuration is missing, stale, conflicting, unsupported or cannot be verified within the capture bounds. A Unix socket alone does not prove where Docker computes. On macOS, ARC can establish local Docker placement without contacting the socket when the socket ownership and operating-system listener inventory identify exactly one supported local engine. A Kubernetes API endpoint does not establish where a pod runs; classification does not launch `kubectl` or contact a cluster. Such unresolved commands remain `UNKNOWN`/`OBSERVE`: this expresses uncertainty, not proof of a remote target. UNKNOWN commands bypass the local Traffic queue and reservations, so an actually local command whose location ARC cannot establish may also run without a local permit.

The finite `act -j build` form can use an explicitly selected, proven-local Docker socket for local admission; an unproved endpoint remains unknown. A same-PC runner can submit its local workload through `arcctl exec`, so that workload is classified and admitted according to the actual managed child. ARC does not infer a runner's placement from its name. The bounded mixed examples include the selected literal `make test` recipe and `pnpm run deploy` script; ARC revalidates their selected files and observes unsupported or changed inputs instead of guessing. Bash and zsh `-c` execution uses captured facts only when the selected system shell's startup cannot change them. Startup-dependent Bash, login-shell and zsh cases remain UNKNOWN/OBSERVE.

`arcctl classify -- 'gh workflow run build.yml'` is an optional inspection of literal shell text using the same endpoint capture. It does not run the command or provide a receipt for an execution. The actual command may have different arguments, environment, working directory or configuration. The inspection route can report `UNRESOLVED_COMMAND` where native execution records `ENDPOINT_AMBIGUOUS`; both retain `UNKNOWN`/`OBSERVE`. For a supported remote execution, inspect an available job status or Meter summary for recorded results; missing tracking does not prove the command did or did not run.

Supported package scripts and workspace fan-outs use the same bounded project analysis as `arcctl exec`, without executing scripts. `arcctl classify --json --diagnostics -- 'bun run build'` adds an `analysis` object with a cache hit or miss and any member classifications. Without `--diagnostics`, JSON retains its four classification fields. Cached entries are revalidated against the files read, their content and declared workspace membership. The cache uses a user-owned state directory independent of `ARC_DB_PATH`, or bounded daemon memory if that directory is unavailable or falls under a temporary directory; an older daemon can leave the cache unavailable. A dynamic or unresolved graph remains `UNKNOWN`/`OBSERVE`; inspect the package manifests and scripts before deciding how to run it.

When the daemon supports `detector.workspace-compound.v1`, diagnostics for a fully resolved fan-out with different local classes include a `WORKSPACE_COMPOUND` with each member's class and locality. The CLI probes for support before sending member details on the same connection. The daemon keeps up to 64 negotiated job results in memory, discarding them on restart or eviction. Its admission remains `UNKNOWN`/`OBSERVE` with no Traffic reservation: the existing scheduler has separate class windows and cannot safely reduce the fan-out to one class. The legacy four-field result and v1 job record retain their existing projection; an older daemon receives no compound. A local-plus-remote fan-out continues to report `MIXED`.

The endpoint-aware classify and lifecycle operations are additive to protocol 1. Older peers retain their existing requests and responses; when they cannot establish endpoint-aware classification, ARC falls back conservatively. A build on a proven local Docker engine or Buildx builder, including the proven-local `act -j build` form, is recorded BUILD with compute location `LOCAL_CONTAINER` and takes a BUILD reservation. That location is additive vocabulary as well: `arcctl classify` and the negotiated `job.status.container.v1` reader name it, every other reader of the same record, including Traffic diagnostics and the desktop, receives `HOST_LOCAL`, and a protocol-1 reader keeps its UNKNOWN result. The desktop therefore shows such a build as an ordinary local build. The CLI's own native CPU accounting can be read separately with `arcctl meter summary --job <JOB_ID> --json` when a report was recorded; it is not a measurement of remote-builder computation.

## Agent hook setup and recovery

Claude Code Bash and Cursor Shell hooks can route the exact literals `cargo build`, `bun run build`, `cargo test`, `bun run test`, `gh workflow run build.yml`, `docker build .` and `docker buildx build .`, and the two exact mixed compounds `bun test && gh workflow run ci.yml` and `make test && gh workflow run ci.yml`, through ARC on the supported local macOS execution surface. The gh rewrite preserves shell-owned functions and aliases and passes through when its executable resolution cannot be established. It also leaves the command to zsh when a script or nested evaluation makes the shell's execution context uncertain. Non-default tracing can add wrapper trace lines on stderr. Other commands, disabled or recognized remote events, and hook errors pass through unchanged. For a no-change hook run the CLI writes no response: Claude exits 0 and Cursor exits 1. Cursor's documented default treats that nonzero exit as fail-open; the ARC installer does not set `failClosed`.

Codex's local `PreToolUse`/`Bash` adapter accepts the same bounded literal rewrites. Its response uses `permissionDecision: "allow"` with the complete `updatedInput`; ARC does not install a `PermissionRequest` hook. The operator recorded Claude Code and Cursor accepting permission-free rewrite responses on macOS. Those sessions did not exercise the ARC hook or an interactive approval prompt. Installing a hook alone does not prove invocation or scheduling.
Choose one vendor and scope. Workspace scope requires an existing absolute directory; replace the example path with the workspace root. User scope does not accept `--workspace`.

```sh
arcctl hooks install claude --scope user
arcctl hooks install claude --scope workspace --workspace "/absolute/path/to/workspace"
arcctl hooks install codex --scope user
arcctl hooks install codex --scope workspace --workspace "/absolute/path/to/workspace"
arcctl hooks install cursor --scope user
arcctl hooks install cursor --scope workspace --workspace "/absolute/path/to/workspace"
```

Use the matching command and scope to remove an installation:

```sh
arcctl hooks uninstall claude --scope user
arcctl hooks uninstall claude --scope workspace --workspace "/absolute/path/to/workspace"
arcctl hooks uninstall codex --scope user
arcctl hooks uninstall codex --scope workspace --workspace "/absolute/path/to/workspace"
arcctl hooks uninstall cursor --scope user
arcctl hooks uninstall cursor --scope workspace --workspace "/absolute/path/to/workspace"
```

The Claude installer targets `~/.claude/settings.json` for user scope, or `settings.json` under `CLAUDE_CONFIG_DIR` when that variable is set and nonempty. Workspace scope targets `.claude/settings.json` under the supplied directory. Codex uses `$CODEX_HOME/hooks.json` when `CODEX_HOME` is nonempty, otherwise `~/.codex/hooks.json`; workspace scope uses `.codex/hooks.json` under the supplied workspace. Its selected directory must be absolute. Open `/hooks` in Codex and review and trust the definition; a changed definition requires review again. A workspace hook also requires its project `.codex/` layer to be trusted; user hooks remain independent of project trust. Cursor uses `~/.cursor/hooks.json` for user scope and `.cursor/hooks.json` under the supplied workspace; its user scope requires an existing absolute `HOME`. Installing requires an available absolute `arcctl` executable. The installer modules preserve unrelated settings and hook order, update an existing owned entry instead of adding a duplicate, and remove only the entry whose ownership they can establish. These properties were exercised in isolated settings fixtures.

For Claude, ownership is recorded in `settings.json.arc-claude-id` beside the settings file; if settings is a symlink, the record is beside its resolved target. If the identity cannot be read, the installer stops; restore access to the existing record before retrying. If the identity is invalid, a marked candidate has no matching identity, or a candidate is ambiguous, the installer stops and leaves the settings and identity unchanged. Restore the matching identity from a trustworthy backup and review any extra candidates. Otherwise, review the settings and manually remove only entries you can establish as yours along with the stale identity before retrying. Do not treat a copied command or marker alone as proof of ownership; leave an entry intact if its ownership remains unclear. Cursor similarly stops on an unproven, changed or duplicated `ARC_CURSOR_HOOK_V1` entry; review the marked entry and its ownership record in `.hooks.json.arc.lock` beside `hooks.json` before resolving it and retrying. If settings changed during an update, retry after reviewing the intervening change.

For Codex, ownership is recorded in `hooks.json.arc-codex-id` beside the settings target. If that identity is missing, invalid or does not match a marked entry, review the hook and restore the matching identity from a trustworthy backup before retrying; remove only entries whose ownership you can establish. A concurrent settings or identity change also stops the update. Set `ARC_HOOKS_CODEX_DISABLED=1` to leave Codex commands unchanged, or `ARC_HOOKS_DISABLED=1` for all adapters. If tracking becomes unavailable after launch, inspect the vendor's observed result and the existing job status before retrying; an absent record does not establish that the command did not run. The installed Claude/Codex journey uses contract-derived events and offline stubs, not a live trusted Codex session or observed approval prompt. [OpenAI's hook contract](https://learn.chatgpt.com/docs/hooks) describes the response and trust requirements.

Before any write, `hooks install` (and `--dry-run`) runs a trust review. It checks the canonical target of the `arcctl` binary it will register (a regular file owned by the current user or root, not group- or world-writable) and the target settings path (owned by the current user, with no symlink escaping its base), and prints the binary's canonical path and SHA-256 in the notice. A failed check is refused as `UNTRUSTED_ADAPTER` with the failed check, path, observed owner or mode and the fix, and nothing is written. The daemon records each review in `adapter_installations`; when it is unreachable the install proceeds and prints `Trust review not recorded: daemon unreachable.` Hook and `hook-exec` connections declare a narrowed adapter role to a daemon that advertises `client.identity.v1`, and the daemon refuses them `plugins.switch.v1.set`, `policy.set_switch`, `daemon.pause` and `daemon.resume` with `UNTRUSTED_ADAPTER` and a `security.denied` audit row. The role is declared, not OS-attested; undeclared and protocol-1 peers are the trusted CLI.

Two fallback grades exist. `arcctl hooks install cursor --grade guard` installs a Cursor `beforeShellExecution` Guard entry in place of the `preToolUse` rewrite; it denies a governed local BUILD, TEST, LINT, TYPECHECK, DEV_SERVER or WATCH command and names the `arcctl exec -- <command>` to run instead, and allows everything else unchanged, including when the daemon is unreachable, Cursor is switched off, the Governor is paused or Cursor resolves to Observe. `arcctl launch <vendor> -- <agent argv>` (claude-code, codex or cursor) runs the agent CLI once as a process tree launched by ARC, with the vendor as declared by the user, and records the session as opened and closed. `arcctl plugins package codex --out <dir>` writes a Codex public package with no hooks; the local hook stays the separate `arcctl hooks install codex` path.

### Bounded hook behavior

The Claude, Codex and Cursor transformations accept only the exact literal text `cargo build`, `bun run build`, `cargo test`, `bun run test`, `gh workflow run build.yml`, `docker build .` and `docker buildx build .`, and the exact text of the two compounds in [Mixed command stages](#mixed-command-stages). A Test command in any other spelling, such as `cargo test -p x`, `cargo test --workspace` or `bun run test --watch`, receives no update. The two Docker literals become one `hook-exec` child; the hook resolves no Docker endpoint and contacts no socket. The later `hook-exec` process captures the context and builder, so only a proven local endpoint is recorded BUILD with compute location `LOCAL_CONTAINER` and takes a BUILD reservation, while a remote, mixed-node, missing or conflicting endpoint keeps its REMOTE_EXEC or UNKNOWN/OBSERVE pass-through. Extra whitespace, options, quotes, assignments, any other shell operator, redirections, substitutions, path-qualified commands and already wrapped commands receive no update. The hook does not execute the command. These responses preserve the complete tool input except for the command. Claude and Cursor make no permission decision; Codex uses its documented `allow` rewrite response. An interactive approval prompt has not been observed. A rewritten Bun command is admitted only when the bounded script capability resolves the target workspace's script: `bun run build` as BUILD, and `bun run test` as TEST when its `test` script consists of supported one-shot test commands such as `bun test` or `vitest`. Otherwise it runs unchanged without a permit. The installed-hook gh execution has been exercised with a local daemon and offline stub; this is simulated agent execution, not a live vendor or GitHub acceptance result.

The supported surface is the recorded local macOS tool shell, which starts `arcctl hook-exec` in the project cwd with the tool shell's PATH. ARC resolves the program through that inherited PATH after the hook returns. A shell alias or function named `cargo`, `bun` or `docker` is bypassed by the wrapped command; in a stage rewrite the same holds for `bun`, `make` and `gh`. The gh route has isolated sh, Bash and zsh fixture coverage; live vendor execution, remote and cloud agents, and Windows remain unverified. Claude passes through for `CLAUDE_CODE_REMOTE=true`, Cursor for `CURSOR_CODE_REMOTE=true`, and all three for `SSH_CONNECTION`. `ARC_HOOKS_DISABLED=1` disables all three adapters; `ARC_HOOKS_CLAUDE_DISABLED=1`, `ARC_HOOKS_CODEX_DISABLED=1` and `ARC_HOOKS_CURSOR_DISABLED=1` disable the named adapter. If the installed `arcctl` path disappears, restore the executable and update the installation.

An executable text file without an interpreter line can run directly in zsh but fails as a native spawn through `hook-exec`.

A rewritten `cargo test` or `bun run test` is recorded TEST and waits for the TEST window and the shared budget like a directly executed test; while it waits, its `hook-exec` writes the `QUEUED` notice inside the vendor's shell tool. A wait measured against a vendor's tool timeout has not been observed. When a test started by a managed `bun run test` runs a rewritten `cargo test` of its own, the daemon verifies the process ancestry and records the nested command on the outer job: it takes no second permit, writes no queue notice and does not wait for its own ancestor, and the one permit is released when the outer command exits. These two journeys were exercised with the installed Claude hook, a private daemon and offline `bun`, `vitest` and `cargo` stubs, not with a live vendor session or a real toolchain.

The child inherits cwd, streams and environment, including `ARC_TRAFFIC_LINEAGE` without legacy injection, and retains its exit status; ARC may add queue or outage diagnostics to stderr. For `_`, the hook route substitutes the PATH-resolved tool spelling only when the inherited value exactly names the current wrapper executable and the tool can be resolved; otherwise it leaves the inherited value unchanged. A tracking outage uses the bounded single-attempt behavior described in [Outages and recovery](#outages-and-recovery): with no daemon reachable, a rewritten `cargo test` still runs once and its `hook-exec` adds one `TRACKING_UNAVAILABLE` notice to stderr. Use the vendor's observed result and, when available, the job status guidance below. A missing record or an unavailable status does not establish whether a command ran; do not start another copy merely to recover tracking.

### Redelivered hook events

For `cargo build`, `bun run build`, `cargo test` and `bun run test`, when the vendor's event carries both a session ID and a tool-call ID (`session_id` and `tool_use_id` in the contract-derived events), the returned command is `hook-exec --arc-event <key> -- <command>`. The key is 64 hexadecimal digits: a SHA-256 digest of the adapter, the session ID, the tool-call ID and the event phase. The raw IDs are not in the command, are not sent to the daemon, are not stored and are not printed. An event without both IDs, and the stage, container and gh rewrites, return the same command as before. `hook-exec` consumes the option, so the child never sees it, and sends the key only to a daemon that advertises it by holding a lock on `.traffic-hook-event-v1` beside its socket. An older daemon or a protocol-1 peer receives no key and behaves as before.

While a daemon also holds `.meter-usage-summary-v1` beside the socket, a keyed command carries two more options between the key and `--`: `hook-exec --arc-event <key> --arc-vendor <claude-code|codex|cursor> --arc-hook-overhead-ms <n> -- <command>`. Codex fields also require the same daemon to advertise `.meter-usage-codex-v1`; without it, the older daemon receives no Codex vendor or session vocabulary. The adapter `claude` is recorded as the vendor `claude-code`; the event-key digest still uses `claude`, so redelivery identity is unchanged. `<n>` is `arc.hook.overhead_ms`: the hook process's own time, in whole milliseconds, from the start of `hooks run` (before it reads the event) until its response is built. It excludes the vendor's spawn of the hook, process start-up, writing the response and the later managed command, so it is not the NFR-003 end-to-end overhead. Because it is measured on each call, two deliveries of one event can differ only in `<n>`. `hook-exec` consumes both options and sends them only to a daemon that holds the same advertisement; the job records the vendor and the overhead. Unkeyed, stage, container and gh rewrites carry neither, and a direct `arcctl exec` job records neither. The remaining response fields keep their vendor-specific form.

If the vendor delivers the same event twice and runs both returned commands, the first is admitted as usual. The second runs its command once, unchanged and at once: it takes no permit and no queue entry, writes no `QUEUED` notice and does not wait. The daemon records it as a duplicate delivery on the first job; it creates no job of its own, so `arcctl job status` lists only the first job. The duplicate sends no accounting report, so its CPU is not in the first job's summary, and a build that ran twice cost more than that summary shows. ARC never suppresses a command the vendor runs.

A copied managed command carries the key of the event it came from. Re-running it, for example from a transcript, also runs as a duplicate without a permit for as long as ARC keeps the first job's record; the key has no separate expiry and is deleted with that record. Do not re-run a copied managed command; run the plain command, such as `cargo build`, instead.

This was exercised with the recorded Claude Code 2.1.327 and Cursor preToolUse events through the installed hook, a private daemon with a Build window of 1 and offline stubs. A live vendor redelivery has not been observed, and whether a keyed command, whose text differs for each call, changes the vendor's approval prompts has not been observed either.

### Mixed command stages

Exactly two compounds are separated into stages on the Claude, Codex and Cursor routes:

```sh
bun test && gh workflow run ci.yml
make test && gh workflow run ci.yml
```

The hook rewrites that exact text to `<arcctl> hook-exec --arc-request <ID> -- <test stage> && <arcctl> hook-exec --arc-request <ID> -- gh workflow run ci.yml`, with one fresh request ID per rewrite. `arcctl exec -- bash -c '<compound>'` does the same to the Bash source when it records the command as MIXED with no uncertainty, which requires a proven remote CI endpoint and, for `make test`, the selected literal recipe `cargo test`; the Bash child stays the request record and its job ID is the request ID. `hook-exec` accepts exactly the three stage commands `bun test`, `make test` and `gh workflow run ci.yml` in addition to the seven literals above. `--arc-request` is consumed by `arcctl`: it never reaches the stage's arguments or environment, and a malformed value exits 2 without starting a child.

The shell that received the command keeps `&&`. ARC schedules nothing between the stages: a failing test stage prevents the gh stage, and the compound's exit status is the shell's. Each stage is one ordinary managed child with the caller's arguments, working directory, environment, streams and exit status. The test stage is recorded TEST and waits for a TEST permit like a directly executed test; while it waits its `hook-exec` writes one `QUEUED` notice and, once started, one `STARTED` notice to stderr. The notice's `Reference:` line is the waiting stage's job ID, and `arcctl job status <JOB_ID>` shows that record as `State: queued`. The gh stage is classified on its own when it starts. With a proven remote CI endpoint it is recorded REMOTE_CI, takes no queue entry or reservation, writes no notice and does not wait for local permits. Both stage records are linked to the request; the additive `job.request.v1` operation returns them in order. A stage is linked when its admission returns, so a stage that is still waiting is read through job status. With no daemon each stage is still attempted once and writes its own outage notice.

Every other spelling keeps the earlier single MIXED or UNKNOWN/OBSERVE record and runs unchanged in the shell that received it. That includes a command substitution, a redirection, a dynamic workflow name, a nested shell, `sh -c` and `zsh -c` on the `arcctl exec` route, and a Bash whose startup is altered by `BASH_ENV`, `SHELLOPTS`, `BASHOPTS` or an exported function. `arcctl classify` still reports the two compounds as MIXED and starts nothing.

The Traffic CPU budget is shared by all local classes. With the default budget of two cores a held BUILD reservation is the whole budget, so a test stage also waits for a running build; the daemon's `ARC_TRAFFIC_CPU_BUDGET_MILLIS` setting raises the budget. The stage tests ran with a private daemon, a four-core budget and offline stubs; no live GitHub dispatch, vendor runtime or Bun or Cargo toolchain was exercised.

## Scheduling

The daemon records lifecycle metadata and opaque scheduling capabilities; it does not record command text or other environment values. With a healthy daemon that supports the relevant Traffic capability, directly executed local `cargo build`, `cargo test`, `cargo clippy`, `cargo fmt`, one-shot `bun test`, the Python forms below and the seven supported native-tool forms below normally enter a durable queue. The queue is first in, first out within a project, subject to the negotiated scheduling exceptions below. Across projects it is fair within a class: among the jobs of the class of the earliest queued entry, the next to start is the earliest entry of the project that was granted a permit of that class least recently, so one project's backlog does not hold another project's job behind it. A job that carries no project key is ordered by arrival exactly as before, and nothing queued after it passes it. A verified nested job can reuse its ancestor's permit. For direct Cargo/Bun commands, the detector checks for the program token `cargo` or `bun` followed by a supported subcommand; it does not resolve the executable. An explicit Cargo/Bun path such as `/path/to/bun` or a wrapper invoked under an unrecognized name such as `bun-wrapper` is unresolved and bypasses Traffic admission. Bounded `bun run` script graphs use the existing separately negotiated script capability. In a script body, `vitest` and `vitest run` with file filters and a closed set of one-shot options are TEST commands; `vitest watch`, `--watch`, `--ui`, the other subcommands and unlisted options leave the script unresolved. Bare `vitest` runs once when it has no interactive terminal, as under an agent's shell tool; started from an interactive terminal it watches and holds its TEST permit until it exits. A PATH shim invoked as `bun` or `cargo` can still be eligible.

When both peers support `traffic.scheduling.v1`, the earliest queued job of each known `(project, vendor)` competes for a turn. A different vendor may pass earlier entries of the selected project, while each project/vendor pair retains its own arrival order. Vendor turns also apply when a vendor has work in several projects. Unknown vendor identity retains the existing project order, except for the verified foreground preference below. Keyless and unnegotiated entries remain ordering barriers to this extension. Old peers receive the original request shape and scheduling behavior.

The wrapper obtains a foreground signal by comparing its process group with `tcgetpgrp` on its controlling terminal. A successful match is foreground, a successful mismatch is background, and an unavailable comparison is unknown. Terminal presence and a missing vendor do not establish foreground. A verified foreground job can pass a verified background waiter; unknown does not receive that preference. A foreground job cannot pass an earlier unknown-vendor entry in its own project unless that entry is itself verified background, even when the selected waiter in another project is background. Across projects, foreground preference permits at most one such pass before the waiting project's turn.

The fixed smaller TEST, LINT and TYPECHECK reservations act as the short-job proxy for a BUILD waiter; they are not predictions of actual run time. A fitting short job may pass the build, and a fitting request may use remaining budget while the waiter cannot fit. Only the earliest entry of a project/vendor pair queued after the waiter is eligible for these preferences; while the waiter cannot fit, a fitting entry queued before it may also start, which does not pass it. The oldest negotiated project representative retains its age when a different project receives a turn. Once two later grants have passed it, including grants subsequently invalidated by a pause, foreground preference, short-job preference and backfill cannot pass it again. Project and vendor turns also check whether an earlier job of the candidate's project or vendor has already passed a competing waiter. A grant selected for the aged representative records `aged_turn` even when no competing preference remains. The same transaction selects the candidate, checks the active permits, class window and budgets, and records its grant. Decision history can record `vendor_fair_turn`, `foreground_preference`, `short_job_preference`, `backfill` or `aged_turn`; the older fairness-v1 read projects those new reasons to `admitted`.

The project bound protects the earliest queued entry of a project from a second earlier same-class grant by another project while it is that project's representative. For known vendors the scheduler counts earlier competing-vendor grants from the waiter's enqueue, including while a same-project FIFO predecessor blocks that waiter. The at-most-one earlier-vendor bound applies when competing known vendors are not separated by an unattributed same-project barrier that grants another project turn first. In that exception, project and unknown-vendor FIFO ordering take precedence. For example, queue Cursor@A, unknown@A, Cursor@B, Claude@A behind a held BUILD permit. All four queue before any grant. FIFO puts both A predecessors before Claude, while B's project bound puts Cursor@B before A's second grant; therefore both Cursor jobs must be granted before Claude. `trf_013_unknown_fifo_vendor_and_project_bounds_compose` observes `[0, 2, 1, 3]` and exactly two Cursor grants after Claude queued. In the separate 100-to-one known-vendor fixtures without that exception, at most one earlier-vendor job is granted after the second vendor queues, both within one project and across projects.

`arcctl exec` records the project of each admitted-class job without user input, as an opaque key: a SHA-256 digest of the nearest ancestor of the working directory that holds a `.git` entry, or of the working directory when none does. Each Git worktree is therefore its own project, and a directory outside any repository is its own project. The key is derived from the filesystem without running a tool; no path is sent to the daemon, stored or shown. It is sent only to a daemon that advertises fair queuing, which the daemon does by holding a lock on `.traffic-fairness-v1` beside its socket for as long as it runs; with an older daemon, a relayed socket in another directory or the legacy route, jobs are queued without a key. A job granted ahead of an earlier entry records the reason `project_fair_turn`; readers that did not ask for it receive the existing pair `admit`/`admitted`, and a job that was passed over records `class_window`.

A waiting wrapper that is not the queue head backs off from 40 ms to at most 2.56 s between polls, and such wrappers poll one at a time through an advisory lock on `.traffic-wait-turn` beside the socket. A waiter waits for that lock for at most 2.56 s and then polls without it, so a wrapper that is stopped or stalled while it holds the lock cannot hold up other waiters. A job that becomes the head therefore learns it at its next poll, up to about 5.1 s after the slot frees; the head itself keeps the 40 ms cadence. Neither file beside the socket holds data, and neither is removed. This was exercised with 100 queued builds of one project and one of another, a private daemon and offline stubs; a wait under a memory hold keeps the 40 ms cadence and was not exercised at that depth.

For Bun, test paths and recognized one-shot options can be scheduled. Watch or hot mode, such as `bun test --watch` or `bun test --hot`, and unresolved forms such as unknown or ambiguous options bypass the Traffic queue and reservations. Remote, UNKNOWN and other unsupported classifications also bypass them; they do not wait for a Traffic permit. When started, Bun receives the original arguments, including for bypassed forms.

`arcctl classify` analyzes literal command text rather than the native argument vector used by `arcctl exec`. Its conservative Bun result can be unresolved even when a direct invocation is eligible. When the literal text is one invocation of a registered Detector family (DET-003, DET-013), such as `arcctl classify 'go build ./...'` or `arcctl classify 'python -m pytest'`, or of `make`, `just` or `task` (DET-010), and the daemon's shell grammar leaves it UNKNOWN, `arcctl classify` shows the result `arcctl exec` computes for the same argv with the same captured project file, executing nothing. For `make`, `just` and `task` that includes an UNKNOWN refusal reason such as UNRESOLVED_EXPANSION. Shell compounds of these tools keep the daemon's result. A classification alone does not show whether a particular execution was admitted.

### Native Go, SwiftPM and CMake/CTest commands

This macOS slice recognizes exactly seven native argv forms. It shares the existing BUILD, TEST and LINT windows, global reservations, Governor, SQLite writer and Meter. No tool, manifest, target discovery or project code runs during classification. Bare executables and relative/absolute paths whose basename is exactly `go`, `swift`, `cmake` or `ctest` are accepted, with no trailing slash. The original executable, arguments, cwd, environment, streams, signals and exit status pass through unchanged.

| Supported example | Class | Unsupported example (executes with admission bypassed) |
| --- | --- | --- |
| `go -C ./project build -p 2 -o ./out ./cmd/app` | BUILD | `go build -toolexec custom ./...` |
| `go test -run TestSmoke -count=1 ./...` | TEST | `go test -exec custom ./...` |
| `go vet -printf ./...` | LINT | `go vet -vettool custom ./...` |
| `swift build --package-path ./Package -c release -j 2` | BUILD | `swift build --target Custom` |
| `swift test --scratch-path ./cache --parallel --num-workers 2 --filter Smoke` | TEST | `swift test --list-tests` |
| `cmake --build ./build --config Debug -j2 --target all` | BUILD | `cmake --build ./build --target custom` |
| `ctest --test-dir ./build -C Debug -R Smoke --output-on-failure` | TEST | `ctest -S dashboard.cmake` |

The grammar is finite; unlisted options bypass admission. Paths and opaque values are nonempty UTF-8 arguments without a leading `-`. Integers are ASCII decimal 1–1024. Options occur once (aliases share a key) unless repetition is explicitly allowed. Empty, NUL, non-UTF-8, missing, malformed or conflicting arguments bypass the whole invocation. Analysis uses existing byte/token/invocation/depth/work budgets (16384/1024/128/8/65536); exhaustion observes rather than blocks the original execution.

- Go: optional `-C PATH` or `-C=PATH` precedes `build`, `test` or `vet`. Flags precede selectors. Empty selection means native default package. Selectors are all `.go` paths or all ASCII package words using letters, digits and `_./~+-`, including `.`, `./...`, `../pkg`, `example.org/pkg`, `all`, `std`, `cmd`. Version suffixes and source/package mixtures bypass. Values accept separate or `=value` syntax; no attached short values.
- Go common flags: `-a`, `-v`, `-x`, `-race`, `-trimpath`; values: `-p INTEGER`, `-tags VALUE`, `-mod readonly|vendor|mod`, `-modfile PATH`. Build adds `-o PATH`. Test adds `-short`, `-failfast`, `-json`; values: `-count INTEGER`, `-parallel INTEGER`, `-run VALUE`, `-skip VALUE`, `-bench VALUE`, `-timeout DURATION`, `-benchtime DURATION`. Duration is a positive u32 followed by `ns`, `us`, `ms`, `s`, `m` or `h`. Vet adds `-all`, `-composites`, `-printf`, `-structtag`, `-unusedresult`.
- Swift: `swift build|test FLAGS`, no positionals. Common flags: `-v|--verbose`, `-q|--quiet`; values: `-c|--configuration debug|release`, `--package-path PATH`, `--scratch-path PATH`, `-j|--jobs INTEGER`. Long values accept separate or `=value`; short values are separate. Build adds `--build-tests`. Test adds `--parallel`, `--skip-build`, `--enable-code-coverage`, `--num-workers INTEGER` (requires `--parallel`) and repeatable `--filter VALUE`/`--skip VALUE`. `run`, `package`, product/target selection, test-list/debugger modes and `-X*` forwarding bypass.
- CMake: `cmake --build PATH FLAGS`, path first and separate. Flags: `--clean-first`, `-v|--verbose`; values: `--config Debug|Release|RelWithDebInfo|MinSizeRel`, `-j|--parallel INTEGER`, `-t|--target all`. Only `-jINTEGER` accepts an attached value; no equals. `all` is the only resolved aggregate target. Configure, presets, `-P`, `-E`, custom targets and payload after `--` bypass.
- CTest: flags only: `--output-on-failure`, `--stop-on-failure`; one verbosity choice `-V|--verbose`, `-VV|--extra-verbose` or `-Q|--quiet`. Values: `--test-dir PATH`, `-C|--build-config Debug|Release|RelWithDebInfo|MinSizeRel`, `-j|--parallel INTEGER`, `-R|--tests-regex VALUE`, `-E|--exclude-regex VALUE`, repeatable `-L|--label-regex VALUE`/`-LE|--label-exclude VALUE`. Only `-jINTEGER` is attached; no equals or positionals. Show-only, dashboard/script `-D/-M/-T/-S/-SP` and `--build-and-test` bypass.

The daemon defaults remain a 2000-millicore shared CPU budget and the existing per-class reservations/windows. An explicit `ARC_TRAFFIC_CPU_BUDGET_MILLIS` setting at daemon startup accepts decimal millicores that fit every class reservation, exact JSON integers (at most 9007199254740991) and SQLite integers; malformed or impossible values reject startup. Admission and diagnostics share that immutable resident setting. Native contention fixtures set 4000 millicores, retain the one-slot class windows and prove both estimates fit the CPU and memory budgets before asserting a class-window wait. This configures only owned fixture daemons during verification.

Wrappers such as `env`, `sh` and `xcrun`, custom execution flags, help/version/dry-run modes and unresolved targets bypass. Classification never rewrites a rejected invocation or prevents native execution. Broader DET-003, other vendor integration and native Windows acceptance remain open.

### Python TEST commands

This macOS Python slice recognizes `pytest`, `python -m pytest` and `python -m unittest`. Interpreter basenames are exactly `python`, `python3`, and `python3.8` through `python3.15`; the separate arguments `-m pytest` or `-m unittest` must immediately follow the executable, with no interpreter flags before them.

The executable can be a bare name or a relative or absolute path with basename `pytest` or a listed interpreter basename and no trailing slash. Virtual-environment examples include `.venv/bin/pytest`, `.venv/bin/python`, `../env/bin/python3` and `/work tree/.venv/bin/python3.13`. Quote paths containing spaces as one shell argument:

```sh
arcctl exec -- pytest tests/test_native.py::test_one -q
arcctl exec -- python -m pytest tests -k 'fast or smoke'
arcctl exec -- python -m unittest discover -s tests -p 'test_*.py' -t .
arcctl exec -- python -m unittest tests.test_native.TestNative.test_one -v
arcctl exec -- .venv/bin/python -m pytest
arcctl exec -- .venv/bin/pytest tests
arcctl exec -- '/work tree/.venv/bin/python3.13' -m unittest discover --start-directory=tests
```

Recognition is lexical and bounded: classification does not look up or execute an interpreter, read project configuration, or import project code. It does not activate a virtual environment or verify that a named runner is installed. ARC preserves the original native executable and arguments; it does not substitute console-script `pytest` for `python -m pytest`, or vice versa. Their native interpreter selection and module-import behavior remain intact, together with the working directory, environment, streams and signals described above.

The finite selector and discovery grammar is:

| Runner | Selectors and discovery |
| --- | --- |
| `pytest` or `python -m pytest` | No selectors retains native discovery. Accepts non-option file/directory paths, optionally followed by `::`-separated node names, such as `tests/test_native.py::TestNative::test_one`. Path and node components must be nonempty. Node parameter text in `[parameters]` is opaque, including embedded `::`; an opened parameter must close. Brackets in the path are literal. |
| `python -m unittest` | No selectors retains native discovery. Accepts dotted module/class/method names whose components match `[A-Za-z_][A-Za-z0-9_]*`, or non-option relative/absolute file paths ending in `.py`. |
| `python -m unittest discover` | `discover` must be the first argument after `unittest`. Only the options below may follow it; positional discovery shorthand is unresolved. Omitted discovery options retain native defaults. |

Only these options are recognized:

| Runner | Options |
| --- | --- |
| Pytest flags | `-q`, `--quiet`, `-qq`, `-v`, `--verbose`, `-vv`, `-x`, `--exitfirst`, `-s`, `--disable-warnings`, `--collect-only`, `--co` |
| Pytest expressions | `-k EXPR`, `-m EXPR`; each expression is one separate argument, preserved without interpretation by ARC |
| Pytest failure limit | `--maxfail N`, where `N` contains decimal digits only, with a value from 1 through 4294967295 |
| Pytest traceback | `--tb STYLE`, where `STYLE` is `auto`, `long`, `short`, `line`, `native` or `no` |
| Pytest capture | `--capture MODE`, where `MODE` is `fd`, `sys`, `no` or `tee-sys` |
| Pytest color | `--color WHEN`, where `WHEN` is `yes`, `no` or `auto` |
| Unittest, with or without `discover` | `-v`, `--verbose`, `-q`, `--quiet`, `-f`, `--failfast`, `-b`, `--buffer`, `-c`, `--catch`, and the separate pair `-k PATTERN` |
| Unittest discovery only | `-s DIR` / `--start-directory DIR`, `-p GLOB` / `--pattern GLOB`, `-t DIR` / `--top-level-directory DIR` |

Long options taking values also accept `--name=value`. Short options taking values require separate arguments. Every value must be nonempty and must not begin with `-`; quote spaces and glob patterns so the shell passes each as one argument. Options may repeat and may interleave with selectors, except that explicit unittest discovery accepts only options after its leading `discover`.

Other forms make the whole classification UNKNOWN/OBSERVE and bypass the Traffic queue and TEST reservation. Examples include interpreter flags (`python -I -m pytest`), other modules, `--help`, `--version`, a runner's `--` separator, unlisted flags/clusters such as `-qv`, attached short values such as `-kfast`, malformed selectors and missing option values. Empty or non-UTF-8 tokens and inputs exceeding the detector's byte, token or work budget are also unresolved. Bypassed commands retain their original executable and arguments and follow the same native execution and preparation-error behavior as other commands.

### Shared admission

The current daemon uses these fixed class windows and reservation estimates for supported commands:

| Class | Commands | Window | CPU reservation | Memory reservation |
| --- | --- | --- | --- | --- |
| Build | `cargo build`, supported Bun build scripts, `go build`, `swift build`, `cmake --build` | 1 | 2 cores | 2 GiB |
| Test | `cargo test`, one-shot `bun test`, supported Bun test scripts and Python tests, `go test`, `swift test`, `ctest` | 1 | 1 core | 1 GiB |
| Lint | `cargo clippy`, `cargo fmt`, supported Bun lint scripts, `go vet` | 1 | 1 core | 1 GiB |
| Typecheck | supported Bun typecheck scripts | 1 | 1 core | 1 GiB |

Commands in each class share its one-slot window and the global budget, which defaults to 2 CPU cores and 4 GiB. Admission requires both a class window and enough shared budget. These are estimates for admission, not operating-system resource limits. `ARC_TRAFFIC_CPU_BUDGET_MILLIS` can configure the daemon's CPU budget at startup as described above; the class windows, reservation estimates and memory budget have no corresponding setting in this slice.

#### Start-rate control

Under the windows and budgets, each class also has a start-rate token bucket (SRS §9.4). It is checked only after a window and the budgets have admitted a job, so it can delay a start but never admits a job they would hold. The default is 120 starts per minute with a burst of 120 for every class. With a window of one this never allows more concurrent jobs than before; it only bounds a start storm to two starts per second per class after the first 120, and no ordinary queue meets it. Tokens are counted from the recorded grant times of recent permits, so the bucket survives a daemon restart and a rolled-back grant spends no token.

Two daemon settings, read once at startup, tighten it: `ARC_TRAFFIC_START_RATE_PER_MINUTE` (1 to 60000) and `ARC_TRAFFIC_START_BURST` (1 to 10000). Each value is either one decimal for every class, such as `12`, or a comma-separated list of `class=decimal`, such as `build=6,test=30`; an unlisted class keeps its default. A burst below its class window, or any other value, stops the daemon at startup with an `invalid ARC_TRAFFIC_START_RATE_PER_MINUTE or ARC_TRAFFIC_START_BURST` error. The policy switch `traffic.start_rate_control` is on by default and is changed through `policy.set_switch`; while it is off no bucket applies.

A job held by the bucket stays `QUEUED` and keeps its queue entry; its own next poll is granted once a token is due, with one permit and one start. Readers that did not ask for it, including protocol-1 peers, `arcctl job diagnostics --json` v1 fields and the desktop, see the existing pair `wait`/`fifo`; only the decision history below reports the reason `start_rate`. Because a held job polls with the `fifo` back-off, its grant can trail the token time by up to about 2.6 s plus the turn-lock wait.

#### Policy-change audit

Each change the daemon makes to its policy writes one `audit_events` row with before and after values: `POLICY_SWITCH_CHANGED` for `policy.set_switch`, `daemon.pause` and `daemon.resume` (key, enabled, revision and update time), and `POLICY_CONFIGURATION_CHANGED` when a daemon starts with a Traffic configuration that differs from the last recorded one (per-class windows, CPU and memory estimates and start-rate settings, and the CPU and memory budgets). The built-in default is the first baseline, so an unconfigured daemon writes no row. Windows, estimates and the memory budget are recorded but have no setting that changes them in this slice, and ARC has no learned policy value yet.

Python jobs use the existing Governor controls. `arcctl daemon pause` lets supported waiting jobs proceed without resubmitting; running children and usage measurement continue. `arcctl daemon resume` restores admission rules, so waiting work starts when those rules permit.

When the daemon confirms that a scheduled command is waiting, ARC attempts this notice once on stderr before starting the child:

```text
QUEUED
Waiting to start.
Reference: <JOB_ID>
```

While the daemon is healthy, the command waits until admission without a promised start time or test-percentage estimate. A shared Test-window wait means waiting for another test, whether that job uses Python, Cargo or Bun. If it was queued and then starts under a confirmed grant, ARC prints `STARTED` and `Command started.` after the native spawn succeeds. An immediately admitted command normally has no queue or start notice. ARC diagnostics are best effort when stderr is blocked or broken and can interleave with the child's output.

#### Duplicate checks, superseded checks and exclusive resources

The Phase 4 traffic-polish contract (`.arc-verify/phase-4-traffic-polish/contract.md`) fixes these notices and the exit code; until a later delivery implements a rule, its notice is never written. Each notice is one block on stderr in the `QUEUED` style, attempted once and best effort like the others.

Only a Test or Lint/Typecheck command with no controlling terminal and stdin at `/dev/null`, whose source tree is known, can join an identical running command. The joiner starts no process and holds no permit. Before replaying, it writes:

```text
JOINED
Sharing the result of an identical running command.
Reference: <TWIN_JOB_ID>
```

It then writes the twin child's stdout and stderr bytes exactly, each to its own stream, and exits with the twin's status. ARC adds nothing between the replayed bytes. If the twin's spool overflowed, the source tree changed, the twin crashed or the daemon restarted, the joiner instead writes one notice and runs its own command once, with one permit and one start:

```text
JOIN_FALLBACK
Running this command itself: <CAUSE>.
Reference: <TWIN_JOB_ID>
```

`<CAUSE>` is one of `tree changed`, `spool full`, `twin crashed` or `restart`.

A queued Test or Lint/Typecheck command is cancelled before it starts when a newer command with the same arguments, working directory and project, but a different source tree, is queued. A running command is never cancelled, and Build, deploy and unknown classes are never superseded. The cancelled caller writes:

```text
SUPERSEDED
Not started; a newer command replaces this check. No test result.
Reference: <OLD_JOB_ID>
Newer: <NEW_JOB_ID>
```

It exits with the reserved ARC code **75** (`EX_TEMPFAIL`: not run, no result). A child can also exit 75, so a caller identifies supersession by the `SUPERSEDED` notice together with the code, never by the code alone; ARC preserves every child's own exit code, including 17 and 75, unchanged. `arcctl job status` shows the old job as cancelled.

While measured disk I/O pressure is high, or while another granted or running job holds a claimed local port, test database or emulator/simulator, a new job waits `QUEUED` with the usual notice. Readers that did not opt in see `wait`/`fifo`; the decision history reports `disk_io_pressure` or `resource_conflict`, naming the resource kind and a redacted key (a database is `scheme://host:port/name`, never a user or password). Running jobs continue, and a job without a recognized claim is unaffected.

## Status and cancellation

Result inspection is optional after the single `arcctl exec -- ...` invocation. A queue notice's `Reference` is the waiting job's ID and can be passed directly to `arcctl job status <JOB_ID>`. Immediately admitted commands normally print no reference; find their ID through `arcctl job status`, which lists up to 50 recent last-known records, and copy it into `arcctl job status <JOB_ID>` for details. When recorded exit evidence is available, both views show `succeeded` for exit 0 and `failed` for a nonzero exit. Historical `COMPLETED` records use the same mapping when an exit code is recorded. Signal termination, spawn failure, cancellation and unknown outcomes remain distinct. The by-ID view also shows queued, starting or running state, queue wait and exit or signal details when recorded. An unconfirmed grant reports `outcome unknown` with its reservation retained.

If the Traffic status query is unavailable or expires, lifecycle evidence can still supply a recorded exit, signal or spawn failure. Without a known outcome, status reports `unknown` or `outcome unknown`. The recent list shares a bounded lookup budget across its records, so an unresolved exit can remain `outcome unknown`; inspect its ID for a separate lookup. If no usable status reply can be obtained, ARC reports `STATUS_UNAVAILABLE`. Status does not print command text, and timestamps are Unix milliseconds.

A successful status query means ARC retrieved the status record or list. Its exit 0 does not mean the child succeeded: a successful query can show `State: failed` and `Exit code: 17`. Read `State` and the recorded details for the child outcome. An unavailable outcome is never inferred from a process disappearing or a query succeeding.

To cancel while waiting, interrupt the invocation as usual. If cancellation is confirmed before the spawn attempt, ARC reports `NOT_STARTED` and that no child was started. If queue cleanup cannot be confirmed, it also reports `QUEUE_CLEANUP_UNCONFIRMED` when diagnostics can be delivered; this does not confirm that the queue entry or permit was removed. After the child starts, signals follow the native process behavior described above.

The new status query opts into the unconfirmed-grant state; the original Traffic status reply keeps its existing shape. When an older daemon does not support the new query, the CLI falls back to the protocol-1 lifecycle status. If a protocol-1 daemon does not support Bun Traffic admission, the new CLI uses the legacy unresolved classification and lifecycle tracking for `bun test`, without a Traffic reservation. Older protocol-1 daemons without Traffic use lifecycle tracking only. If an earlier enqueue may have committed before a daemon change or lost reply, ARC retains the recovery witness and treats tracking as uncertain rather than assuming there was no reservation.

Python admission is negotiated separately through `traffic.python-tests.v1` within protocol 1. An explicitly unsupported Python capability falls back to the legacy unresolved classification and lifecycle tracking without a TEST reservation, provided no earlier enqueue could have committed. Python-aware diagnostics negotiate `traffic.python-tests.diagnostics.v1`. Legacy lifecycle/classification readers receive `UNKNOWN` class and locality, `UNRESOLVED_COMMAND` reason and `OBSERVE` uncertainty for Python; legacy diagnostics also omit Python admission details. These reply projections do not change stored Python facts or release an existing permit. A missing admission detail is not proof that no reservation exists.

Native tools negotiate `traffic.native-tools.v1` and `traffic.native-tools.diagnostics.v1` through existing authenticated envelopes and deadlines. Explicit unsupported capability can fall back only when no earlier enqueue could have committed. Malformed replies stop preparation; uncertain acknowledgments retain the same job identity and witness and never replay the command. Older lifecycle and diagnostic surfaces project native reasons to valid UNKNOWN/OBSERVE facts and omit admission without altering stored classifications or permits. Cold and retained desktop reads with hidden admission say “Scheduling details unavailable; reservations unconfirmed”; a missing detail cannot prove bypass or release.

Normal-exit protocol-1 replies still use `COMPLETED` with the recorded outcome. Database compatibility is separate: older daemons whose decoder lacks `SUCCEEDED` and `FAILED` cannot read those newly stored terminal states.

An old nested CLI cannot read the lineage sidecar. A native-tool parent does not add a missing environment value for it, and a caller-supplied value can be unrelated to the parent's permit. In either case an old nested client may be unable to find the outer permit for reuse. A new nested CLI uses a live sidecar; if it falls back to an unrelated environment value after the wrapper exits, that value likewise does not establish permit reuse.

## Outages and recovery

Metadata retries never launch a child. A healthy queue can wait beyond the outage deadline because each bounded exchange releases its IPC and database tickets before polling again. If the daemon is absent, unreachable, stalled or disconnects during preparation, ARC continues to its single native spawn attempt. This includes requests that may have committed before their acknowledgements were lost. Fallback reports `TRACKING_UNAVAILABLE` or `TRACKING_UNCERTAIN` on stderr only after successful spawn. Neither message confirms lifecycle persistence. ARC waits for the same child and preserves its locally observed outcome. `COMPLETION_UNCONFIRMED` means the completion recording was not confirmed; when a child has exited, ARC also reports its locally observed exit code or signal. This does not authorize another invocation. Traffic fallback attempts bounded metadata updates to record the child and outcome or reconcile an uncertain queue entry.

Stopping or crashing the daemon does not stop the CLI's child. When using Traffic, the CLI writes a private witness containing the owner's PID and start token before requesting admission. Immediately before executing the target, the child adds its own PID and start token. If the witness cannot be created or updated before execution, the command fails with `SPAWN_FAILED` and the target does not run. A file lock prevents recovery from reading a partial pre-exec update. After a failed spawn or cancellation, the CLI attempts to record a no-spawn outcome in the witness before sending the completion or cancellation request. If that evidence cannot be written, it reports `SPAWN_EVIDENCE_UNAVAILABLE` when diagnostics can be delivered. The witness contains an opaque capability and process identities or a no-spawn outcome, but no command text or other environment values.

When the owner is verified dead, recovery releases a grant whose witness confirms that no child started or that its recorded child has exited. A verified live child retains the grant. If the child's liveness is unknown, status reports an unknown outcome and the grant is held for a grace period starting at the first verified dead-owner observation. The default is 120 seconds; `ARC_TRAFFIC_RECOVERY_GRACE_MS` configures a positive duration in milliseconds on the daemon. After the grace period, reconciliation releases the grant and records an audit event. Restart and later status or admission requests perform reconciliation without replaying work.

Recorded exit outcomes survive daemon restart; status uses the saved exit code when available. Recovery checks native PID, start token and boot identity for records that need reconciliation. A missing or mismatched process has an unknown outcome unless the launch owner recorded its exit. A historical completion without an exit code also remains unknown. Status never replays work or invents an exit code.

A running scheduled job keeps its permit through a daemon stop, a forced kill (`SIGKILL`) and an upgrade to a newer daemon that migrates the database when it starts. The wrapper and its child keep running while the daemon is away. After the restart the same permit is still active, the daemon checks the recorded PID and start time against the live process, `arcctl job status <JOB_ID>` shows `running`, and the command is not started again. When the child exits the permit is released once and the job shows its own outcome. This was exercised with a private daemon and offline stubs; the upgrade case started the current daemon on a database put back to the previous schema version.

Tracking recovery is observational. A by-ID status check may update the lifecycle record with a fresh observation, but never replays the command. If ARC printed a reference, it is a lookup key, not proof that a record was saved. A missing lifecycle record does not establish whether the command ran. Daemon recovery never authorizes replay; do not launch another copy to recover tracking. A local exit code or signal describes the observed child outcome, independently of whether that outcome was persisted.

`job status` identifies truncation. `job status <JOB_ID>` refreshes the selected record's identity observation. Existing `status` and `doctor` retain their protocol-1 behavior; `classify` negotiates the endpoint-aware operation described above and preserves the older protocol-1 fallback.

Transport and SQLite admission remain bounded. Desktop integration, native Windows acceptance, broader command detection and remaining scheduling policy remain outstanding.

## Job CPU accounting

For optional result inspection, use the queue reference when available, or find a durable job ID in the recent list. Read that job's recorded outcome, scheduling facts and accounting:

```sh
arcctl job status
arcctl job status <JOB_ID>
arcctl job diagnostics <JOB_ID> --json
arcctl meter summary --job <JOB_ID> --json
```

An immediately admitted command normally prints no ID. The recent list contains at most 50 records and identifies truncation; an earlier known ID can still be queried directly. The summary is a point lookup through the authenticated daemon, with a two-second read budget. It never launches work or retries execution. `meter snapshot --json` retains the separate host snapshot contract. In that snapshot, host CPU utilization is a share of an interval between two samples, so it has no value until the daemon's second sample: the first reading is `first_interval`, never a zero. The daemon samples every 15 s when idle, every 2 s while a managed job runs and every second under memory pressure. With a daemon that holds `.meter-snapshot-traffic-v1`, `arcctl meter snapshot --json` appends `"traffic":{"queue_depth":<n>,"observed_at_ms":<ms>}` after the unchanged v1 fields: `traffic.queue.depth`, the number of Traffic entries in state `QUEUED` in daemon state at that time. A script that strictly decodes the earlier CLI output must ignore or remove that key; protocol-1 peers and the desktop still receive the v1 reply.

`job diagnostics` reads last-recorded classification, admission and permit facts without refreshing process liveness. When a decision is recorded it prints `Last recorded decision: <reason>`; with `--json`, a job that received a fair turn additionally carries the top-level `last_recorded_reason`, and every other job's document is unchanged. Its last recorded queue cause can describe an earlier wait rather than a current condition. An unsupported or unavailable diagnostics read leaves those facts unconfirmed.

With a daemon that holds `.traffic-decision-history-v1`, the text output keeps those lines and adds a `Decision history:` block listing every recorded decision of the job in recorded order (index, decision time in Unix ms, kind and reason; a start-rate hold reads `start_rate`), then one current-state line: `Queue position: N of M` while the job is queued, `Queue position: not queued` once it has left the queue, and `Expected schedule: start-rate token at <ms> (Unix ms)` only when a start-rate hold makes the time derivable, otherwise `Expected schedule: unknown`. No other start time is estimated. The position counts queued entries in arrival order, which can differ from the fair-turn order across projects. With `--json` the document gains the one top-level key `decision_history`, which also carries the effective start-rate settings and per-class estimates; every v1 field is unchanged. An older daemon gives the earlier output. Optional desktop job detail presents the supported scheduling and Meter reads; refreshing it does not launch or replay a command.

`cpu_core_seconds` records cumulative user CPU plus system CPU, in CPU core-seconds. Parallel workers can consume more core-seconds than the wall duration. This is CPU used, independent of the host CPU utilization percentage. `run_elapsed.seconds` is the CLI's monotonic interval immediately around its sole native spawn attempt through terminal observation. It includes stopped time and excludes queue wait and post-terminal completion/report traffic. It is never derived by subtracting wall timestamps. Native terminal observation can lag actual exit while the supervisor is handling metadata or scheduling.

`queue_wait` is separate: scheduled jobs use durable QUEUED-to-RESERVED wall timestamps, with their clock and basis identified. Affirmatively measurement-aware lifecycle-only jobs have an established zero with basis `lifecycle_only`. Missing, reversed or legacy queue facts stay null/Unknown; an absent measurement is never converted to zero.

The existing sole waiter captures the owned child's native terminal user/system usage with PID-specific `wait4`. The `native_waited_descendants` scope includes usage propagated through explicit child waits, including short-lived reaped descendants. It excludes unrelated pipeline/process-group peers. It does not establish coverage of escaped, detached or unwaited work; the separate [process-tree report](#process-tree-metering) estimates that work from samples. Generic commands therefore retain Partial quality with `unobserved_descendants` even when they exit successfully. CPU-unavailable reports retain null values and Unknown quality; zero is a valid native reading. Exit 17 and signal termination retain their actual CPU measurements and original command status.

Reports identify the observer and child by PID, process birth token and boot identity, alongside attribution basis, scope, completeness and missing-coverage reasons. Private identity-keyed native ancestry records cover scheduled and lifecycle-only wrappers; inherited environment values alone cannot establish accounting ownership. A verified nested report is `included_in_root` with its canonical root job ID and is non-additive. Uncertain ancestry remains `unverified` and non-additive. Do not sum inclusive nested reports, add samples to a terminal total, or interpret Partial as a complete process-tree total.

`accounting.state` distinguishes a recorded report from Unknown legacy/interrupted/unavailable/not-terminated data, missing records and confirmed expiry. Missing data proves neither expiry nor nonexecution. A read failure or unsupported older daemon returns a static error without inventing a successful summary. Retrying this read cannot repair lost execution accounting by running the command again. The selected-job desktop detail consumes the same typed summary when supported.

After terminal observation the CLI freezes one 500 ms accounting-report deadline. Existing bounded lifecycle completion runs first and consumes that window; a slow completion can leave no report budget. Accounting sends only additive `meter.report` metadata, preserving protocol-1 start/complete payloads. Lost acknowledgements use the same immutable report identity and bytes, with a bounded summary read and identical retry inside the original window. Unsupported peers, outages, conflicts and exhausted budgets do not change child streams, exit status, signals or the number of executions. One accepted summary per job remains immutable and is subject to the SRS 90-day metadata retention policy; client wall time and retries cannot extend retention.

### Process-tree metering

The waited report above cannot see work the wrapper does not wait for. On its own Meter cadence the daemon therefore also samples the process tree of each RUNNING managed job on macOS. The tree starts from the job's recorded child identity (PID, start token and boot identity) and covers the child's process group and its parent-PID descendants, read with `proc_pidinfo` and `proc_pid_rusage`. Each process is revalidated against its own PID, start token and boot identity before it counts, so a process outside the tree, or a recycled PID, is never attributed; a sample is written only while the job is still RUNNING under exactly that child identity. Each sample writes one `resource_samples` row per process: cumulative CPU time, RSS, cumulative disk read and write bytes, `cpu_core_percent` and `attribution_confidence` (`A` for the recorded child, `C`, Estimated, for its descendants). `cpu_core_percent` is the CPU-time growth between two consecutive samples of one process divided by the wall interval, where 100 is one full core; a process's first sample has none.

With a daemon that holds `.meter-job-tree-v1`, `arcctl meter summary --job <JOB_ID> --json` adds the job's tree report under the one top-level key `process_tree` beside the unchanged v1 summary. The value is `null` when no tree was sampled, and an older daemon or a failed optional read leaves the v1 output unchanged. The shape, with placeholders only:

```text
{
  ...the v1 summary fields described above...,
  "process_tree": {
    "schema_version": 1,
    "job_id": "<JOB_ID>",
    "terminal": <true|false>,
    "cpu_core_seconds":              {"value": <f64|null>, "basis": "tree_samples|unobserved"},
    "waited_cpu_core_seconds":       {"value": <f64|null>, "basis": "waited_rusage|unobserved"},
    "root_sampled_cpu_core_seconds": {"value": <f64|null>, "basis": "tree_samples|unobserved"},
    "unwaited_cpu_core_seconds":     {"value": <f64|null>, "basis": "tree_samples|unobserved"},
    "memory_peak_bytes":             {"value": <u64|null>, "basis": "tree_samples|unobserved"},
    "disk_read_bytes":               {"value": <u64|null>, "basis": "tree_samples|unobserved"},
    "disk_write_bytes":              {"value": <u64|null>, "basis": "tree_samples|unobserved"},
    "completeness": "complete|partial|unknown",
    "missing_coverage": ["unobserved_descendants", "native_usage_unavailable"],
    "samples": <u64>,
    "processes": <u64>
  }
}
```

- `cpu_core_seconds` is the job's CPU including descendants it does not wait for: `waited_cpu_core_seconds` (the v1 waited rusage) plus `unwaited_cpu_core_seconds` (the last sampled CPU of descendants no tree process can reap). Until the waited report is recorded the root's last sample, `root_sampled_cpu_core_seconds`, stands in for it, and `missing_coverage` names `native_usage_unavailable`. Its basis is `tree_samples`, an estimate, unlike the waited total.
- `memory_peak_bytes` is `job.memory.peak_bytes`: the highest RSS summed over one sample of the job.
- `disk_read_bytes` and `disk_write_bytes` sum each sampled process's last cumulative reading.
- A value that was not observed is `null` with basis `unobserved`, never 0. A descendant can start and exit between samples. The legacy tree's `complete` label alone cannot exclude that gap; use the separately negotiated quality flags for a conservative value-by-value assessment.
- A read right after the job ends can still show `"terminal": false`: the report becomes terminal on the daemon's next Meter pass, and the waited usage is added once the v1 report is recorded.

`arcctl meter summary --job <JOB_ID> --quality --json` requests the separately advertised `meter.job-tree-quality.v1` operation. Its `process_tree_quality` object has an individual `value`, `availability` and `basis` for each CPU, memory, disk-read and disk-written value. A partial value is a lower bound; an unavailable value is null with a reason. The reply carries its own `process_tree` report from the same read, and the CLI prints that report beside the flags, so a sample published between two reads can never pair one tree's values with another's flags. Sampled CPU, including the total and unwaited values, is partial because an unwaited descendant can run and exit between scans without reaching the waited usage. Sampled memory and disk values are also partial at best. A daemon without the extension leaves the existing job output unchanged, and the CLI falls back to the v1 `meter.job_tree` read. The original `meter.job_tree` request and reply retain their v1 schema and bytes.

`arcctl meter summary --job <JOB_ID> --footprint --json` requests the separately advertised allocated footprint. The start walk precedes a lifecycle-only registration, or follows a committed Traffic grant or unreserved Governor release before its reply lets the child run. The end walk runs after the child exits and before the completion is committed, while the job still holds its Traffic permit or Governor release. If the owner disappears during that walk, recovery binds an unavailable end reading in the same transaction that abandons the job and releases its permit; a late completion cannot replace that reading after a successor changes the directory. An already stored reading is retained. `footprint.end_bytes` is Current Footprint: allocated bytes remaining under the job's working directory at completion. `footprint.delta_bytes` is the signed end-minus-start change, available only when both bounded walks completed; a partial or unavailable walk is labelled. Neither value is derived from `process_tree.disk_write_bytes`, which is cumulative Disk Written. The walk stays on one device and follows no symlinks. Walks run outside the SQLite writer. Only the request whose own commit made a reading due stores it: a completion without a reading is bound as `unavailable` when that write succeeds, while a failed reading write or cancelled grant remains `not_measured`; replays and later requests never substitute a later directory state. Concurrent requests for the same job wait for a pending grant reading.

### Usage summaries

These reads aggregate jobs by registration time in the inclusive start and exclusive end window, split into UTC hour or day buckets:

```sh
arcctl meter summary --by vendor --json
arcctl meter summary --by vendor --from 1767225600000 --to 1767312000000 --bucket hour --json
arcctl meter summary --by project --from 1767225600000 --to 1767312000000 --bucket day --json
arcctl meter summary --by session --from 1767225600000 --to 1767312000000 --bucket hour --json
```

When no bounds or bucket are supplied, the CLI captures the current time once as the exclusive end, uses the preceding 24 hours as the inclusive start, and uses hourly buckets. The reply's `query` contains those actual bounds. If any range option is supplied, all three (`--from`, `--to`, and `--bucket`) are required. Use `--by period` for one group per bucket without a vendor or project key.

A daemon advertising `meter.usage-summary.v2` returns per-value availability and basis for CPU, memory, disk I/O, footprint delta and duration. Tree-sampled CPU is used where available; otherwise waited CPU is used. Both are partial lower bounds. The memory value is the largest per-job peak, while disk values are sums; both are sampled lower bounds, so they are `partial` whenever measured, never `complete`. Nested jobs are counted but their inclusive usage is not added twice. Remote usage is unavailable locally. `vendor: none` means a direct job without a known hook vendor; it is distinct from native-process Unattributed usage. Session groups use a stable, vendor-separated opaque digest; `none` identifies a missing session. Raw session IDs do not cross the wire or enter the database. Older peers receive the unchanged v1 request and reply; session grouping requires v2.

`job.count` includes registered jobs by class and outcome. The per-value `measured_jobs` and `eligible_jobs` counts show how much of a group contributed; a group with no recorded measurement is null with a reason. `job.duration_ms` sums recorded run durations. `arc.hook.overhead_ms` reports the hook's own sum, maximum and job count; a direct job has no hook measurement. Project grouping uses the opaque project key described under [Scheduling](#scheduling).

A daemon holding `.meter-usage-codex-v1` supports the v3 usage summary, which identifies Codex groups. On a newer daemon, older v1/v2 readers see Codex jobs in the legacy `none` group, and a v2 attribution section containing Codex is omitted rather than sending an unknown vendor. A current CLI falls back from v3 through v2 to v1 if the peer no longer supports the newer operation.

When the same daemon also advertises `meter.attribution.v1`, a vendor summary adds `attribution`, separate from the job groups. It describes native current-user process CPU deltas whose measured scan envelopes lie wholly inside the requested window. Do not add these totals to the job totals: their scopes overlap. Proven means the process belonged to a managed job with matching ownership and lease evidence at both reads around the native scan. That ownership label is distinct from the job-tree report's C/Estimated label for a sampled descendant. Estimated groups processes whose revalidated ancestry reaches a supported agent executable; Unattributed contains the remaining processes, never under a vendor or `none`. The ratio is 100 times Unattributed divided by Proven plus Estimated plus Unattributed for the same included intervals. It is unavailable for no interval, a zero total, unresolved or failed coverage, or a gap in the included envelopes. Values can also be partial when individual process readings were skipped.

A lease can be released after the scan's second ownership read and before its aggregate is published. The scan classifies from the two reads; it does not claim that the lease remained held until publication. A later scan after release no longer treats that process as Proven under the released job.

### Sample rollup and retention

On its own schedule (first about 2 s after startup, then every 10 minutes) the daemon rolls raw `resource_samples` older than 72 hours into `resource_rollups` minute, hour and day buckets and deletes those raw rows in the same transaction, so each row counts once. A reserved position in the single writer's FIFO permits retention to progress while clients have requests outstanding without taking a client queue slot. Each pass processes at most 20,000 raw rows; if more remain, bounded follow-up passes yield to queued requests. An unfinished sample sweep retains its partial RSS sum durably until its last row is processed. Migration 0012 registers the persistent partial-sweep table and successor index without replacing objects or pending sums created by an earlier daemon; the migration runs atomically with its history update. A daemon limited to schema version 11 rejects a database already upgraded to version 12; older peers on their own compatible databases retain the negotiated wire behavior. A bucket holds CPU core-seconds and disk bytes written (the growth between consecutive samples of one process), peak RSS (the largest summed RSS of one sample) and the number of distinct jobs; `reclaimed_bytes` stays null until a Sweeper exists. New buckets count each job once across rollup passes. Counts from before migration 0010 retain their existing value with `job_count_completeness: unknown`: historical membership cannot be reconstructed, and a job appearing on both sides of the migration may be counted again. Minute buckets are kept 30 days and hour and day buckets one year (SRS 14.5). The same pass expires stored Meter records on the 90-day policy above. If samples arrive faster than these bounded passes can process them, older rows remain for later passes. The daemon's final runtime report (`ARC_RUNTIME_REPORT`) has a `retention` object counting passes and rolled raw rows. Its loaded counts include only runs during which the admitted client database request count never reached zero; `max_loaded_run_raw_rolled_up` is the most rows rolled in one such uninterrupted run.

The additive `meter.events.latest` IPC operation delivers replaceable Meter state to a consumer carrying its last daemon identity and sequence. The daemon keeps one current snapshot, not a queue per consumer: a delayed poll returns at most one event, the newest snapshot, and reports zero when the cursor is current. A changed daemon identity starts a new sequence. Audit events remain on their durable database routes and are not coalesced into this slot.

Send `{"after":null}` to receive the current event, then send `{"after":{"daemon_instance":<the returned identity>,"sequence":<the returned sequence>}}` on later polls. The result has `pending: 1` and `snapshot` when a newer event is available, or `pending: 0` and a null `snapshot` when the cursor is current. An older daemon returns `UNSUPPORTED_CAPABILITY`.

Windows and full Meter acceptance remain outstanding.

## Timing and protocol errors

Initial preparation begins with a 1,800 ms absolute metadata deadline. Capability probes, initial admission, legacy REGISTER, CLAIM and retries share that deadline, including fallback after an explicitly unsupported Bun, Python or native-tools admission request or a confirmed Traffic bypass. Those fallback paths do not renew the outage budget. The engineering target allows up to 200 ms more for native handoff. Traffic queue polls receive a fresh bounded deadline after each healthy response; time spent waiting in a healthy queue is not an outage. Each transport attempt uses at most 600 ms and checks cancellation at intervals of at most 25 ms. Native tests measure the larger parent-spawn-to-child-handshake interval; host suspension is not a hard real-time guarantee.

DB_BUSY is retryable metadata uncertainty: the response can follow a commit. Exhaustion permits fallback. Other matching protocol-1 error responses reject preparation. Complete malformed, empty, oversized or mismatched replies stop with IPC_ERROR (or PROTOCOL_INCOMPATIBLE for a version mismatch), rather than becoming outage fallback. A disconnected or truncated stream is an outage and may leave tracking uncertain. Invalid local socket configuration stops preparation. Managed ATTACH, COMPLETE and Traffic fallback updates remain bounded best effort.
