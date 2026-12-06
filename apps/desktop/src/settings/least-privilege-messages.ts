// Phase 5 Lane A (R-019, SRS L3400): the least-privilege warning strings.
// English is the source of truth; the Korean catalog is typed against it.
// The recovery command is shown verbatim from the daemon's setup.status
// reply, never translated.
import type {
  LeastPrivilegeReason,
  ReducedCapability,
} from "@/bridge/install-release.generated";
import { localized } from "@/locale/localized-catalog";
import { leastPrivilegeMessagesKo } from "@/settings/least-privilege-messages.ko";

export const leastPrivilegeMessagesEn = {
  title: "ARC is running with reduced privileges",
  reasons: {
    flag: "ARC was installed without the login service (--no-login-service).",
    launchctl_refused: "macOS refused to register ARC's login service.",
  } satisfies Record<LeastPrivilegeReason, string>,
  reduced: {
    login_service:
      "No login service: ARC starts only when you open it, not when you log in.",
  } satisfies Record<ReducedCapability, string>,
  reducedLabel: "Reduced capabilities",
  recovery: "To restore full mode, run:",
};

export const leastPrivilegeMessages = localized(
  "leastPrivilegeMessages",
  leastPrivilegeMessagesEn,
  leastPrivilegeMessagesKo,
);
