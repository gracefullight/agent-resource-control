import { afterEach, describe, expect, test } from "bun:test";
import {
  createDesktopClient,
  isJobDetail,
  isRecentJobs,
} from "../src/bridge/client";
import { createLearningClient } from "../src/bridge/learning-client";
import {
  createLearningEffectClient,
  type LearningEffectCommand,
} from "../src/bridge/learning-effect-client";
import type {
  ActivityEntry,
  DockerStatus,
  DockerUnavailableReason,
  HistoryResult,
} from "../src/bridge/sweep.types";
import { createSweepClient } from "../src/bridge/sweep-client";
import {
  syncTrayLabels,
  type TrayInvoke,
  trayLabels,
} from "../src/bridge/tray-labels-client";
import type {
  CreditLink,
  DaemonHealth,
  JobDetail,
  Received,
} from "../src/bridge/types";
import { initializeLocale } from "../src/locale/active-locale";
import { jobMeterFixture, jobMeterReply } from "./fixtures/job-meter-fixture";
import { coreHours, learningEffect } from "./fixtures/learning-effect-fixture";
import {
  memoryJob,
  memoryPolicy,
  policyReply,
} from "./fixtures/memory-policy-fixture";
import { meterReply } from "./fixtures/meter-fixture";
import { registerPluginsCatalogueInfoClientCases } from "./fixtures/plugins-catalogue-info-cases";
import { registerPluginsSwitchClientCases } from "./fixtures/plugins-switch-cases";

const JOB_A = "0000000000000000000000000000000a";
const JOB_B = "0000000000000000000000000000000b";
const detail: JobDetail = {
  job_id: JOB_A,
  phase: "COMPLETED",
  reason: "OBSERVED_EXIT",
  observation: {
    target: "CHILD",
    status: "MISSING",
    observed_at_ms: 1300,
    reason: "OBSERVED_EXIT",
  },
  outcome: { kind: "EXITED", code: 17 },
  registered_at_ms: 1000,
  launch_claimed_at_ms: 1100,
  completed_at_ms: 1200,
  updated_at_ms: 1300,
  revision: 3,
};

