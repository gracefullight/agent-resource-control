// Lane B: the Docker Sweep availability panel (SWP-032, AT-SWP-20). It reads
// `sweep_docker_status` through the registered bridge when the destination
// opens and shows the daemon's plain-language reason, the switches and the
// last and next compatibility check. Docker last-use times are Estimated.
import { useEffect, useState } from "react";
import type { DockerStatus } from "@/bridge/sweep.types";
import type { SweepClient } from "@/bridge/sweep-client";

export const dockerStatusMessages = {
  title: "Sweep Unused Docker Resources",
  available: "Available on the local Docker engine.",
  unavailable: "Unavailable",
  loading: "Checking Docker…",
  failed: "Docker status could not be read.",
  switchOn: "Switch on",
  switchOff: "Switch off",
  namedOn: "Also Delete Named Volumes: on",
  namedOff: "Also Delete Named Volumes: off",
  lastChecked: "Last checked",
  nextCheck: "Next check",
  estimated:
    "Docker does not record when an image or volume was last used; ARC's last-use times are Estimated.",
} as const;
const m = dockerStatusMessages;

function when(ms: number): string {
  return `${new Date(ms).toISOString().replace("T", " ").slice(0, 16)} UTC`;
}

export function DockerStatusView({ status }: { status: DockerStatus }) {
  return (
    <div className="grid gap-1 text-sm" aria-live="polite">
      <p>
        {status.available
          ? m.available
          : `${m.unavailable}: ${status.message ?? ""}`}
      </p>
      <p aria-disabled={!status.available}>
        {status.switch_enabled ? m.switchOn : m.switchOff} ·{" "}
        {status.named_volumes_enabled ? m.namedOn : m.namedOff}
      </p>
      {status.last_checked_at_ms !== undefined && (
        <p>
          {m.lastChecked}: {when(status.last_checked_at_ms)}
        </p>
      )}
      {status.next_check_at_ms !== undefined && (
        <p>
          {m.nextCheck}: {when(status.next_check_at_ms)}
        </p>
      )}
      <p className="text-muted-foreground">{m.estimated}</p>
    </div>
  );
}

export interface DockerStatusPanelProps {
  sweep: SweepClient;
  open: boolean;
}
export function DockerStatusPanel({ sweep, open }: DockerStatusPanelProps) {
  const [status, setStatus] = useState<DockerStatus | "loading" | "failed">(
    "loading",
  );
  useEffect(() => {
    if (!open) return;
    let live = true;
    setStatus("loading");
    sweep
      .dockerStatus()
      .then((reply) => live && setStatus(reply.data))
      .catch(() => live && setStatus("failed"));
    return () => {
      live = false;
    };
  }, [sweep, open]);
  return (
    <section aria-labelledby="docker-status-title" className="grid gap-2">
      <h3 id="docker-status-title" className="font-medium">
        {m.title}
      </h3>
      {status === "loading" ? (
        <p className="text-sm">{m.loading}</p>
      ) : status === "failed" ? (
        <p className="text-sm">{m.failed}</p>
      ) : (
        <DockerStatusView status={status} />
      )}
    </section>
  );
}
