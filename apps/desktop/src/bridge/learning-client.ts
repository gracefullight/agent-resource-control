// The Phase 4 bridge client (contract, wave 1): fixed registered Tauri
// commands only; the WebView never reaches the daemon or the network.
// client.ts is at its 500-line limit, so this lives in its own module.
import { invoke } from "@tauri-apps/api/core";
import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type {
  DecisionHistory,
  PolicySwitchKey,
  PolicySwitchMutation,
  PolicySwitchReadResult,
  SetPolicySwitchRequest,
  TrendQuery,
  TrendResult,
} from "@/bridge/learning.types";
import {
  isDecisionHistory,
  isPolicySwitchKey,
  isPolicySwitchMutation,
  isPolicySwitchReadResult,
  isSetPolicySwitchRequest,
  isTrendResult,
  trendWindow,
} from "@/bridge/learning-contract";
import type { DesktopError, Received } from "@/bridge/types";

export type LearningCommand =
  | "policy_switch_get"
  | "policy_switch_set"
  | "meter_trend"
  | "traffic_decision_history";
export type LearningInvoke = (
  command: LearningCommand,
  args:
    | { key: PolicySwitchKey }
    | { request: SetPolicySwitchRequest }
    | { query: TrendQuery }
    | { job_id: string },
) => Promise<unknown>;

export interface LearningClient {
  getSwitch(key: PolicySwitchKey): Promise<Received<PolicySwitchReadResult>>;
  setSwitch(
    request: SetPolicySwitchRequest,
  ): Promise<Received<PolicySwitchMutation>>;
  trend(query: TrendQuery): Promise<Received<TrendResult>>;
  decisionHistory(jobId: string): Promise<Received<DecisionHistory>>;
}

const invalid = (code: "invalid_request" | "invalid_reply"): DesktopError => ({
  code,
  retryable: false,
});

export function createLearningClient(
  nativeInvoke: LearningInvoke = (command, args) =>
    invoke<unknown>(command, args),
): LearningClient {
  async function read<T>(
    command: LearningCommand,
    validate: (data: unknown) => data is T,
    args: Parameters<LearningInvoke>[1],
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
    getSwitch: async (key) => {
      if (!isPolicySwitchKey(key)) throw invalid("invalid_request");
      return read(
        "policy_switch_get",
        (d): d is PolicySwitchReadResult => isPolicySwitchReadResult(d, key),
        { key },
      );
    },
    setSwitch: async (request) => {
      if (!isSetPolicySwitchRequest(request)) throw invalid("invalid_request");
      return read(
        "policy_switch_set",
        (d): d is PolicySwitchMutation => isPolicySwitchMutation(d, request),
        { request },
      );
    },
    trend: async (query) => {
      if (!trendWindow(query)) throw invalid("invalid_request");
      return read(
        "meter_trend",
        (d): d is TrendResult => isTrendResult(d, query),
        { query },
      );
    },
    decisionHistory: async (jobId) => {
      if (!/^[0-9a-f]{32}$/.test(jobId)) throw invalid("invalid_request");
      return read(
        "traffic_decision_history",
        (d): d is DecisionHistory => isDecisionHistory(d, jobId),
        { job_id: jobId },
      );
    },
  };
}

export const learningClient = createLearningClient();