describe("fixed desktop invoke boundary", () => {
  registerPluginsSwitchClientCases();
  registerPluginsCatalogueInfoClientCases();
  // Phase 4 Lane C (AT-GUI-02, MTR-011, MTR-013): the learning client uses
  // only its fixed registered commands and validates inputs before any I/O.
  test("policy switches, Meter trend and decision history use fixed commands and reject invalid input before I/O", async () => {
    const calls: [string, unknown][] = [];
    let reply: unknown = null;
    const client = createLearningClient(async (command, args) => {
      calls.push([command, args]);
      return reply;
    });
    reply = {
      data: { switch: { key: "learning.enabled", enabled: true, revision: 0 } },
      received_at_ms: 1,
    };
    expect(
      (await client.getSwitch("learning.enabled")).data.switch.enabled,
    ).toBe(true);
    const request = {
      key: "learning.enabled" as const,
      enabled: false,
      expected_revision: 0,
      mutation_id: `0-${"a".repeat(32)}`,
    };
    // A COMMITTED reply that does not carry the requested value is invalid,
    // so the switch can never show an unacknowledged value.
    reply = {
      data: {
        status: "COMMITTED",
        mutation_id: request.mutation_id,
        switch: {
          key: "learning.enabled",
          enabled: true,
          revision: 1,
          updated_at_ms: 1,
        },
        changed: true,
        replayed: false,
      },
      received_at_ms: 1,
    };
    await expect(client.setSwitch(request)).rejects.toEqual({
      code: "invalid_reply",
      retryable: false,
    });
    // A trend reply one bucket short is rejected.
    const DAY = 86_400_000;
    const query = { range: "week" as const, end_ms: 30 * DAY };
    reply = {
      data: {
        schema_version: 1,
        query,
        granularity: "day",
        bucket_ms: DAY,
        start_ms: 23 * DAY,
        end_ms: 30 * DAY,
        buckets: Array.from({ length: 6 }, (_, i) => ({
          start_ms: 23 * DAY + i * DAY,
          cpu_core_seconds: null,
          peak_rss_bytes: null,
          disk_write_bytes: null,
          job_count: null,
        })),
      },
      received_at_ms: 1,
    };
    await expect(client.trend(query)).rejects.toEqual({
      code: "invalid_reply",
      retryable: false,
    });
    expect(calls.map(([command]) => command)).toEqual([
      "policy_switch_get",
      "policy_switch_set",
      "meter_trend",
    ]);
    expect(calls[2]?.[1]).toEqual({ query });
    // Invalid input never reaches the bridge.
    await expect(
      client.getSwitch("sweeper.enabled" as never),
    ).rejects.toMatchObject({ code: "invalid_request" });
    await expect(client.decisionHistory("not-a-job")).rejects.toMatchObject({
      code: "invalid_request",
    });
    await expect(
      client.trend({ range: "year" as never, end_ms: 1 }),
    ).rejects.toMatchObject({ code: "invalid_request" });
    expect(calls).toHaveLength(3);
  });
  test("policy adds correlated strict reads without changing legacy job lookups", async () => {
    const client = createDesktopClient(async (command) =>
      command === "policy_current"
        ? policyReply(memoryPolicy())
        : command === "policy_job"
          ? policyReply(memoryJob(JOB_A))
          : { data: { kind: "found", job: detail }, received_at_ms: 2000 },
    );
    expect((await client.policyCurrent()).data.mode).toBe("memory_hold");
    expect((await client.policyJob(JOB_A)).data.last_decision?.reason).toBe(
      "memory_pressure",
    );
    expect((await client.jobById(JOB_A)).data).toEqual({
      kind: "found",
      job: detail,
    });
  });
  test("job Meter uses a fixed correlated read, validates IDs before I/O and normalizes private failures", async () => {
    const calls: unknown[] = [];
    const client = createDesktopClient(async (command, args) => {
      calls.push([command, args]);
      return jobMeterReply(jobMeterFixture(JOB_A));
    });
    expect(await client.meterSummary(JOB_A)).toEqual(
      jobMeterReply(jobMeterFixture(JOB_A)),
    );
    expect(calls).toEqual([["meter_summary", { job_id: JOB_A }]]);
    await expect(client.meterSummary("A".repeat(32))).rejects.toEqual({
      code: "invalid_request",
      retryable: false,
    });
    expect(calls).toHaveLength(1);
    await expect(client.meterSummary(JOB_B)).rejects.toEqual({
      code: "invalid_reply",
      retryable: false,
    });
    for (const failure of [
      { code: "unsupported", retryable: false },
      { code: "unavailable", retryable: true },
    ])
      await expect(
        createDesktopClient(async () => {
          throw failure;
        }).meterSummary(JOB_A),
      ).rejects.toEqual(failure);
    await expect(
      createDesktopClient(async () => {
        throw new Error("PRIVATE_SENTINEL");
      }).meterSummary(JOB_A),
    ).rejects.toEqual({ code: "local", retryable: false });
  });
  test("Meter is a fixed argument-free read and preserves scoped unsupported/unavailable errors", async () => {
    const calls: unknown[] = [];
    const reply = meterReply();
    const client = createDesktopClient(async (command, args) => {
      calls.push([command, args]);
      return reply;
    });
    expect(await client.meterSnapshot()).toEqual(reply);
    expect(calls).toEqual([["meter_snapshot", undefined]]);
    for (const error of [
      { code: "unsupported", retryable: false },
      { code: "unavailable", retryable: true },
    ] as const)
      await expect(
        createDesktopClient(async () => {
          throw error;
        }).meterSnapshot(),
      ).rejects.toEqual(error);
    await expect(
      createDesktopClient(async () => {
        throw "raw-private-diagnostic";
      }).meterSnapshot(),
    ).rejects.toEqual({ code: "local", retryable: false });
  });
  test("uses the fixed health command and preserves a separate receipt time", async () => {
    const calls: unknown[] = [];
    const reply = {
      data: { daemon: "running", protocol_version: 1, sweeper: "off" },
      received_at_ms: 1500,
    } satisfies Received<DaemonHealth>;
    const client = createDesktopClient(async (command, args) => {
      calls.push([command, args]);
      return reply;
    });
    expect(await client.daemonHealth()).toEqual(reply);
    expect(calls).toEqual([["daemon_health", undefined]]);
  });

  test("selects by exact snake_case ID and retains recorded exit 17", async () => {
    const calls: unknown[] = [];
    const client = createDesktopClient(async (command, args) => {
      calls.push([command, args]);
      return { data: { kind: "found", job: detail }, received_at_ms: 1500 };
    });
    const reply = await client.jobById(JOB_A);
    expect(calls).toEqual([["job_by_id", { job_id: JOB_A }]]);
    expect(reply.data).toEqual({ kind: "found", job: detail });
  });

  test("rejects a different selected ID before the UI can replace its detail", async () => {
    const client = createDesktopClient(async () => ({
      data: { kind: "found", job: { ...detail, job_id: JOB_B } },
      received_at_ms: 1500,
    }));
    await expect(client.jobById(JOB_A)).rejects.toEqual({
      code: "invalid_reply",
      retryable: false,
    });
  });

  test("rejects unsafe receipts, wrong protocol and extra private fields", async () => {
    for (const reply of [
      {
        data: { daemon: "running", protocol_version: 1, sweeper: "off" },
        received_at_ms: Number.MAX_SAFE_INTEGER + 1,
      },
      {
        data: { daemon: "running", protocol_version: 2, sweeper: "off" },
        received_at_ms: 1500,
      },
      {
        data: {
          daemon: "running",
          protocol_version: 1,
          sweeper: "off",
          command: "private-sentinel",
        },
        received_at_ms: 1500,
      },
    ]) {
      await expect(
        createDesktopClient(async () => reply).daemonHealth(),
      ).rejects.toEqual({ code: "invalid_reply", retryable: false });
    }
  });

  test("does not expose raw rejected diagnostics", async () => {
    const client = createDesktopClient(async () => {
      throw new Error("private-command-path-sentinel");
    });
    await expect(client.daemonHealth()).rejects.toEqual({
      code: "local",
      retryable: false,
    });
    const transient = createDesktopClient(async () => {
      throw { code: "unavailable", retryable: true };
    });
    await expect(transient.daemonHealth()).rejects.toEqual({
      code: "unavailable",
      retryable: true,
    });
  });

  test("invalid IDs and URLs cannot cause a native invocation", async () => {
    let calls = 0;
    const client = createDesktopClient(async () => {
      calls++;
      return null;
    });
    await expect(client.jobById("not-a-job")).rejects.toEqual({
      code: "invalid_request",
      retryable: false,
    });
    await expect(
      client.openCreditLink("https://example.com" as CreditLink),
    ).rejects.toEqual({ code: "invalid_request", retryable: false });
    await Promise.resolve();
    expect(calls).toBe(0);
  });

  test("only enum credit links and local lifecycle command names cross the boundary", async () => {
    const calls: unknown[] = [];
    const client = createDesktopClient(async (command, args) => {
      calls.push([command, args]);
      return null;
    });
    await client.openCreditLink("oma");
    await client.openDashboard();
    await client.hideDashboard();
    await client.quitDesktop();
    expect(calls).toEqual([
      ["open_credit_link", { link: "oma" }],
      ["open_dashboard", undefined],
      ["hide_dashboard", undefined],
      ["quit_desktop", undefined],
    ]);
  });
});

