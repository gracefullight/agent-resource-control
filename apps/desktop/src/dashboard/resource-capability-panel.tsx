// Phase 5 Lane C: the daemon's resource controls (ADR-012; SRS §18.2) and
// the host power state behind learning's power hold (NFR-028). Read through
// the registered daemon_capabilities and power_state commands once for each
// Meter reading the Dashboard's refresh delivers (the refresh key), never
// per sample. A control the platform does not enforce reads "Not
// supported", never 0% or a meter; a missing battery shows no level. A
// failed or unsupported read renders nothing, so no stale state is shown.
import { useEffect, useState } from "react";
import type {
  CapabilityState,
  DaemonCapabilities,
  PowerState,
} from "@/bridge/install-release.generated";
import {
  type InstallReleaseClient,
  installReleaseClient,
} from "@/bridge/install-release-client";
import { powerReasons } from "@/bridge/install-release-contract";
import { powerMessages as p } from "@/dashboard/power-messages";
import { resourceCapabilityMessages as m } from "@/dashboard/resource-capability-messages";
import { message, meterMessages } from "@/desktop-messages";

export interface ResourceCapabilityPanelProps {
  client?: InstallReleaseClient;
  open: boolean;
  // Changes when the Dashboard refresh delivers a new Meter reading.
  refreshKey: number | null;
}

const CONTROLS = [
  "hard_ram_limit",
  "hard_process_group_limit",
  "process_group_control",
  "admission_priority_control",
] as const;

export function capabilityLabel(state: CapabilityState): string {
  return state === "supported"
    ? m.supported
    : state === "partial"
      ? m.partial
      : meterMessages.unsupported;
}

export function powerLines(state: PowerState): string[] {
  const lines: string[] = [];
  if (state.source === "unsupported")
    lines.push(`${p.label}: ${meterMessages.unsupported}`);
  else lines.push(p.source[state.source]);
  // Only a reported level is shown; no battery is never "0%".
  const percent = state.battery_percent;
  if (typeof percent === "number" && state.source !== "unsupported")
    lines.push(message(p.battery, { percent }));
  const reasons = powerReasons(state);
  if (reasons.length === 0) lines.push(p.normal);
  for (const reason of reasons) lines.push(p.reason[reason]);
  return lines;
}

export function ResourceCapabilityPanel({
  client = installReleaseClient,
  open,
  refreshKey,
}: ResourceCapabilityPanelProps) {
  const [capabilities, setCapabilities] = useState<DaemonCapabilities | null>(
    null,
  );
  const [power, setPower] = useState<PowerState | null>(null);
  useEffect(() => {
    if (!open || refreshKey === null) return;
    let current = true;
    client.daemonCapabilities().then(
      (reply) => {
        if (current) setCapabilities(reply.data);
      },
      () => undefined,
    );
    client.powerState().then(
      (reply) => {
        if (current) setPower(reply.data);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [client, open, refreshKey]);

  if (!capabilities && !power) return null;
  return (
    <section
      aria-label={m.label}
      className="rounded-xl border border-border bg-background p-5"
    >
      <h2 className="text-lg font-semibold">{m.label}</h2>
      {capabilities && (
        <>
          <p className="mt-1 text-sm text-muted-foreground">{m.description}</p>
          <dl className="mt-3 grid gap-2 text-sm sm:grid-cols-2">
            {CONTROLS.map((control) => (
              <div key={control}>
                <dt className="text-muted-foreground">{m.control[control]}</dt>
                <dd>
                  {capabilityLabel(capabilities.resource_control[control])}
                </dd>
              </div>
            ))}
          </dl>
        </>
      )}
      {power && (
        <div className="mt-3 space-y-1 text-sm">
          <h3 className="font-medium">{p.label}</h3>
          {powerLines(power).map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
      )}
    </section>
  );
}
