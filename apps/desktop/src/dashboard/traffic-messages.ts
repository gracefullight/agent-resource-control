import type { DecisionReason } from "@/bridge/policy.types";
import type { GateReason } from "@/bridge/traffic-polish.types";
import type {
  AdmissionState,
  TrafficClassification,
} from "@/bridge/traffic-scripts.generated";
import {
  trafficClassMessagesKo,
  trafficClassWaitMessagesKo,
  trafficMessagesKo,
  trafficStateMessagesKo,
  trafficWaitMessagesKo,
} from "@/dashboard/traffic-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const trafficMessagesEn = {
  heading: "Traffic admission",
  loading: "Loading scheduling details…",
  unsupported: "Scheduling details are not supported by this daemon.",
  unavailable:
    "Scheduling details unavailable. Execution and reservations are unconfirmed.",
  missing:
    "No scheduling record available. Execution and reservations are unconfirmed.",
  retained: "Last known scheduling details retained.",
  stale: "Current admission unconfirmed.",
  executionStale: "Current execution unconfirmed.",
  recorded: "Last recorded: {status}",
  recordedHelp:
    "Recorded scheduling facts; this read does not refresh process liveness.",
  classification: "Recorded class",
  classUnknown: "Classification unavailable",
  queuedUnknown: "Queued · wait cause unavailable",
  outcome: "Execution outcome recorded",
  bypass: "Scheduling bypassed · mixed workload",
  admissionUnknown: "Scheduling details unavailable; reservations unconfirmed",
  remote: "Remote workload · no local reservation",
  details: "Scheduling and reservation details",
  estimates:
    "Reservations are scheduling estimates, separate from measured usage and operating-system limits.",
  reservation: "Recorded reservation",
  noReservation: "No permit recorded in this snapshot",
  permitActive: "Active · last recorded",
  permitReleased: "Released · last recorded",
  permit: "Permit state",
  root: "Reservation root job",
  generation: "Permit generation",
  cpu: "CPU reservation (millicores)",
  memory: "Memory reservation (bytes)",
  queueWait: "Recorded queue wait (ms)",
  window: "Recorded {class} window",
  sharedCpu: "Shared CPU budget (millicores)",
  sharedMemory: "Shared memory budget (bytes)",
  historicalDecision: "Historical decision: {reason}",
  recordedAt: "Scheduling recorded by daemon",
  receivedAt: "Scheduling received by desktop",
  cancelledBeforeStart: "Cancelled · not started",
};
export const trafficMessages = localized(
  "trafficMessages",
  trafficMessagesEn,
  trafficMessagesKo,
);
export const trafficClassMessagesEn: Record<
  TrafficClassification["classification"],
  string
> = {
  BUILD: "Build",
  TEST: "Test",
  LINT: "Lint",
  TYPECHECK: "Typecheck",
  REMOTE_CI: "Remote CI",
  REMOTE_EXEC: "Remote execution",
  MIXED: "Mixed workload",
  UNKNOWN: "Unresolved workload",
};
export const trafficClassMessages = localized(
  "trafficClassMessages",
  trafficClassMessagesEn,
  trafficClassMessagesKo,
);
export const trafficStateMessagesEn: Record<AdmissionState, string> = {
  QUEUED: trafficMessagesEn.queuedUnknown,
  RESERVED: "Permit granted · command start unconfirmed",
  RUNNING: "Running",
  COMPLETED: trafficMessagesEn.outcome,
  CANCELLED: "Cancelled · execution outcome unconfirmed",
  ABANDONED: "Tracking abandoned · execution outcome unconfirmed",
  UNCONFIRMED: "Admission unconfirmed",
  UNRESERVED: "No local reservation recorded",
};
export const trafficStateMessages = localized(
  "trafficStateMessages",
  trafficStateMessagesEn,
  trafficStateMessagesKo,
);
// The wait causes. The raw gate reasons arrive only through the decision
// history; they are listed so a recorded wait is never shown as unknown.
export type WaitReason =
  | DecisionReason
  | Extract<GateReason, "disk_io_pressure" | "resource_conflict">;
export const trafficWaitMessagesEn: Partial<Record<WaitReason, string>> = {
  memory_pressure: "Waiting for memory",
  fifo: "Waiting for an earlier job",
  class_window: "Waiting for a class slot",
  cpu_budget: "Waiting for shared resources · CPU reservation",
  memory_budget: "Waiting for shared resources · memory reservation",
  disk_io_pressure: "Waiting for disk activity to settle",
  resource_conflict: "Waiting for an exclusive resource held by another job",
};
export const trafficWaitMessages = localized(
  "trafficWaitMessages",
  trafficWaitMessagesEn,
  trafficWaitMessagesKo,
);
export const trafficClassWaitMessagesEn: Partial<
  Record<TrafficClassification["classification"], string>
> = {
  BUILD: "Waiting for another build",
  TEST: "Waiting for another test",
  LINT: "Waiting for another lint check",
  TYPECHECK: "Waiting for another typecheck",
};
export const trafficClassWaitMessages = localized(
  "trafficClassWaitMessages",
  trafficClassWaitMessagesEn,
  trafficClassWaitMessagesKo,
);
