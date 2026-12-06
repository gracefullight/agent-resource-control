// NFR-020: sends the resolved catalog's tray labels to the native tray each
// time a dashboard window loads, through the registered `tray_set_labels`
// command. The native side persists the last accepted labels and applies them
// at startup, before any window exists (R-015). The tray keeps its current
// labels when the call is skipped or fails, so every failure is swallowed.
// client.ts is at its 500-line limit, so this lives in its own module with an
// injectable invoke.
import { invoke } from "@tauri-apps/api/core";
import { trayMessages } from "@/shell/tray-messages";

export interface TrayLabels {
  open_dashboard: string;
  quit_desktop: string;
  tooltip: string;
}
export type TrayInvoke = (
  command: "tray_set_labels",
  args: { labels: TrayLabels },
) => Promise<unknown>;

// Mirrors the native check: each label is 1..=128 characters with no control
// character, so an invalid label is never sent.
const MAX_LABEL_CHARACTERS = 128;
export function isTrayLabel(value: unknown): value is string {
  return (
    typeof value === "string" &&
    [...value].length >= 1 &&
    [...value].length <= MAX_LABEL_CHARACTERS &&
    // biome-ignore lint/suspicious/noControlCharactersInRegex: the check itself
    !/[\u0000-\u001f\u007f-\u009f]/.test(value)
  );
}

// The labels of the resolved catalog (the active locale).
export function trayLabels(): TrayLabels {
  return {
    open_dashboard: trayMessages.openDashboard,
    quit_desktop: trayMessages.quitDesktop,
    tooltip: trayMessages.tooltip,
  };
}

export async function syncTrayLabels(
  labels: TrayLabels = trayLabels(),
  nativeInvoke: TrayInvoke = (command, args) => invoke<unknown>(command, args),
): Promise<void> {
  try {
    if (!Object.values(labels).every(isTrayLabel)) return;
    await nativeInvoke("tray_set_labels", { labels });
  } catch {
    // The tray keeps its English labels.
  }
}
