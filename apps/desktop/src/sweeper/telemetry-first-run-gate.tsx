// Startup presentation of the first-run usage-statistics panel (SRS 15.5,
// 17.5). It appears before any navigation until a choice is committed through
// the registered `sweep_switch_set` command; the choice is then remembered
// locally. Nothing is presented when the switch cannot be read (daemon down):
// the controls stay available in Sweeper & Privacy.
import { useEffect, useState } from "react";
import type { SweepSwitchState } from "@/bridge/sweep.types";
import type { SweepClient } from "@/bridge/sweep-client";
import { Button } from "@/components/ui/button";
import {
  type FirstRunStorage,
  isFirstRunAcknowledged,
  rememberFirstRunAcknowledged,
} from "@/sweeper/first-run-acknowledgement";
import { TelemetryFirstRunPanel } from "@/sweeper/telemetry-first-run-panel";

const m = {
  saved: "Your choice is saved. Change it any time in Sweeper & Privacy.",
  dismiss: "Dismiss",
} as const;

export interface TelemetryFirstRunGateProps {
  sweep: SweepClient;
  storage: FirstRunStorage | null;
}
export function TelemetryFirstRunGate({
  sweep,
  storage,
}: TelemetryFirstRunGateProps) {
  const [pending] = useState(() => !isFirstRunAcknowledged(storage));
  const [initial, setInitial] = useState<SweepSwitchState | null>(null);
  const [answered, setAnswered] = useState(false);
  const [dismissed, setDismissed] = useState(false);

  useEffect(() => {
    if (!pending) return;
    let live = true;
    sweep.getSwitch("telemetry.enabled").then(
      (reply) => {
        if (live) setInitial(reply.data.switch);
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [pending, sweep]);

  if (!pending || dismissed || !initial) return null;
  if (answered)
    return (
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3 text-sm">
        <p role="status">{m.saved}</p>
        <Button variant="outline" onClick={() => setDismissed(true)}>
          {m.dismiss}
        </Button>
      </div>
    );
  return (
    <div className="rounded-md border border-border p-4">
      <TelemetryFirstRunPanel
        sweep={sweep}
        open
        initialState={initial}
        onAcknowledged={() => {
          rememberFirstRunAcknowledged(storage);
          setAnswered(true);
        }}
      />
    </div>
  );
}
