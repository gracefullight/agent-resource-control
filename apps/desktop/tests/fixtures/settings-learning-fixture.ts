// Phase 4 Lane C fixtures: deterministic fakes behind the production
// learning and sweep bridge clients (policy_switch_get/set, meter_trend,
// traffic_decision_history, sweep_switch_get/set). Every reply passes the
// production reply validation; nothing reaches a daemon.
import type {
  DecisionHistory,
  HistoryEntry,
  PolicySwitchKey,
  SetPolicySwitchRequest,
  TrendQuery,
  TrendResult,
} from "@/bridge/learning.types";
import {
  createLearningClient,
  type LearningInvoke,
} from "@/bridge/learning-client";
import { TREND_RANGES, trendWindow } from "@/bridge/learning-contract";
import type { LearnedEvidence } from "@/bridge/policy.types";
import { createSweepClient, type SweepInvoke } from "@/bridge/sweep-client";
import {
  createElement,
  DesktopApplication,
  FakeClock,
  FakeVisibility,
  NativeFixture,
  render,
  T,
} from "./desktop-test-harness";

const { default: userEvent } = await import("@testing-library/user-event");

type Setting = { enabled: boolean; revision: number };

// The native bridge rejects an overlapping read as Busy and an overlapping
// mutation as Rejected before sending anything to the daemon.
export class NativeSwitchPermit {
  private held = false;
  busyReads = 0;
  rejectedWrites = 0;

  hold() {
    if (this.held) throw new Error("the native permit is already held");
    this.held = true;
    return () => {
      this.held = false;
    };
  }

  async invoke(write: boolean, command: () => Promise<unknown>) {
    if (this.held) {
      if (write) {
        this.rejectedWrites++;
        throw { code: "rejected", retryable: false };
      }
      this.busyReads++;
      throw { code: "busy", retryable: true };
    }
    const release = this.hold();
    try {
      return await command();
    } finally {
      release();
    }
  }
}

export class LearningFixture {
  constructor(private readonly permit?: NativeSwitchPermit) {}

  calls: { command: string; args: unknown }[] = [];
  switches = new Map<string, Setting>();
  getReplies = new Map<PolicySwitchKey, () => unknown>();
  // Queued replies to policy_switch_set; the default commits the change.
  setReplies: ((request: SetPolicySwitchRequest) => unknown)[] = [];
  histories = new Map<string, DecisionHistory>();
  // Rollup values by bucket index for each range (absent = no data).
  trendValues = new Map<
    string,
    Map<number, { cpu: number | null; rss: number | null; jobs: number }>
  >();
  state(key: PolicySwitchKey) {
    const value = this.switches.get(key);
    return value
      ? { key, ...value, updated_at_ms: T }
      : { key, enabled: true, revision: 0 };
  }
  invoke: LearningInvoke = async (command, args) => {
    this.calls.push({ command, args });
    if (command === "policy_switch_get" && "key" in args) {
      const scripted = this.getReplies.get(args.key);
      if (scripted) {
        this.getReplies.delete(args.key);
        return await scripted();
      }
      return { data: { switch: this.state(args.key) }, received_at_ms: T };
    }
    if (command === "policy_switch_set" && "request" in args) {
      const request = args.request;
      const scripted = this.setReplies.shift();
      if (scripted) return await scripted(request);
      const before = this.state(request.key);
      this.switches.set(request.key, {
        enabled: request.enabled,
        revision: before.revision + 1,
      });
      return {
        data: {
          status: "COMMITTED",
          mutation_id: request.mutation_id,
          switch: this.state(request.key),
          changed: true,
          replayed: false,
        },
        received_at_ms: T,
      };
    }
    if (command === "meter_trend" && "query" in args)
      return { data: this.trend(args.query), received_at_ms: T };
    if (command === "traffic_decision_history" && "job_id" in args) {
      const history = this.histories.get(args.job_id);
      if (!history) throw { code: "unsupported", retryable: false };
      return { data: structuredClone(history), received_at_ms: T };
    }
    throw { code: "unsupported", retryable: false };
  };
  trend(query: TrendQuery): TrendResult {
    const range = TREND_RANGES[query.range];
    const window = trendWindow(query);
    if (!window) throw { code: "invalid_request", retryable: false };
    const values = this.trendValues.get(query.range);
    return {
      schema_version: 1,
      query,
      granularity: range.granularity,
      bucket_ms: range.bucketMs,
      ...window,
      buckets: Array.from({ length: range.count }, (_, i) => {
        const value = values?.get(i);
        return {
          start_ms: window.start_ms + i * range.bucketMs,
          cpu_core_seconds: value ? value.cpu : null,
          peak_rss_bytes: value ? value.rss : null,
          disk_write_bytes: null,
          job_count: value ? value.jobs : null,
        };
      }),
    };
  }
  client = createLearningClient((command, args) => {
    const invoke = () => this.invoke(command, args);
    if (
      this.permit &&
      (command === "policy_switch_get" || command === "policy_switch_set")
    ) {
      return this.permit.invoke(command === "policy_switch_set", invoke);
    }
    return invoke();
  });
  sets() {
    return this.calls
      .filter((call) => call.command === "policy_switch_set")
      .map(
        (call) => (call.args as { request: SetPolicySwitchRequest }).request,
      );
  }
}

