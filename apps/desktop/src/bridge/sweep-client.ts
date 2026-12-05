// The Sweeper & Privacy bridge client (contract, wave 1): fixed registered
// Tauri commands only; the WebView never reaches the daemon or the network.
import { invoke } from "@tauri-apps/api/core";
import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type {
  DockerStatus,
  HistoryRequest,
  HistoryResult,
  RootsRequest,
  RootsResult,
  RunRequest,
  RunResult,
  SetSweepSwitchRequest,
  SweepSwitchKey,
  SweepSwitchMutation,
  SweepSwitchReadResult,
  TelemetryStatus,
} from "@/bridge/sweep.types";
import {
  isDockerStatus,
  isHistoryResult,
  isRootsRequest,
  isRootsResult,
  isRunResult,
  isSetSweepSwitchRequest,
  isSweepSwitchKey,
  isSweepSwitchMutation,
  isSweepSwitchReadResult,
  isTelemetryStatus,
} from "@/bridge/sweep-contract";
import type { DesktopError, Received } from "@/bridge/types";

export type SweepCommand =
  | "sweep_roots"
  | "sweep_run"
  | "sweep_history"
  | "sweep_docker_status"
  | "telemetry_status"
  | "sweep_switch_get"
  | "sweep_switch_set";
export type SweepInvoke = (
  command: SweepCommand,
  args?:
    | { request: RootsRequest | RunRequest | HistoryRequest }
    | { request: SetSweepSwitchRequest }
    | { key: SweepSwitchKey },
) => Promise<unknown>;

export interface SweepClient {
  roots(request: RootsRequest): Promise<Received<RootsResult>>;
  run(request: RunRequest): Promise<Received<RunResult>>;
  history(request: HistoryRequest): Promise<Received<HistoryResult>>;
  dockerStatus(): Promise<Received<DockerStatus>>;
  telemetryStatus(): Promise<Received<TelemetryStatus>>;
  getSwitch(key: SweepSwitchKey): Promise<Received<SweepSwitchReadResult>>;
  setSwitch(
    request: SetSweepSwitchRequest,
  ): Promise<Received<SweepSwitchMutation>>;
}

const invalid = (code: "invalid_request" | "invalid_reply"): DesktopError => ({
  code,
  retryable: false,
});

export function createSweepClient(
  nativeInvoke: SweepInvoke = (command, args) => invoke<unknown>(command, args),
): SweepClient {
  async function read<T>(
    command: SweepCommand,
    validate: (data: unknown) => data is T,
    args?: Parameters<SweepInvoke>[1],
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
    roots: async (request) => {
      if (!isRootsRequest(request)) throw invalid("invalid_request");
      return read("sweep_roots", isRootsResult, { request });
    },
    run: (request) => read("sweep_run", isRunResult, { request }),
    history: (request) =>
      read(
        "sweep_history",
        (d): d is HistoryResult => isHistoryResult(d, request),
        { request },
      ),
    dockerStatus: () => read("sweep_docker_status", isDockerStatus),
    telemetryStatus: () => read("telemetry_status", isTelemetryStatus),
    getSwitch: async (key) => {
      if (!isSweepSwitchKey(key)) throw invalid("invalid_request");
      return read(
        "sweep_switch_get",
        (d): d is SweepSwitchReadResult => isSweepSwitchReadResult(d, key),
        { key },
      );
    },
    setSwitch: async (request) => {
      if (!isSetSweepSwitchRequest(request)) throw invalid("invalid_request");
      return read(
        "sweep_switch_set",
        (d): d is SweepSwitchMutation => isSweepSwitchMutation(d, request),
        { request },
      );
    },
  };
}

export const sweepClient = createSweepClient();
