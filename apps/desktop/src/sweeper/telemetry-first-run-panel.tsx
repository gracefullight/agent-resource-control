// Lane C: the first-run usage-statistics panel (SRS 15.5, 17.5, DEC-027).
// It lists every collected item, what is never collected and the
// destructive sweep classes, and offers keep and OFF with equal
// prominence. The switch is changed only through the registered
// `sweep_switch_set` command; the WebView itself never sends anything.
import { useId } from "react";
import type { SweepClient } from "@/bridge/sweep-client";
import { Button } from "@/components/ui/button";
import { TELEMETRY_SWITCH_KEYS } from "@/settings/settings-messages";
import { useConfirmedSwitches } from "@/settings/use-confirmed-switches";
import { SWEEPER_SWITCH_MESSAGES } from "@/sweeper/sweeper-switch-messages";

export const TELEMETRY_FIRST_RUN_MESSAGES = {
  title: "Share Anonymous Usage Statistics",
  intro:
    "ARC's background service sends anonymous, aggregate usage statistics. This window never sends anything itself. You can turn this off now or at any time.",
  collectedTitle: "Collected",
  collected: [
    "App and daemon version",
    "OS type and architecture",
    "Switch states",
    "Sweep counts and reclaimed size (ranges)",
    "Command classification counts",
    "Error codes",
    "A random install ID that resets when you reinstall",
  ],
  neverTitle: "Never collected",
  never: [
    "paths",
    "file names",
    "argv",
    "project names",
    "user names",
    "PIDs",
    "chat text",
    "environment variables",
    "IP addresses",
  ],
  sweepTitle: "Automatic cleanup",
  sweep: [
    "Build outputs in registered project folders after 30 days of inactivity",
    "Dependency folders after 90 days, only when switched on",
    "Unused Docker images and stopped containers after 30 days",
    "Unattached anonymous Docker volumes after 90 days; named volumes stay off",
    "Agent chat histories stored on this Mac, after a period of inactivity",
    "Rebuildable caches in folders where agents ran builds; shared dependency caches stay off",
  ],
  permanent: "Permanent removal, no Trash.",
  keep: "Keep sharing",
  off: "Turn off sharing",
  checking: "Checking the current setting…",
  on: "Anonymous usage statistics are on.",
  offStatus:
    "Anonymous usage statistics are off. Unsent events were discarded.",
  unavailable: "The current setting could not be read.",
  failed: "The setting was not changed. Try again.",
  applying: "Applying…",
} as const;
const m = TELEMETRY_FIRST_RUN_MESSAGES;

export interface TelemetryFirstRunPanelProps {
  sweep: SweepClient;
  open: boolean;
  // Wait for a confirmed state before presenting the startup prompt.
  startup?: boolean;
  // Called once a choice (keep or OFF) is committed by the daemon.
  onAcknowledged?: () => void;
}
export function TelemetryFirstRunPanel({
  sweep,
  open,
  startup = false,
  onAcknowledged,
}: TelemetryFirstRunPanelProps) {
  const titleId = useId();
  const { rows, write } = useConfirmedSwitches(
    TELEMETRY_SWITCH_KEYS,
    sweep,
    open,
  );
  const { state, phase, cause, locked } = rows["telemetry.enabled"];

  async function choose(enabled: boolean) {
    if (await write("telemetry.enabled", enabled)) onAcknowledged?.();
  }

  if (startup && !state) return null;
  const failure = cause === SWEEPER_SWITCH_MESSAGES.busy ? m.failed : cause;
  const status =
    phase === "applying"
      ? m.applying
      : (failure ??
        (phase === "loading"
          ? m.checking
          : phase === "unavailable"
            ? m.unavailable
            : state?.enabled
              ? m.on
              : m.offStatus));
  const disabled = !state || phase !== "ready" || locked;
  const list = (title: string, items: readonly string[]) => (
    <div className="grid gap-1">
      <h4 className="text-sm font-medium">{title}</h4>
      <ul aria-label={title} className="list-disc pl-5 text-sm">
        {items.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
    </div>
  );
  return (
    <section
      aria-labelledby={titleId}
      className={
        startup
          ? "grid gap-3 rounded-md border border-border p-4"
          : "grid gap-3"
      }
    >
      <h3 id={titleId} className="font-medium">
        {m.title}
      </h3>
      <p className="text-sm text-muted-foreground">{m.intro}</p>
      <div className="grid gap-3 md:grid-cols-3">
        {list(m.collectedTitle, m.collected)}
        {list(m.neverTitle, m.never)}
        {list(m.sweepTitle, m.sweep)}
      </div>
      <p className="text-sm font-medium">{m.permanent}</p>
      <p role="status" aria-live="polite" className="text-sm">
        {status}
      </p>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="outline"
          disabled={disabled}
          aria-pressed={state?.enabled === true}
          onClick={() => void choose(true)}
        >
          {m.keep}
        </Button>
        <Button
          variant="outline"
          disabled={disabled}
          aria-pressed={state?.enabled === false}
          onClick={() => void choose(false)}
        >
          {m.off}
        </Button>
      </div>
    </section>
  );
}