describe("recorded data invariants", () => {
  test("completed detail needs an explicit matching outcome and explicit null fields", () => {
    expect(isJobDetail(detail)).toBe(true);
    expect(
      isJobDetail({ ...detail, outcome: { kind: "EXITED", code: 0 } }),
    ).toBe(true);
    expect(isJobDetail({ ...detail, outcome: null })).toBe(false);
    expect(
      isJobDetail({
        ...detail,
        outcome: { kind: "SIGNALED", signal: 9, core_dumped: false },
      }),
    ).toBe(false);
    const missing = { ...detail } as Partial<JobDetail>;
    delete missing.completed_at_ms;
    expect(isJobDetail(missing)).toBe(false);
    expect(
      isJobDetail({
        ...detail,
        observation: { ...detail.observation, observed_at_ms: 999 },
      }),
    ).toBe(false);
  });

  test("an unresolved record can remain unknown without being a failed exit", () => {
    expect(
      isJobDetail({
        ...detail,
        phase: "OUTCOME_UNKNOWN",
        reason: "PROCESS_MISSING",
        observation: {
          target: "CHILD",
          status: "MISSING",
          observed_at_ms: 1300,
          reason: "PROCESS_MISSING",
        },
        outcome: null,
        completed_at_ms: null,
      }),
    ).toBe(true);
  });

  test("recent history stays bounded, unique and explicitly last-known", () => {
    const summary = {
      job_id: JOB_A,
      phase: "COMPLETED",
      reason: "OBSERVED_EXIT",
      registered_at_ms: 1000,
      updated_at_ms: 1300,
    };
    const recent = {
      jobs: [summary],
      truncated: false,
      observed_at_ms: 1400,
      liveness_fresh: false,
      limit: 50,
    };
    expect(isRecentJobs(recent)).toBe(true);
    expect(isRecentJobs({ ...recent, jobs: [summary, summary] })).toBe(false);
    expect(
      isRecentJobs({
        ...recent,
        jobs: Array.from({ length: 51 }, (_, i) => ({
          ...summary,
          job_id: i.toString(16).padStart(32, "0"),
        })),
      }),
    ).toBe(false);
    expect(isRecentJobs({ ...recent, liveness_fresh: true })).toBe(false);
  });
});

