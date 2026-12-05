import type { pressureAlertMessagesEn } from "@/dashboard/pressure-alert-messages";
import type { Widen } from "@/locale/localized-catalog";

export const pressureAlertMessagesKo: Widen<typeof pressureAlertMessagesEn> = {
  label: "리소스 압력 알림",
  resource: { memory: "메모리", disk: "디스크" },
  critical: "{resource} 압력이 {time}에 위험 수준이 되었습니다.",
  consequence: "새 Build와 Test는 대기하며, 실행 중인 작업은 계속됩니다.",
  cleared: "{time}에 해제되었습니다.",
  off: "리소스 압력 알림이 꺼져 있습니다. 알림을 기록하지 않습니다.",
  unavailable: "압력 알림을 읽을 수 없습니다.",
};
