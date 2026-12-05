// Startup presentation of the first-run usage-statistics panel (SRS 15.5,
// 17.5). It appears before any navigation until a choice is committed through
// the registered `sweep_switch_set` command; the choice is then remembered
// locally. Nothing is presented when the switch cannot be read (daemon down):
// the controls stay available in Sweeper & Privacy.
import { useState } from "react";
import type { SweepClient } from "@/bridge/sweep-client";
import { Button } from "@/components/ui/button";
import {
  type FirstRunStorage,
  isFirstRunAcknowledged,
  rememberFirstRunAcknowledged,
} from "@/sweeper/first-run-acknowledgement";
import { TELEMETRY_FIRST_RUN_MESSAGES } from "@/sweeper/telemetry-first-run-messages";
import { TelemetryFirstRunPanel } from "@/sweeper/telemetry-first-run-panel";

const m = TELEMETRY_FIRST_RUN_MESSAGES;

export interface TelemetryFirstRunGateProps {
  sweep: SweepClient;
  storage: FirstRunStorage | null;
}
export function TelemetryFirstRunGate({
  sweep,
  storage,
}: TelemetryFirstRunGateProps) {
  const [pending] = useState(() => !isFirstRunAcknowledged(storage));
  const [answered, setAnswered] = useState(false);
  const [dismissed, setDismissed] = useState(false);

  if (!pending || dismissed) return null;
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
    <TelemetryFirstRunPanel
      sweep={sweep}
      open
      startup
      onAcknowledged={() => {
        rememberFirstRunAcknowledged(storage);
        setAnswered(true);
      }}
    />
  );
}