describe("sweep docker bridge boundary", () => {
  const status = (data: DockerStatus): Received<DockerStatus> => ({
    data,
    received_at_ms: 2000,
  });
  const unavailable = (
    reason: DockerUnavailableReason,
    message: string,
  ): Received<DockerStatus> =>
    status({
      available: false,
      reason,
      message,
      switch_enabled: true,
      named_volumes_enabled: false,
      last_checked_at_ms: 1000,
      next_check_at_ms: 1000 + 24 * 60 * 60 * 1000,
    });

  test("docker status carries the daemon's unavailable reason text on the registered command", async () => {
    const cases = [
      [
        "remote_context",
        "Remote Docker context (ssh/tcp): ARC cleans local engines only",
      ],
      ["permission_denied", "Permission denied on Docker socket"],
      ["incompatible", "Engine not compatible"],
    ] as const;
    for (const [reason, message] of cases) {
      const calls: unknown[] = [];
      const reply = unavailable(reason, message);
      const client = createSweepClient(async (command, args) => {
        calls.push([command, args]);
        return reply;
      });
      const read = await client.dockerStatus();
      expect(read.data.reason).toBe(reason);
      expect(read.data.message).toBe(message);
      expect(read.data.available).toBe(false);
      expect(calls).toEqual([["sweep_docker_status", undefined]]);
    }
  });

  test("an available docker status has no reason and an invalid reply is refused", async () => {
    const available = status({
      available: true,
      switch_enabled: true,
      named_volumes_enabled: false,
    });
    const client = createSweepClient(async () => available);
    const read = await client.dockerStatus();
    expect(read.data.available).toBe(true);
    expect(read.data.reason).toBeUndefined();
    expect(read.data.message).toBeUndefined();
    await expect(
      createSweepClient(async () =>
        status({
          available: false,
          switch_enabled: true,
          named_volumes_enabled: false,
        }),
      ).dockerStatus(),
    ).rejects.toEqual({ code: "invalid_reply", retryable: false });
  });

  test("docker history carries the Estimated last-use label through the bridge", async () => {
    const entry: ActivityEntry = {
      kind: "docker",
      resource_type: "docker_image",
      catalogue_class: "docker image",
      masked_path: "image 000000000001",
      state: "VERIFIED",
      last_activity_evidence: "first observed by ARC",
      estimated: true,
      estimated_bytes: 1000,
      reclaimed_bytes: 1000,
      attempt_count: 1,
      updated_at_ms: 1000,
    };
    const reply: Received<HistoryResult> = {
      data: { entries: [entry] },
      received_at_ms: 2000,
    };
    const calls: unknown[] = [];
    const client = createSweepClient(async (command, args) => {
      calls.push([command, args]);
      return reply;
    });
    const read = await client.history({ kind: "docker", limit: 50 });
    const first = read.data.entries[0];
    expect(first?.estimated).toBe(true);
    expect(first?.last_activity_evidence).toBe("first observed by ARC");
    expect(calls).toEqual([
      ["sweep_history", { request: { kind: "docker", limit: 50 } }],
    ]);
  });
});

