import { describe, expect, test } from "bun:test";
import {
  createDesktopClient,
  type DesktopCommand,
  type DesktopInvoke,
  isDaemonHealth,
  isDesktopMetadata,
  isJobLookup,
  isReceived,
  isRecentJobs,
} from "@/bridge/client";
import type { DecisionHistory } from "@/bridge/learning.types";
import { createLearningClient } from "@/bridge/learning-client";
import {
  isDecisionHistory,
  isPolicySwitchState,
  isTrendResult,
  POLICY_SWITCH_KEYS,
  TREND_RANGES,
  trendWindow,
} from "@/bridge/learning-contract";
import {
  isCoreHoursQuery,
  isJobsPerCoreHour,
  isLearningEffect,
} from "@/bridge/learning-effect-contract";
import { isMeterSnapshot } from "@/bridge/meter-contract";
import type { LearnedEvidence } from "@/bridge/policy.types";
import {
  FALLBACK_REASONS,
  isLearnedEvidence,
  LEARNING_REASONS,
} from "@/bridge/policy-contract";
import { isSavingsReport } from "@/bridge/savings-contract";
import {
  isHistoryResult,
  isSweepSwitchKey,
  isSweepSwitchMutation,
  SWEEP_KINDS,
} from "@/bridge/sweep-contract";
import type { CreditLink, JobDetail, JobLookup } from "@/bridge/types";
import fixtures from "./fixtures/bridge.json";
import { registerJobMeterContractCases } from "./fixtures/job-meter-contract-cases";
import { jobMeterReply } from "./fixtures/job-meter-fixture";
import { coreHours, learningEffect } from "./fixtures/learning-effect-fixture";
import {
  meterFixture,
  meterReply,
  sharedMeterSnapshot,
} from "./fixtures/meter-fixture";
import { registerPluginsContractCases } from "./fixtures/plugins-cases";
import { registerPluginsCatalogueInfoContractCases } from "./fixtures/plugins-catalogue-info-cases";
import { registerPluginsSwitchContractCases } from "./fixtures/plugins-switch-cases";
import { registerPolicyContractCases } from "./fixtures/policy-contract-cases";

const A = fixtures.exit_zero.data.job.job_id;
const B = fixtures.exit_seventeen.data.job.job_id;
const clone = <T>(value: T): T => structuredClone(value);
const invokeReply =
  (reply: unknown): DesktopInvoke =>
  async () =>
    reply;
const invalidReply = { code: "invalid_reply", retryable: false };

