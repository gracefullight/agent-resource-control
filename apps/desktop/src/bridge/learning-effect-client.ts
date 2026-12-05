// Phase 4 learning-and-foreground bridge client (contract wave 1): the
// registered meter_jobs_per_core_hour and meter_learning_effect commands,
// verbatim transport of the daemon's typed reads. client.ts is at its
// 500-line limit, so this lives in its own module.
import { invoke } from "@tauri-apps/api/core";
import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type {
  CoreHoursQuery,
  JobsPerCoreHour,
  LearningEffect,
} from "@/bridge/learning.types";
import {
  isCoreHoursQuery,
  isJobsPerCoreHour,
  isLearningEffect,
} from "@/bridge/learning-effect-contract";
import type { DesktopError, Received } from "@/bridge/types";

export type LearningEffectCommand =
  | "meter_jobs_per_core_hour"
  | "meter_learning_effect";
export type LearningEffectInvoke = (
  command: LearningEffectCommand,
  args: { query: CoreHoursQuery } | Record<string, never>,
) => Promise<unknown>;

export interface LearningEffectClient {
  jobsPerCoreHour(query: CoreHoursQuery): Promise<Received<JobsPerCoreHour>>;
  learningEffect(): Promise<Received<LearningEffect>>;
}

const invalid = (code: "invalid_request" | "invalid_reply"): DesktopError => ({
  code,
  retryable: false,
});

export function createLearningEffectClient(
  nativeInvoke: LearningEffectInvoke = (command, args) =>
    invoke<unknown>(command, args),
): LearningEffectClient {
  async function read<T>(
    command: LearningEffectCommand,
    validate: (data: unknown) => data is T,
    args: Parameters<LearningEffectInvoke>[1],
  ): Promise<Received<T>> {
    try {
      const reply = await nativeInvoke(command, args);
      if (!isReceived(reply, validate)) throw invalid("invalid_reply");
      return reply;
    } catch (error) {
      throw normalizeDesktopError(error);
    }
  }
  return {
    jobsPerCoreHour: async (query) => {
      if (!isCoreHoursQuery(query)) throw invalid("invalid_request");
      return read(
        "meter_jobs_per_core_hour",
        (d): d is JobsPerCoreHour => isJobsPerCoreHour(d, query),
        { query },
      );
    },
    learningEffect: async () =>
      read(
        "meter_learning_effect",
        (d): d is LearningEffect => isLearningEffect(d),
        {},
      ),
  };
}

export const learningEffectClient = createLearningEffectClient();
