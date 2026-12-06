// ADR-012 (Phase 5 Lane C): the daemon's resource controls on this platform.
// A control the platform does not enforce reads "Not supported" (the Meter's
// existing label, reused), never a percentage or a meter.
import { resourceCapabilityMessagesKo } from "@/dashboard/resource-capability-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const resourceCapabilityMessagesEn = {
  label: "Resource controls",
  description:
    "What ARC can enforce on this computer. ARC protects your system by holding new jobs, not by capping running ones.",
  control: {
    hard_ram_limit: "Hard memory limit",
    hard_process_group_limit: "Hard process-group limit",
    process_group_control: "Stopping a job's processes",
    admission_priority_control: "Admission and priority control",
  },
  supported: "Supported",
  partial: "Partial: identity check, then an OS signal",
} as const;
export const resourceCapabilityMessages = localized(
  "resourceCapabilityMessages",
  resourceCapabilityMessagesEn,
  resourceCapabilityMessagesKo,
);