// Phase 4 contract seam (wave 1): the frozen switch keys, trend buckets,
// learning reasons and evidence shape the Settings and Meter views read.
describe("phase 4 self-tuning bridge contract", () => {
  const DAY = 86_400_000;
  test("the policy switch keys default ON and are distinct from the sweep keys", () => {
    expect(POLICY_SWITCH_KEYS).toEqual([
      "traffic.adaptive",
      "traffic.foreground_priority",
      "traffic.start_rate_control",
      "learning.enabled",
    ]);
    for (const key of POLICY_SWITCH_KEYS) {
      expect(isSweepSwitchKey(key)).toBe(false);
      expect(isPolicySwitchState({ key, enabled: true, revision: 0 })).toBe(
        true,
      );
      // A never-written default is ON, never a guessed OFF.
      expect(isPolicySwitchState({ key, enabled: false, revision: 0 })).toBe(
        false,
      );
    }
  });
  test("trend ranges freeze Hour 60, Day 24, Week 7 and Month 30 UTC buckets", () => {
    expect(
      Object.entries(TREND_RANGES).map(([range, r]) => [
        range,
        r.granularity,
        r.count,
      ]),
    ).toEqual([
      ["hour", "minute", 60],
      ["day", "hour", 24],
      ["week", "day", 7],
      ["month", "day", 30],
    ]);
    const query = { range: "week" as const, end_ms: 30 * DAY + 5 };
    const window = trendWindow(query);
    expect(window).toEqual({ start_ms: 24 * DAY, end_ms: 31 * DAY });
    const buckets = Array.from({ length: 7 }, (_, i) => ({
      start_ms: 24 * DAY + i * DAY,
      cpu_core_seconds: null,
      peak_rss_bytes: null,
      disk_write_bytes: null,
      job_count: null,
    }));
    const reply = {
      schema_version: 1,
      query,
      granularity: "day",
      bucket_ms: DAY,
      ...window,
      buckets,
    };
    expect(isTrendResult(reply, query)).toBe(true);
    expect(isTrendResult({ ...reply, buckets: buckets.slice(1) }, query)).toBe(
      false,
    );
  });
  test("learning reasons and evidence are the frozen vocabulary", async () => {
    expect(LEARNING_REASONS).toHaveLength(15);
    expect(FALLBACK_REASONS).toHaveLength(5);
    const evidence: LearnedEvidence = {
      policy_version: "arc-l1-learning-v1",
      signature: "BUILD|GRADLE|-|macos-aarch64",
      sample_count: 6,
      confidence_permille: 900,
      estimate_memory_bytes: null,
      p95_memory_bytes: 1024,
      estimate_cpu_millis: null,
      reservation_memory_before_bytes: null,
      reservation_memory_after_bytes: null,
      reservation_cpu_before_millis: null,
      reservation_cpu_after_millis: null,
      window_before: 2,
      window_after: 1,
      fallback_reason: null,
      pressure: "warning",
    };
    expect(isLearnedEvidence(evidence)).toBe(true);
    expect(isLearnedEvidence({ ...evidence, vendor: "codex" })).toBe(false);
    // Optional learning-and-foreground fields are accepted only when valid.
    const timed = {
      ...evidence,
      expected_completion_at_ms: 20,
      waiting_start_at_ms: 30,
      estimate_basis: "static",
      host_profile: { logical_cores: 8, memory_bytes: 2 ** 34 },
    };
    expect(isLearnedEvidence(timed)).toBe(true);
    expect(isLearnedEvidence({ ...timed, estimate_basis: "guess" })).toBe(
      false,
    );
    expect(
      isLearnedEvidence({
        ...evidence,
        exploration_budget_before: 1,
        exploration_budget_after: 2,
      }),
    ).toBe(false);
    const history: DecisionHistory = {
      schema_version: 1,
      job_id: A,
      decisions: [
        {
          index: 1,
          decided_at_ms: 1,
          kind: "wait",
          reason: "window_shrunk",
          evidence,
        },
      ],
      queue_position: null,
      expected_schedule_ms: null,
    };
    expect(isDecisionHistory(history, A)).toBe(true);
    const client = createLearningClient(async () => ({
      data: history,
      received_at_ms: 1,
    }));
    expect((await client.decisionHistory(A)).data).toEqual(history);
  });
  // Phase 4 Lane C (MTR-011): a trend reply is valid only as its own frozen
  // window; a gap is null, a value is never negative or misplaced.
  test("trend replies of all four ranges validate with null gaps and reject misplaced or negative buckets", () => {
    const end_ms = Date.UTC(2026, 10, 30, 12, 34, 56);
    for (const [range, spec] of Object.entries(TREND_RANGES)) {
      const query = { range: range as keyof typeof TREND_RANGES, end_ms };
      const window = trendWindow(query);
      if (!window) throw new Error(range);
      expect(window.end_ms % spec.bucketMs).toBe(0);
      expect(window.end_ms - window.start_ms).toBe(spec.count * spec.bucketMs);
      const buckets = Array.from({ length: spec.count }, (_, i) => ({
        start_ms: window.start_ms + i * spec.bucketMs,
        cpu_core_seconds: i === 0 ? 1.5 : null,
        peak_rss_bytes: i === 0 ? 4096 : null,
        disk_write_bytes: null,
        job_count: i === 0 ? 2 : null,
      }));
      const reply = {
        schema_version: 1,
        query,
        granularity: spec.granularity,
        bucket_ms: spec.bucketMs,
        ...window,
        buckets,
      };
      expect(isTrendResult(reply, query)).toBe(true);
      const swapped = [buckets[1], buckets[0], ...buckets.slice(2)];
      expect(isTrendResult({ ...reply, buckets: swapped }, query)).toBe(false);
      expect(
        isTrendResult(
          {
            ...reply,
            buckets: [
              { ...buckets[0], cpu_core_seconds: -1 },
              ...buckets.slice(1),
            ],
          },
          query,
        ),
      ).toBe(false);
      expect(
        isTrendResult(
          { ...reply, query: { ...query, end_ms: end_ms + 1 } },
          query,
        ),
      ).toBe(false);
    }
  });
});