describe("sweep roots bridge boundary", () => {
  const root = {
    path: "/Users/fixture/alpha",
    state: "active" as const,
    registered_at_ms: 1000,
    last_scan_at_ms: 2000,
    next_scan_at_ms: 3000,
    candidate_count: 7,
    protected_count: 3,
    top_protection_reason: "open file",
    reclaimed_bytes: 4096,
  };
  const read = async (entry: unknown) =>
    createSweepClient(async () => ({
      data: { roots: [entry], project_roots_enabled: true, changed: false },
      received_at_ms: 2000,
    })).roots({ action: "list" });

  test("accepts the optional per-root figures and keeps them intact", async () => {
    const reply = await read(root);
    expect(reply.data.roots[0]).toEqual(root);
    const bare = {
      path: "/Users/fixture/beta",
      state: "paused" as const,
      registered_at_ms: 1,
    };
    expect((await read(bare)).data.roots[0]).toEqual(bare);
  });

  test("rejects unknown fields and wrongly typed per-root figures", async () => {
    for (const bad of [
      { ...root, surprise: 1 },
      { ...root, candidate_count: "7" },
      { ...root, candidate_count: -1 },
      { ...root, protected_count: 1.5 },
      { ...root, reclaimed_bytes: "4096" },
      { ...root, top_protection_reason: 3 },
    ])
      await expect(read(bad)).rejects.toMatchObject({ code: "invalid_reply" });
  });
});

// Phase 4 learning and foreground, Lane C: the learning-effect bridge client
// transports meter_jobs_per_core_hour and meter_learning_effect verbatim,
// refuses an invalid query before the native call and an invalid reply after.
describe("learning effect bridge client", () => {
  const query = { range: "week" as const, end_ms: 1_780_000_000_123 };

  test("both commands are invoked with their exact arguments and return validated replies", async () => {
    const calls: [LearningEffectCommand, unknown][] = [];
    const client = createLearningEffectClient(async (command, args) => {
      calls.push([command, args]);
      return {
        data:
          command === "meter_jobs_per_core_hour"
            ? coreHours(query)
            : learningEffect(),
        received_at_ms: 7,
      };
    });
    const read = await client.jobsPerCoreHour(query);
    expect(read).toEqual({ data: coreHours(query), received_at_ms: 7 });
    const effect = await client.learningEffect();
    expect(effect.data.savings_estimate.label).toBe("Estimated");
    expect(calls).toEqual([
      ["meter_jobs_per_core_hour", { query }],
      ["meter_learning_effect", {}],
    ]);
  });

  test("an invalid query never reaches the native side; an invalid or measured-labelled reply is refused", async () => {
    let calls = 0;
    let reply: unknown = { data: coreHours(query), received_at_ms: 7 };
    const client = createLearningEffectClient(async () => {
      calls += 1;
      return reply;
    });
    await expect(
      client.jobsPerCoreHour({ range: "week", end_ms: -1 }),
    ).rejects.toEqual({ code: "invalid_request", retryable: false });
    expect(calls).toBe(0);
    // A reply for a different window is not this query's reply.
    await expect(
      client.jobsPerCoreHour({ ...query, end_ms: query.end_ms + 86_400_000 }),
    ).rejects.toEqual({ code: "invalid_reply", retryable: false });
    const measured = learningEffect();
    reply = {
      data: {
        ...measured,
        savings_estimate: { ...measured.savings_estimate, label: "Measured" },
      },
      received_at_ms: 7,
    };
    await expect(client.learningEffect()).rejects.toEqual({
      code: "invalid_reply",
      retryable: false,
    });
    // A busy daemon stays retryable for the shared read queue.
    const busy = createLearningEffectClient(async () => {
      throw { code: "busy", retryable: true };
    });
    await expect(busy.learningEffect()).rejects.toEqual({
      code: "busy",
      retryable: true,
    });
  });
});

