// Lane A: user-facing strings of the per-vendor switch control (VND-014).
// The CLI and the Plugins view use the same wording for the same state.
import { localized } from "@/locale/localized-catalog";
import { pluginsSwitchMessagesKo } from "@/plugins/plugins-switch-messages.ko";

export const pluginsSwitchMessagesEn = {
  label: "Handle {vendor} with ARC",
  on: "On · ARC handles this vendor's hook events",
  off: "Off · commands pass through unchanged; hook stays installed",
  unavailable: "Unavailable",
  unavailableHelp:
    "The switch is shown again once the daemon confirms it. Refresh vendors to check.",
  applying: "Applying…",
  rejected: "Not changed · the daemon refused the request",
  uncertain: "Outcome unknown · checking the daemon again",
  help: "Pausing keeps the hook installed. Turn it back on here or with arcctl plugins enable {command}.",
} as const;
export const pluginsSwitchMessages = localized(
  "pluginsSwitchMessages",
  pluginsSwitchMessagesEn,
  pluginsSwitchMessagesKo,
);
