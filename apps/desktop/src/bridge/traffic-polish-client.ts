// Phase 4 traffic-polish bridge client (contract wave 1): the registered
// meter_pressure_alerts command, verbatim transport of the daemon's typed
// read. client.ts is at its 500-line limit, so this lives in its own module.
import { invoke } from "@tauri-apps/api/core";
import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type { PressureAlerts } from "@/bridge/traffic-polish.types";
import { isPressureAlerts } from "@/bridge/traffic-polish-contract";
import type { DesktopError, Received } from "@/bridge/types";

export type TrafficPolishCommand = "meter_pressure_alerts";
export type TrafficPolishInvoke = (
  command: TrafficPolishCommand,
  args: Record<string, never>,
) => Promise<unknown>;

export interface TrafficPolishClient {
  pressureAlerts(): Promise<Received<PressureAlerts>>;
}

const invalidReply: DesktopError = { code: "invalid_reply", retryable: false };

export function createTrafficPolishClient(
  nativeInvoke: TrafficPolishInvoke = (command, args) =>
    invoke<unknown>(command, args),
): TrafficPolishClient {
  return {
    pressureAlerts: async () => {
      try {
        const reply = await nativeInvoke("meter_pressure_alerts", {});
        if (!isReceived(reply, isPressureAlerts)) throw invalidReply;
        return reply;
      } catch (error) {
        throw normalizeDesktopError(error);
      }
    },
  };
}

export const trafficPolishClient = createTrafficPolishClient();
