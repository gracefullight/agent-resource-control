// Phase 5 bridge client (contract wave 1, frozen): the registered
// power_state, daemon_capabilities and setup_status commands, verbatim
// transport of the daemon's typed reads. client.ts is at its 500-line
// limit, so this lives in its own module.
import { invoke } from "@tauri-apps/api/core";
import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type {
  DaemonCapabilities,
  PowerState,
  SetupStatus,
} from "@/bridge/install-release.generated";
import {
  isDaemonCapabilities,
  isPowerState,
  isSetupStatus,
} from "@/bridge/install-release-contract";
import type { DesktopError, Received } from "@/bridge/types";

export type InstallReleaseCommand =
  | "power_state"
  | "daemon_capabilities"
  | "setup_status";
export type InstallReleaseInvoke = (
  command: InstallReleaseCommand,
  args: Record<string, never>,
) => Promise<unknown>;

export interface InstallReleaseClient {
  powerState(): Promise<Received<PowerState>>;
  daemonCapabilities(): Promise<Received<DaemonCapabilities>>;
  setupStatus(): Promise<Received<SetupStatus>>;
}

const invalidReply: DesktopError = { code: "invalid_reply", retryable: false };

export function createInstallReleaseClient(
  nativeInvoke: InstallReleaseInvoke = (command, args) =>
    invoke<unknown>(command, args),
): InstallReleaseClient {
  const read =
    <T>(command: InstallReleaseCommand, valid: (v: unknown) => v is T) =>
    async (): Promise<Received<T>> => {
      try {
        const reply = await nativeInvoke(command, {});
        if (!isReceived(reply, valid)) throw invalidReply;
        return reply;
      } catch (error) {
        throw normalizeDesktopError(error);
      }
    };
  return {
    powerState: read("power_state", isPowerState),
    daemonCapabilities: read("daemon_capabilities", isDaemonCapabilities),
    setupStatus: read("setup_status", isSetupStatus),
  };
}

export const installReleaseClient = createInstallReleaseClient();
