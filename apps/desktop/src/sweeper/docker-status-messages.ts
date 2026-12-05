// NFR-020: the Docker Sweep availability panel text (SWP-032, AT-SWP-20).
// Docker last-use times are Estimated.
import { localized } from "@/locale/localized-catalog";
import { dockerStatusMessagesKo } from "@/sweeper/docker-status-messages.ko";

export const dockerStatusMessagesEn = {
  title: "Sweep Unused Docker Resources",
  available: "Available on the local Docker engine.",
  unavailable: "Unavailable",
  unavailableWithReason: "Unavailable: {reason}",
  loading: "Checking Docker…",
  failed: "Docker status could not be read.",
  switchOn: "Switch on",
  switchOff: "Switch off",
  namedOn: "Also Delete Named Volumes: on",
  namedOff: "Also Delete Named Volumes: off",
  switches: "{switch} · {named}",
  lastChecked: "Last checked",
  nextCheck: "Next check",
  labelled: "{label}: {time}",
  utc: "{time} UTC",
  estimated:
    "Docker does not record when an image or volume was last used; ARC's last-use times are Estimated.",
} as const;
export const dockerStatusMessages = localized(
  "dockerStatusMessages",
  dockerStatusMessagesEn,
  dockerStatusMessagesKo,
);