describe("owned-resources sweep kinds", () => {
  const entry = (kind: string, masked_path: string) => ({
    kind,
    resource_type: `${kind}_fixture`,
    catalogue_class: "c",
    masked_path,
    state: "VERIFIED",
    last_activity_evidence: "e",
    estimated: false,
    attempt_count: 0,
    updated_at_ms: 1,
  });

  test("a mixed-kind history reply keeps its project rows and every new kind", () => {
    const entries = [
      entry("project", "~/work/app/target"),
      entry("worktree", "~/work/app-wt"),
      entry("docker", "docker"),
      entry("browser", "~/…/profiles/p1"),
      entry("process", "pid 42"),
      entry("conversation", "~/…/projects/s1.jsonl"),
      entry("cache", "~/work/app/.next"),
      entry("project", "~/work/lib/target"),
    ];
    const reply = { entries };
    expect(isHistoryResult(reply, {})).toBe(true);
    if (!isHistoryResult(reply, {})) throw new Error("rejected");
    expect(
      reply.entries
        .filter((e) => e.kind === "project")
        .map((e) => e.masked_path),
    ).toEqual(["~/work/app/target", "~/work/lib/target"]);
    expect(reply.entries.map((e) => e.kind)).toEqual([
      "project",
      "worktree",
      "docker",
      "browser",
      "process",
      "conversation",
      "cache",
      "project",
    ]);
    expect(
      isHistoryResult({ entries: entries.slice(1, 2) }, { kind: "worktree" }),
    ).toBe(true);
    expect(isHistoryResult(reply, { kind: "project" })).toBe(false);
    expect(isHistoryResult({ entries: [entry("trash", "~/c")] }, {})).toBe(
      false,
    );
    expect(
      isHistoryResult({ entries: entries.slice(5, 7) }, { kind: "cache" }),
    ).toBe(false);
    expect(
      isHistoryResult({ entries: entries.slice(6, 7) }, { kind: "cache" }),
    ).toBe(true);
    expect([...SWEEP_KINDS]).toEqual([
      "project",
      "docker",
      "worktree",
      "browser",
      "process",
      "conversation",
      "cache",
    ]);
    for (const key of [
      "sweeper.worktrees",
      "sweeper.browsers",
      "sweeper.processes",
      "sweeper.conversations",
      "sweeper.cache",
      "sweeper.shared_cache",
      "sweeper.disk_pressure",
    ]) {
      expect(isSweepSwitchKey(key)).toBe(true);
    }
  });
});

