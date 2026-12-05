import type { Widen } from "@/locale/localized-catalog";
import type { trayMessagesEn } from "@/shell/tray-messages";

export const trayMessagesKo: Widen<typeof trayMessagesEn> = {
  openDashboard: "대시보드 열기",
  quitDesktop: "데스크톱 종료 (데몬은 계속 실행)",
  tooltip: "Agent Resource Control",
};
