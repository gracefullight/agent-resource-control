// Switch catalogue bridge client: the registered sweep_cleanup_summary and
// meter_measurement commands, verbatim transport of the daemon's typed
// reads. client.ts is at its 500-line limit, so this lives in its own module.
import { invoke } from "@tauri-apps/api/core";
import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type {
  CleanupSummaries,
  MeterMeasurement,
} from "@/bridge/switch-catalogue.types";
import {
  isCleanupSummaries,
  isMeterMeasurement,
} from "@/bridge/switch-catalogue-contract";
import type { DesktopError, Received } from "@/bridge/types";

export type SwitchCatalogueCommand =
  | "sweep_cleanup_summary"
  | "meter_measurement";
export type SwitchCatalogueInvoke = (
  command: SwitchCatalogueCommand,
  args: Record<string, never>,
) => Promise<unknown>;

export interface SwitchCatalogueClient {
  cleanupSummary(): Promise<Received<CleanupSummaries>>;
  measurement(): Promise<Received<MeterMeasurement>>;
}

const invalidReply: DesktopError = { code: "invalid_reply", retryable: false };

export function createSwitchCatalogueClient(
  nativeInvoke: SwitchCatalogueInvoke = (command, args) =>
    invoke<unknown>(command, args),
): SwitchCatalogueClient {
  return {
    cleanupSummary: async () => {
      try {
        const reply = await nativeInvoke("sweep_cleanup_summary", {});
        if (!isReceived(reply, isCleanupSummaries)) throw invalidReply;
        return reply;
      } catch (error) {
        throw normalizeDesktopError(error);
      }
    },
    measurement: async () => {
      try {
        const reply = await nativeInvoke("meter_measurement", {});
        if (!isReceived(reply, isMeterMeasurement)) throw invalidReply;
        return reply;
      } catch (error) {
        throw normalizeDesktopError(error);
      }
    },
  };
}

export const switchCatalogueClient = createSwitchCatalogueClient();