const SWEEP_DEFAULT_OFF = new Set([
  "sweeper.scan_only",
  "sweeper.project_roots",
  "sweeper.dependency_dirs",
  "sweeper.docker_named_volumes",
  "sweeper.shared_cache",
]);
export class SweepSwitchFixture {
  constructor(private readonly permit?: NativeSwitchPermit) {}

  calls: { command: string; args: unknown }[] = [];
  switches = new Map<string, Setting>();
  getReplies = new Map<string, () => unknown>();
  state(key: string) {
    const value = this.switches.get(key);
    return value
      ? { key, ...value, updated_at_ms: T }
      : { key, enabled: !SWEEP_DEFAULT_OFF.has(key), revision: 0 };
  }
  invoke: SweepInvoke = async (command, args) => {
    this.calls.push({ command, args });
    if (command === "sweep_switch_get" && args && "key" in args) {
      const scripted = this.getReplies.get(args.key);
      if (scripted) {
        this.getReplies.delete(args.key);
        return await scripted();
      }
      return { data: { switch: this.state(args.key) }, received_at_ms: T };
    }
    if (command === "sweep_switch_set" && args && "request" in args) {
      const request = args.request as {
        key: string;
        enabled: boolean;
        mutation_id: string;
      };
      const before = this.state(request.key);
      this.switches.set(request.key, {
        enabled: request.enabled,
        revision: before.revision + 1,
      });
      return {
        data: {
          status: "COMMITTED",
          mutation_id: request.mutation_id,
          switch: this.state(request.key),
          changed: true,
          replayed: false,
        },
        received_at_ms: T,
      };
    }
    throw { code: "unsupported", retryable: false };
  };
  client = createSweepClient((command, args) => {
    const invoke = () => this.invoke(command, args);
    if (
      this.permit &&
      (command === "sweep_switch_get" || command === "sweep_switch_set")
    ) {
      return this.permit.invoke(command === "sweep_switch_set", invoke);
    }
    return invoke();
  });
  sets() {
    return this.calls.filter((call) => call.command === "sweep_switch_set");
  }
}

export function memoryStorage(acknowledged: boolean) {
  const values = new Map<string, string>(
    acknowledged ? [["arc.firstRun.v1", "acknowledged"]] : [],
  );
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => void values.set(key, value),
  };
}

// The production DesktopApplication with fake learning and sweep clients and
// a fixed wall clock for the trend window end.
export function mountPhase4(
  options: {
    native?: NativeFixture;
    learning?: LearningFixture;
    sweep?: SweepSwitchFixture;
    acknowledged?: boolean;
    now?: number;
  } = {},
) {
  const native = options.native ?? new NativeFixture();
  const learning = options.learning ?? new LearningFixture();
  const sweep = options.sweep ?? new SweepSwitchFixture();
  const now = options.now ?? T;
  const clock = new FakeClock();
  const view = render(
    createElement(DesktopApplication, {
      client: native.client,
      learning: learning.client,
      sweep: sweep.client,
      clock,
      visibility: new FakeVisibility(),
      firstRunStorage: memoryStorage(options.acknowledged ?? true),
      now: () => now,
      locale: "en-US",
      timeZone: "UTC",
    }),
  );
  return {
    ...view,
    native,
    learning,
    sweep,
    clock,
    user: userEvent.setup({ document, delay: null }),
  };
}

export function evidence(
  change: Partial<LearnedEvidence> = {},
): LearnedEvidence {
  return {
    policy_version: "arc-l1-learning-v1",
    signature: "BUILD|GRADLE|-|macos-aarch64",
    sample_count: 6,
    confidence_permille: 900,
    estimate_memory_bytes: 2 * 1024 ** 3,
    p95_memory_bytes: 3 * 1024 ** 3,
    estimate_cpu_millis: null,
    reservation_memory_before_bytes: 1024 ** 3,
    reservation_memory_after_bytes: 3 * 1024 ** 3,
    reservation_cpu_before_millis: null,
    reservation_cpu_after_millis: null,
    window_before: 2,
    window_after: 1,
    fallback_reason: null,
    pressure: "warning",
    ...change,
  };
}

export function history(
  jobId: string,
  decisions: Omit<HistoryEntry, "index">[],
): DecisionHistory {
  return {
    schema_version: 1,
    job_id: jobId,
    decisions: decisions.map((d, i) => ({ ...d, index: i + 1 })),
    queue_position: null,
    expected_schedule_ms: null,
  };
}
