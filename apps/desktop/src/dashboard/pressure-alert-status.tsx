// notifications.critical_pressure: the newest resource pressure alert, read
// through meter_pressure_alerts. While the Dashboard is open it is read once
// for each Meter reading the Dashboard's refresh delivers (the refresh key),
// never per sample, and it renders ONE role=status entry for the
// newest alert so a repeated identical reading is not announced again. It is
// a status, not an alert role. A switch that is OFF or a failed read is a
// quiet note, never a stale alert shown as current.
import { useContext, useEffect, useState } from "react";
import { BridgeReadQueueContext } from "@/bridge/bridge-read-queue";
import type { PressureAlerts } from "@/bridge/traffic-polish.types";
import {
  type TrafficPolishClient,
  trafficPolishClient,
} from "@/bridge/traffic-polish-client";
import { readableTime, type TimeFormat } from "@/components/recorded-time";
import { pressureAlertMessages as m } from "@/dashboard/pressure-alert-messages";
import { message } from "@/desktop-messages";

type AlertRead =
  | { phase: "loading"; value: PressureAlerts | null }
  | { phase: "ready"; value: PressureAlerts }
  | { phase: "failed"; value: null };

export interface PressureAlertStatusProps extends TimeFormat {
  client?: TrafficPolishClient;
  open: boolean;
  // Changes when the Dashboard refresh delivers a new Meter reading.
  refreshKey: number | null;
}

export function PressureAlertStatus({
  client = trafficPolishClient,
  open,
  refreshKey,
  ...format
}: PressureAlertStatusProps) {
  const reads = useContext(BridgeReadQueueContext);
  const [read, setRead] = useState<AlertRead>({
    phase: "loading",
    value: null,
  });
  useEffect(() => {
    // One read per delivered Meter reading (the first one included).
    if (!open || refreshKey === null) return;
    let current = true;
    void reads
      .retry(
        () => client.pressureAlerts(),
        () => current,
      )
      .then(
        (reply) => {
          if (current && reply) setRead({ phase: "ready", value: reply.data });
        },
        () => {
          if (current) setRead({ phase: "failed", value: null });
        },
      );
    return () => {
      current = false;
    };
  }, [client, open, refreshKey, reads]);

  if (read.phase === "failed")
    return (
      <p className="mt-1 text-xs text-muted-foreground">{m.unavailable}</p>
    );
  const alerts = read.value;
  if (!alerts) return null;
  if (!alerts.enabled)
    return <p className="mt-1 text-xs text-muted-foreground">{m.off}</p>;
  const newest = alerts.alerts[0];
  if (!newest) return null;
  const time = (ms: number) => readableTime(ms, format);
  return (
    <p role="status" aria-label={m.label} className="mt-2 text-sm">
      {message(m.critical, {
        resource: m.resource[newest.resource],
        time: time(newest.transition_at_ms),
      })}{" "}
      {newest.cleared_at_ms === null
        ? m.consequence
        : message(m.cleared, { time: time(newest.cleared_at_ms) })}
    </p>
  );
}
