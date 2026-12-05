// NFR-020: the tray menu and tooltip text. The Rust side owns the tray and
// shows English until the WebView sends these through `tray_set_labels`.
import { localized } from "@/locale/localized-catalog";
import { trayMessagesKo } from "@/shell/tray-messages.ko";

export const trayMessagesEn = {
  openDashboard: "Open Dashboard",
  quitDesktop: "Quit Desktop (Daemon continues)",
  tooltip: "Agent Resource Control",
} as const;
export const trayMessages = localized(
  "trayMessages",
  trayMessagesEn,
  trayMessagesKo,
);
