// Switch catalogue Lane B (SRS 15.5 L2127 meter.enabled; SRS 15.8 "never
// show unknown as 0"): the Meter view's paused state.
import { meterMeasurementMessagesKo } from "@/dashboard/meter-measurement-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const meterMeasurementMessagesEn = {
  status: "Measurement paused",
  paused:
    "Measurement paused. Earlier data is kept. Turn on Measure Agent Usage in Settings to resume.",
  pausedAt: "Paused at",
} as const;
export const meterMeasurementMessages = localized(
  "meterMeasurementMessages",
  meterMeasurementMessagesEn,
  meterMeasurementMessagesKo,
);
