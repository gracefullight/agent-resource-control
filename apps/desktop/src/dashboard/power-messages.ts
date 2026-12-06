// NFR-028 (Phase 5 Lane C): the host power state the daemon's Meter sampled
// and why learning holds parallel jobs steady. A missing battery shows no
// level, never 0%.
import { powerMessagesKo } from "@/dashboard/power-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const powerMessagesEn = {
  label: "Power",
  source: { ac: "On power adapter", battery: "On battery" },
  battery: "Battery {percent}%",
  reason: {
    on_battery: "On battery: ARC is holding parallel jobs steady.",
    low_power_mode: "Low Power Mode: ARC is holding parallel jobs steady.",
    thermal_serious:
      "Running hot: ARC is holding parallel jobs steady until the Mac cools down.",
  },
  normal: "ARC can adjust parallel jobs as it learns.",
} as const;
export const powerMessages = localized(
  "powerMessages",
  powerMessagesEn,
  powerMessagesKo,
);
