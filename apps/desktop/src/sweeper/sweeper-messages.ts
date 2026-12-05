// English fallback strings of the Sweeper & Privacy destination (contract).
// Each lane keeps its own strings beside its component.
import { localized } from "@/locale/localized-catalog";
import { sweeperMessagesKo } from "@/sweeper/sweeper-messages.ko";

export const sweeperMessagesEn = {
  title: "Sweeper & Privacy",
  intro:
    "Automatic cleanup of development leftovers and anonymous usage statistics.",
  permanent:
    "Permanent removal: swept files, agent chat histories, rebuildable caches and Docker resources do not go to the Trash and are gone for good.",
} as const;
export const sweeperMessages = localized(
  "sweeperMessages",
  sweeperMessagesEn,
  sweeperMessagesKo,
);