// AT-GUI-03: the Sweeper switch panel shows the daemon's reason, so a
// refusal reply is accepted only with a reason that belongs to its status.
describe("sweep switch refusal replies", () => {
  const request = {
    key: "sweeper.docker" as const,
    enabled: false,
    expected_revision: Number.MAX_SAFE_INTEGER,
    mutation_id: `${Number.MAX_SAFE_INTEGER}-${"0".repeat(32)}`,
  };
  const reply = (status: string, reason: unknown) => ({
    status,
    mutation_id: request.mutation_id,
    switch: {
      key: "sweeper.docker",
      enabled: true,
      revision: Number.MAX_SAFE_INTEGER,
      updated_at_ms: 1_780_000_000_000,
    },
    reason,
  });
  test("each refusal status accepts only its own reasons", () => {
    for (const reason of ["REVISION_EXHAUSTED", "RECEIPT_CAPACITY"]) {
      expect(isSweepSwitchMutation(reply("REJECTED", reason), request)).toBe(
        true,
      );
      expect(isSweepSwitchMutation(reply("CONFLICT", reason), request)).toBe(
        false,
      );
    }
    for (const reason of ["REVISION_CONFLICT", "MUTATION_ID_CONFLICT"]) {
      expect(isSweepSwitchMutation(reply("CONFLICT", reason), request)).toBe(
        true,
      );
      expect(isSweepSwitchMutation(reply("REJECTED", reason), request)).toBe(
        false,
      );
    }
    for (const reason of ["", "THE_SWITCH_CHANGED", 7, undefined]) {
      expect(isSweepSwitchMutation(reply("REJECTED", reason), request)).toBe(
        false,
      );
    }
  });
});

