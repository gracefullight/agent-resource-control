// Lane C: the first-run usage-statistics panel (SRS 15.5, 17.5, DEC-027).
// It lists every collected item, what is never collected and the
// destructive sweep classes, and offers keep and OFF with equal
// prominence. The switch is changed only through the registered
// `sweep_switch_set` command; the WebView itself never sends anything.
import { useEffect, useId, useState } from "react";
import type { SweepSwitchState } from "@/bridge/sweep.types";
import type { SweepClient } from "@/bridge/sweep-client";
import { Button } from "@/components/ui/button";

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

const nonce = () =>
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (v) =>
    v.toString(16).padStart(2, "0"),
  ).join("");

type Phase = "loading" | "ready" | "applying" | "unavailable" | "failed";

export interface TelemetryFirstRunPanelProps {
  sweep: SweepClient;
  open: boolean;
  // A switch state the caller already read; the panel then skips its own read.
  initialState?: SweepSwitchState;
  // Called once a choice (keep or OFF) is committed by the daemon.
  onAcknowledged?: () => void;
}
export function TelemetryFirstRunPanel({
  sweep,
  open,
  initialState,
  onAcknowledged,
}: TelemetryFirstRunPanelProps) {
  const titleId = useId();
  const [state, setState] = useState<SweepSwitchState | null>(
    initialState ?? null,
  );
  const [phase, setPhase] = useState<Phase>(initialState ? "ready" : "loading");

  useEffect(() => {
    if (!open || initialState) return;
    let live = true;
    setPhase("loading");
    sweep.getSwitch("telemetry.enabled").then(
      (reply) => {
        if (!live) return;
        setState(reply.data.switch);
        setPhase("ready");
      },
      () => {
        if (live) setPhase("unavailable");
      },
    );
    return () => {
      live = false;
    };
  }, [sweep, open, initialState]);

  async function choose(enabled: boolean) {
    if (!state) return;
    setPhase("applying");
    try {
      const reply = await sweep.setSwitch({
        key: "telemetry.enabled",
        enabled,
        expected_revision: state.revision,
        mutation_id: `${state.revision}-${nonce()}`,
      });
      setState(reply.data.switch);
      if (reply.data.status === "COMMITTED") {
        setPhase("ready");
        onAcknowledged?.();
      } else setPhase("failed");
    } catch {
      setPhase("failed");
    }
  }

  const status =
    phase === "loading"
      ? m.checking
      : phase === "unavailable"
        ? m.unavailable
        : phase === "applying"
          ? m.applying
          : phase === "failed"
            ? m.failed
            : state?.enabled
              ? m.on
              : m.offStatus;
  const disabled = !state || phase === "applying" || phase === "loading";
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
    <section aria-labelledby={titleId} className="grid gap-3">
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
