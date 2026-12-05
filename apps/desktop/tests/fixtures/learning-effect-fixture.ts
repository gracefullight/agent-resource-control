// Phase 4 learning and foreground, Lane C: deterministic replies of
// meter_jobs_per_core_hour (MTR-017) and meter_learning_effect (POL-013,
// MTR-016), and a fake native invoke for the learning-effect client.
import type {
  CoreHoursQuery,
  JobsPerCoreHour,
  LearningEffect,
} from "@/bridge/learning.types";
import { trendWindow } from "@/bridge/learning-contract";
import {
  createLearningEffectClient,
  type LearningEffectCommand,
} from "@/bridge/learning-effect-client";

export const GIB = 2 ** 30;

export function coreHours(
  query: CoreHoursQuery,
  change: Partial<JobsPerCoreHour> = {},
): JobsPerCoreHour {
  const window = trendWindow(query);
  if (!window) throw new Error("invalid fixture window");
  return {
    schema_version: 1,
    query,
    ...window,
    completed_jobs: 5,
    measured_jobs: 3,
    cpu_core_hours: 2,
    jobs_per_core_hour: 1.5,
    ...change,
  };
}

export function learningEffect(): LearningEffect {
  const cell = (value: number | null, sample_count: number) => ({
    value,
    sample_count,
  });
  return {
    schema_version: 1,
    before_after: {
      split: {
        kind: "activation",
        at_ms: 1_780_000_000_000,
        policy_version_id: null,
      },
      active_policy_version_id: null,
      rolled_back_from_id: null,
      metrics: [
        {
          metric: "prediction_error_percent",
          before: cell(20, 2),
          after: cell(4, 3),
        },
        { metric: "jobs_per_core_hour", before: cell(1, 2), after: cell(2, 1) },
        { metric: "pressure_events", before: cell(2, 2), after: cell(null, 0) },
        { metric: "swap_events", before: cell(null, 0), after: cell(1, 2) },
        { metric: "queue_wait_ms", before: cell(2000, 2), after: cell(500, 1) },
      ],
    },
    savings_estimate: {
      label: "Estimated",
      sample_count: 8,
      confidence_permille: 750,
      policy_version: "arc-l1-learning-v1",
      inputs: {
        learned_signatures: 1,
        recorded_decisions: 2,
        static_policy: "macos-memory-l0-v1",
        window_start_ms: 1_780_000_000_000,
        window_end_ms: 1_780_000_000_500,
      },
      unavailable_reason: null,
      values: [
        {
          quantity: "reserved_memory_bytes",
          static_l0: 4 * GIB,
          learned: 2.5 * GIB,
        },
        { quantity: "reserved_cpu_millis", static_l0: 2000, learned: 1250 },
      ],
    },
  };
}

// A scripted native side: each command answers from its reply function,
// and every call is recorded.
export class LearningEffectFixture {
  calls: { command: LearningEffectCommand; args: unknown }[] = [];
  coreHours: (query: CoreHoursQuery) => unknown = (query) => coreHours(query);
  effect: () => unknown = () => learningEffect();
  client = createLearningEffectClient(async (command, args) => {
    this.calls.push({ command, args });
    if (command === "meter_jobs_per_core_hour" && "query" in args)
      return { data: this.coreHours(args.query), received_at_ms: 1 };
    return { data: this.effect(), received_at_ms: 1 };
  });
}