describe("delivered production protocol-1 bridge contract", () => {
  registerJobMeterContractCases();
  registerPolicyContractCases();
  registerPluginsContractCases();
  registerPluginsSwitchContractCases();
  registerPluginsCatalogueInfoContractCases();
  test("shared synthetic golden cases validate the exact Rust/TypeScript wire shapes", () => {
    expect(isReceived(fixtures.health, isDaemonHealth)).toBe(true);
    expect(isReceived(fixtures.recent, isRecentJobs)).toBe(true);
    for (const lookup of [
      fixtures.exit_zero,
      fixtures.exit_seventeen,
      fixtures.unknown,
      fixtures.not_found,
    ]) {
      expect(
        isReceived(lookup, (value): value is JobLookup => isJobLookup(value)),
      ).toBe(true);
    }
    expect(isDesktopMetadata(fixtures.metadata)).toBe(true);
    expect((fixtures.exit_zero.data.job.outcome as { code: number }).code).toBe(
      0,
    );
    expect(fixtures.exit_seventeen.data.job.outcome.code).toBe(17);
    expect(fixtures.unknown.data.job.outcome).toBeNull();
  });

  test("the five data commands and snake_case selected-ID argument stay fixed", async () => {
    const calls: {
      command: DesktopCommand;
      args: Parameters<DesktopInvoke>[1];
    }[] = [];
    const client = createDesktopClient(async (command, args) => {
      calls.push({ command, args });
      return command === "meter_summary"
        ? jobMeterReply()
        : command === "meter_snapshot"
          ? meterReply()
          : command === "daemon_health"
            ? fixtures.health
            : command === "recent_jobs"
              ? fixtures.recent
              : fixtures.exit_zero;
    });
    expect<unknown>(await client.daemonHealth()).toEqual(fixtures.health);
    expect<unknown>(await client.recentJobs()).toEqual(fixtures.recent);
    expect<unknown>(await client.jobById(A)).toEqual(fixtures.exit_zero);
    expect<unknown>(await client.meterSnapshot()).toEqual(meterReply());
    expect<unknown>(await client.meterSummary(A)).toEqual(jobMeterReply());
    expect(calls).toEqual([
      { command: "daemon_health", args: undefined },
      { command: "recent_jobs", args: undefined },
      { command: "job_by_id", args: { job_id: A } },
      { command: "meter_snapshot", args: undefined },
      { command: "meter_summary", args: { job_id: A } },
    ]);
    expect("execute" in client).toBe(false);
    expect("stopDaemon" in client).toBe(false);
  });

  test("Meter projection consumes the shared Rust golden without widening health", () => {
    expect(isMeterSnapshot(sharedMeterSnapshot())).toBe(true);
    expect(isMeterSnapshot(meterFixture())).toBe(true);
    expect(
      isDaemonHealth({ ...fixtures.health.data, meter: meterFixture() }),
    ).toBe(false);
  });

  test("Meter rejects malformed units, tags, bounds, object trees and inconsistent windows", async () => {
    const s = meterFixture(),
      h = s.host,
      d = s.daemon,
      f = h.filesystem;
    const cases: unknown[] = [
      [],
      null,
      { ...s, schema_version: 2 },
      { ...s, unknown: true },
      { ...s, sequence: 0 },
      { ...s, age_ms: Number.MAX_SAFE_INTEGER },
      { ...s, sampled_at_ms: -1 },
      { ...s, sampled_at_ms: undefined },
      { ...s, sampled_monotonic_ms: 0.5 },
      { ...s, daemon_instance: { ...s.daemon_instance, pid: 0 } },
      { ...s, daemon_instance: { ...s.daemon_instance, start_token: "01" } },
      {
        ...s,
        daemon_instance: {
          ...s.daemon_instance,
          start_token: "18446744073709551616",
        },
      },
      { ...s, daemon_instance: { ...s.daemon_instance, boot_id: "arbitrary" } },
      {
        ...s,
        cadence: { mode: "idle", interval_ms: 1000, stale_after_ms: 3000 },
      },
      { ...s, cadence: { ...s.cadence, stale_after_ms: 10_000 } },
      ...[
        { ...h.cpu_utilization, unit: "bytes" },
        { ...h.cpu_utilization, provenance: "native" },
        { ...h.cpu_utilization, observed_monotonic_ms: 30_001 },
        { ...h.cpu_utilization, reading: { availability: "available" } },
        {
          ...h.cpu_utilization,
          reading: { availability: "available", value: 101 },
        },
        {
          ...h.cpu_utilization,
          reading: { availability: "available", value: NaN },
        },
        {
          ...h.cpu_utilization,
          reading: { availability: "unsupported", value: 0 },
        },
        {
          ...h.cpu_utilization,
          reading: { availability: "failed", diagnostic: "x".repeat(129) },
        },
        {
          ...h.cpu_utilization,
          reading: { availability: "failed", diagnostic: "private\nvalue" },
        },
        {
          ...h.cpu_utilization,
          reading: { availability: "failed", diagnostic: "\uD800" },
        },
        { ...h.cpu_utilization, private: "x".repeat(20_000) },
      ].map((cpu_utilization) => ({ ...s, host: { ...h, cpu_utilization } })),
      { ...s, host: { ...h, cpu_interval: null } },
      {
        ...s,
        host: { ...h, cpu_interval: { ...h.cpu_interval, elapsed_ms: 0 } },
      },
      {
        ...s,
        host: { ...h, cpu_interval: { ...h.cpu_interval, elapsed_ms: 1000 } },
      },
      {
        ...s,
        host: {
          ...h,
          cpu_interval: { ...h.cpu_interval, normalization: "one_core" },
        },
      },
      {
        ...s,
        host: {
          ...h,
          cpu_interval: { ...h.cpu_interval, logical_cpu_count: 0 },
        },
      },
      {
        ...s,
        host: {
          ...h,
          memory_pressure: {
            ...h.memory_pressure,
            reading: { availability: "first_interval" },
          },
        },
      },
      {
        ...s,
        host: {
          ...h,
          memory_available_bytes: {
            ...h.memory_available_bytes,
            reading: {
              availability: "available",
              value: Number.MAX_SAFE_INTEGER + 1,
            },
          },
        },
      },
      { ...s, host: { ...h, filesystem: { ...f, identity: null } } },
      {
        ...s,
        host: {
          ...h,
          filesystem: { ...f, identity: { ...f.identity, is_local: false } },
        },
      },
      {
        ...s,
        host: {
          ...h,
          filesystem: { ...f, identity: { ...f.identity, path: "relative" } },
        },
      },
      {
        ...s,
        host: {
          ...h,
          filesystem: {
            ...f,
            identity: { ...f.identity, path: `/${"한".repeat(400)}` },
          },
        },
      },
      {
        ...s,
        host: {
          ...h,
          filesystem: {
            ...f,
            capacity_bytes: {
              ...f.capacity_bytes,
              reading: { availability: "available", value: 1 },
            },
          },
        },
      },
      {
        ...s,
        host: {
          ...h,
          filesystem: {
            ...f,
            pressure: {
              ...f.pressure,
              reading: { availability: "available", value: "critical" },
            },
          },
        },
      },
      { ...s, daemon: { ...d, cpu_accounting: "job" } },
      {
        ...s,
        daemon: {
          ...d,
          observed_peak_rss_bytes: {
            ...d.observed_peak_rss_bytes,
            reading: { availability: "available", value: 0 },
          },
        },
      },
      { ...s, daemon: { ...d, peak_observation_started_monotonic_ms: 30_001 } },
      { ...s, host: Object.values(h) },
    ];
    for (const data of cases) {
      expect(isMeterSnapshot(data)).toBe(false);
      await expect(
        createDesktopClient(
          invokeReply({ data, received_at_ms: fixtures.clock_ms }),
        ).meterSnapshot(),
      ).rejects.toEqual(invalidReply);
    }
  });

  test("health accepts each derived sweeper state and nothing else", async () => {
    for (const sweeper of ["off", "on", "scan_only"] as const) {
      const data = { ...fixtures.health.data, sweeper };
      const client = createDesktopClient(
        invokeReply({ ...fixtures.health, data }),
      );
      expect((await client.daemonHealth()).data.sweeper).toBe(sweeper);
    }
  });

  test("health requires protocol 1 and supplies no substitute metric fields", async () => {
    for (const data of [
      { ...fixtures.health.data, protocol_version: 2 },
      { ...fixtures.health.data, daemon: "stopped" },
      { ...fixtures.health.data, sweeper: "maybe" },
      { ...fixtures.health.data, cpu: 0 },
      [],
      null,
    ]) {
      const client = createDesktopClient(
        invokeReply({ ...fixtures.health, data }),
      );
      await expect(client.daemonHealth()).rejects.toEqual(invalidReply);
    }
  });

  test("recent page bounds, uniqueness, timestamps and last-known liveness are enforced", async () => {
    const summary = fixtures.recent.data.jobs[0];
    if (!summary) throw new Error("Missing golden summary");
    for (const data of [
      {
        ...fixtures.recent.data,
        jobs: Array.from({ length: 51 }, (_, i) => ({
          ...summary,
          job_id: i.toString(16).padStart(32, "0"),
        })),
      },
      { ...fixtures.recent.data, jobs: [summary, summary] },
      { ...fixtures.recent.data, limit: 500 },
      { ...fixtures.recent.data, liveness_fresh: true },
      { ...fixtures.recent.data, observed_at_ms: -1 },
      {
        ...fixtures.recent.data,
        jobs: [{ ...summary, updated_at_ms: summary.registered_at_ms - 1 }],
      },
    ])
      await expect(
        createDesktopClient(
          invokeReply({ ...fixtures.recent, data }),
        ).recentJobs(),
      ).rejects.toEqual(invalidReply);
  });

  test("invalid job IDs are rejected before native I/O and a mismatched found ID is invalid", async () => {
    let calls = 0;
    const client = createDesktopClient(async () => {
      calls++;
      return fixtures.exit_seventeen;
    });
    for (const id of [
      "",
      "../socket",
      "A".repeat(32),
      "a".repeat(31),
      "a".repeat(33),
    ]) {
      await expect(client.jobById(id)).rejects.toEqual({
        code: "invalid_request",
        retryable: false,
      });
    }
    expect(calls).toBe(0);
    await expect(client.jobById(A)).rejects.toEqual(invalidReply);
    expect(calls).toBe(1);
    expect<unknown>(await client.jobById(B)).toEqual(fixtures.exit_seventeen);
  });

  test("safe-integer receipts, explicit nullable fields and terminal phase/outcome consistency are required", async () => {
    for (const received_at_ms of [
      Number.NaN,
      Number.POSITIVE_INFINITY,
      Number.MAX_SAFE_INTEGER + 1,
      1.5,
      -1,
      null,
    ]) {
      await expect(
        createDesktopClient(
          invokeReply({ ...fixtures.health, received_at_ms }),
        ).daemonHealth(),
      ).rejects.toEqual(invalidReply);
    }
    const job = clone(fixtures.exit_zero.data.job) as JobDetail;
    const missingOutcome: Partial<JobDetail> = { ...job };
    delete missingOutcome.outcome;
    const missingLaunch: Partial<JobDetail> = { ...job };
    delete missingLaunch.launch_claimed_at_ms;
    const cases: unknown[] = [
      missingOutcome,
      missingLaunch,
      { ...job, outcome: null },
      { ...job, completed_at_ms: null },
      { ...job, phase: "SUCCESS" },
      { ...job, revision: 0 },
      { ...job, outcome: { kind: "EXITED", code: 256 } },
      { ...job, outcome: { kind: "EXITED", code: 0.5 } },
      { ...job, observation: { ...job.observation, reason: "NONE" } },
      { ...job, registered_at_ms: job.updated_at_ms + 1 },
    ];
    for (const value of cases) {
      const reply = {
        ...fixtures.exit_zero,
        data: { kind: "found", job: value },
      };
      await expect(
        createDesktopClient(invokeReply(reply)).jobById(A),
      ).rejects.toEqual(invalidReply);
    }
  });

  test("unsupported result kinds and metadata with invented/missing fields are rejected", async () => {
    await expect(
      createDesktopClient(invokeReply(fixtures.recent)).jobById(A),
    ).rejects.toEqual(invalidReply);
    for (const metadata of [
      { ...fixtures.metadata, build_commit: "a9e7a315" },
      { ...fixtures.metadata, product_name: "Agent Valley" },
      { ...fixtures.metadata, version: "" },
      { ...fixtures.metadata, architecture: "" },
      { ...fixtures.metadata, license: undefined },
    ])
      await expect(
        createDesktopClient(invokeReply(metadata)).desktopMetadata(),
      ).rejects.toEqual(invalidReply);
  });

  test("opener and lifecycle expose exactly the three enums and local unit-returning commands", async () => {
    const calls: {
      command: DesktopCommand;
      args: Parameters<DesktopInvoke>[1];
    }[] = [];
    const client = createDesktopClient(async (command, args) => {
      calls.push({ command, args });
      return null;
    });
    for (const link of ["github", "linkedin", "oma"] as const)
      await client.openCreditLink(link);
    await client.openDashboard();
    await client.hideDashboard();
    await client.quitDesktop();
    expect(calls).toEqual([
      { command: "open_credit_link", args: { link: "github" } },
      { command: "open_credit_link", args: { link: "linkedin" } },
      { command: "open_credit_link", args: { link: "oma" } },
      { command: "open_dashboard", args: undefined },
      { command: "hide_dashboard", args: undefined },
      { command: "quit_desktop", args: undefined },
    ]);
    await expect(
      client.openCreditLink("https://other.example" as CreditLink),
    ).rejects.toEqual({ code: "invalid_request", retryable: false });
    expect(calls).toHaveLength(6);
    await expect(
      createDesktopClient(invokeReply({ status: "ok" })).quitDesktop(),
    ).rejects.toEqual(invalidReply);
  });

  test("rejected native values retain safe error codes and drop raw diagnostics", async () => {
    const known = createDesktopClient(async () => {
      throw fixtures.error;
    });
    await expect(known.daemonHealth()).rejects.toEqual(fixtures.error);
    const raw = createDesktopClient(async () => {
      throw { code: "unavailable", retryable: true, message: "SECRET" };
    });
    await expect(raw.daemonHealth()).rejects.toEqual({
      code: "local",
      retryable: false,
    });
  });
});