// NFR-020: the tray labels follow the resolved catalog through the registered
// tray_set_labels command, once at startup; a failure leaves the English tray.
describe("tray label localization bridge", () => {
  afterEach(() => initializeLocale({ language: "en-US" }));
  const record = () => {
    const calls: unknown[] = [];
    const invoke: TrayInvoke = async (command, args) => {
      calls.push([command, args]);
      return null;
    };
    return { calls, invoke };
  };

  test("ko-KR sends the Korean labels as one exact tray_set_labels payload", async () => {
    initializeLocale({ language: "ko-KR", languages: ["ko-KR", "en-US"] });
    const { calls, invoke } = record();
    await syncTrayLabels(undefined, invoke);
    expect(calls).toEqual([
      [
        "tray_set_labels",
        {
          labels: {
            open_dashboard: "대시보드 열기",
            quit_desktop: "데스크톱 종료 (데몬은 계속 실행)",
            tooltip: "Agent Resource Control",
          },
        },
      ],
    ]);
  });

  test("en-US and an unsupported locale send the English defaults the tray already shows", async () => {
    for (const language of ["en-US", "fr-FR"]) {
      initializeLocale({ language, languages: [language] });
      const { calls, invoke } = record();
      await syncTrayLabels(undefined, invoke);
      expect(calls, language).toEqual([
        [
          "tray_set_labels",
          {
            labels: {
              open_dashboard: "Open Dashboard",
              quit_desktop: "Quit Desktop (Daemon continues)",
              tooltip: "Agent Resource Control",
            },
          },
        ],
      ]);
    }
  });

  test("the resolved labels satisfy the native bounds: 1 to 128 characters and no control character", () => {
    for (const language of ["ko-KR", "en-US"]) {
      initializeLocale({ language, languages: [language] });
      for (const label of Object.values(trayLabels())) {
        expect([...label].length).toBeGreaterThanOrEqual(1);
        expect([...label].length).toBeLessThanOrEqual(128);
        for (const character of label) {
          const code = character.codePointAt(0) ?? 0;
          expect(code > 0x1f && !(code >= 0x7f && code <= 0x9f)).toBe(true);
        }
      }
    }
  });

  test("a rejected call is swallowed and an invalid label is never sent", async () => {
    const rejecting: TrayInvoke = async () => {
      throw { code: "invalid_request", retryable: false };
    };
    await expect(
      syncTrayLabels(trayLabels(), rejecting),
    ).resolves.toBeUndefined();
    const throwing: TrayInvoke = () => {
      throw new TypeError("no native bridge");
    };
    await expect(
      syncTrayLabels(trayLabels(), throwing),
    ).resolves.toBeUndefined();
    const { calls, invoke } = record();
    const valid = trayLabels();
    for (const bad of ["", "x".repeat(129), "line\nbreak", "bell\u0007"])
      await syncTrayLabels({ ...valid, tooltip: bad }, invoke);
    expect(calls).toEqual([]);
    await syncTrayLabels({ ...valid, tooltip: "x".repeat(128) }, invoke);
    expect(calls).toHaveLength(1);
  });
});
