// The Sweeper & Privacy destination (contract, wave 1): the first-run
// usage-statistics panel (Lane C) first, then the Sweeper switches
// (phase-3-closeout Lane C), Project Sweep folders (Lane A) and Docker
// Sweep status (Lane B). Nothing is read until the destination is open.
import type { SweepClient } from "@/bridge/sweep-client";
import type { TimeFormat } from "@/components/recorded-time";
import { DockerStatusPanel } from "@/sweeper/docker-status-panel";
import type { FirstRunStorage } from "@/sweeper/first-run-acknowledgement";
import { sweeperMessages as m } from "@/sweeper/sweeper-messages";
import { SweeperRootsSettings } from "@/sweeper/sweeper-roots-settings";
import { SweeperSwitchesPanel } from "@/sweeper/sweeper-switches-panel";
import { TelemetryFirstRunPanel } from "@/sweeper/telemetry-first-run-panel";

export interface SweeperPrivacyViewProps extends TimeFormat {
  sweep: SweepClient;
  open: boolean;
  // Where the first-run acknowledgement is remembered (default: localStorage).
  firstRunStorage?: FirstRunStorage | null;
}
export function SweeperPrivacyView({
  sweep,
  open,
  firstRunStorage,
  ...format
}: SweeperPrivacyViewProps) {
  return (
    <section aria-labelledby="sweeper-privacy-title" className="grid gap-6">
      <div className="grid gap-1">
        <h2 id="sweeper-privacy-title" className="text-lg font-semibold">
          {m.title}
        </h2>
        <p className="text-sm text-muted-foreground">{m.intro}</p>
        <p className="text-sm">{m.permanent}</p>
      </div>
      <TelemetryFirstRunPanel sweep={sweep} open={open} />
      <SweeperSwitchesPanel
        sweep={sweep}
        open={open}
        firstRunStorage={firstRunStorage}
      />
      <SweeperRootsSettings sweep={sweep} open={open} {...format} />
      <DockerStatusPanel sweep={sweep} open={open} />
    </section>
  );
}
