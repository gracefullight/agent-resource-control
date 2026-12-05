// notifications.critical_pressure: the in-app resource pressure alert shown
// beside the Meter's memory pressure line. One entry for the newest alert; the
// consequence is stated, and a cleared alert says when it cleared.
import { pressureAlertMessagesKo } from "@/dashboard/pressure-alert-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const pressureAlertMessagesEn = {
  label: "Resource pressure alert",
  resource: { memory: "Memory", disk: "Disk" },
  critical: "{resource} pressure became Critical at {time}.",
  consequence: "New builds and tests wait; running jobs continue.",
  cleared: "Cleared at {time}.",
  off: "Resource pressure alerts are off. No alert is recorded.",
  unavailable: "Pressure alerts could not be read.",
} as const;
export const pressureAlertMessages = localized(
  "pressureAlertMessages",
  pressureAlertMessagesEn,
  pressureAlertMessagesKo,
);