// Phase 4 learning and foreground, Lane C: the reply validators of
// meter_jobs_per_core_hour (MTR-017) and meter_learning_effect (POL-013,
// MTR-016). The estimate is its own type: the measured SavingsReport
// validator never accepts it.
describe("learning effect bridge contract", () => {
  const query = { range: "day" as const, end_ms: 1_780_000_000_123 };

  test("jobs per core-hour is exact, and zero or unknown core-hours is null, never Infinity or 0", () => {
    expect(isCoreHoursQuery(query)).toBe(true);
    expect(isCoreHoursQuery({ ...query, extra: 1 })).toBe(false);
    expect(isCoreHoursQuery({ range: "year", end_ms: 1 })).toBe(false);
    expect(isJobsPerCoreHour(coreHours(query), query)).toBe(true);
    // The ratio must be measured_jobs / core-hours.
    expect(
      isJobsPerCoreHour(coreHours(query, { jobs_per_core_hour: 1.4 }), query),
    ).toBe(false);
    const zero = { cpu_core_hours: 0, jobs_per_core_hour: null };
    expect(isJobsPerCoreHour(coreHours(query, zero), query)).toBe(true);
    for (const ratio of [Number.POSITIVE_INFINITY, 0])
      expect(
        isJobsPerCoreHour(
          coreHours(query, { cpu_core_hours: 0, jobs_per_core_hour: ratio }),
          query,
        ),
      ).toBe(false);
    const unknown = {
      measured_jobs: 0,
      cpu_core_hours: null,
      jobs_per_core_hour: null,
    };
    expect(isJobsPerCoreHour(coreHours(query, unknown), query)).toBe(true);
    // A reply for another window or with more measured than completed jobs.
    expect(
      isJobsPerCoreHour(coreHours(query), {
        ...query,
        end_ms: query.end_ms + 3_600_000,
      }),
    ).toBe(false);
    expect(
      isJobsPerCoreHour(
        coreHours(query, { measured_jobs: 6, jobs_per_core_hour: 3 }),
        query,
      ),
    ).toBe(false);
  });

  test("the learning effect carries five ordered metrics with sample counts and an Estimated estimate", () => {
    expect(isLearningEffect(learningEffect())).toBe(true);
    const reordered = learningEffect();
    reordered.before_after.metrics.reverse();
    expect(isLearningEffect(reordered)).toBe(false);
    // A value never stands without samples.
    const unsampled = learningEffect();
    const first = unsampled.before_after.metrics[0];
    if (first) first.before = { value: 0, sample_count: 0 };
    expect(isLearningEffect(unsampled)).toBe(false);
    // A policy-version split names its version; an activation never does.
    const split = learningEffect();
    split.before_after.split = {
      kind: "policy_version",
      at_ms: 1,
      policy_version_id: null,
    };
    expect(isLearningEffect(split)).toBe(false);
    // An unavailable estimate has no values.
    const unavailable = learningEffect();
    unavailable.savings_estimate.unavailable_reason = "no_learned_samples";
    expect(isLearningEffect(unavailable)).toBe(false);
    unavailable.savings_estimate.values = [];
    expect(isLearningEffect(unavailable)).toBe(true);
  });

  test("the estimate is always labelled Estimated and never validates as a measured SavingsReport", () => {
    const reply = learningEffect();
    expect(reply.savings_estimate.label).toBe("Estimated");
    expect(isSavingsReport(reply.savings_estimate)).toBe(false);
    expect(isSavingsReport(reply)).toBe(false);
    for (const label of ["Measured", "measured", ""]) {
      const relabelled = {
        ...reply,
        savings_estimate: { ...reply.savings_estimate, label },
      };
      expect(isLearningEffect(relabelled)).toBe(false);
    }
    const claimed = {
      ...reply,
      savings_estimate: { ...reply.savings_estimate, measured: true },
    };
    expect(isLearningEffect(claimed)).toBe(false);
  });
});
