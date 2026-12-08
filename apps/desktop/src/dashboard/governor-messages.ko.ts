import type { governorMessagesEn } from "@/dashboard/governor-messages";
import type { Widen } from "@/locale/localized-catalog";

export const governorMessagesKo: Widen<typeof governorMessagesEn> = {
  label: "Agent Resource Control",
  checking: "Governor 확인 중…",
  active: "활성",
  paused: "일시 중지됨",
  unavailable: "Governor를 사용할 수 없음",
  applyingPause: "일시 중지를 적용하는 중…",
  applyingResume: "재개를 적용하는 중…",
  uncertain: "변경을 확인하지 못했습니다. Governor를 확인하는 중…",
  pauseRejected:
    "Governor를 일시 중지하지 못했습니다. 이전에 확인된 설정을 유지합니다.",
  resumeRejected:
    "Governor를 재개하지 못했습니다. 이전에 확인된 설정을 유지합니다.",
  rejectionReasons: {
    REVISION_EXHAUSTED: "스위치 리비전 한도에 도달했습니다.",
    RECEIPT_CAPACITY: "변경 영수증 한도에 도달했습니다.",
    before_dispatch: "요청이 전달되기 전에 거부되었습니다.",
  },
  conflict:
    "다른 클라이언트가 Governor를 변경했습니다. 현재 확인된 설정을 표시합니다.",
  unknownOutcome:
    "현재 설정을 확인했습니다. 이전 변경의 결과는 알 수 없습니다.",
  activeHelp:
    "스케줄링을 일시 중지하면 지원되는 대기 작업이 진행됩니다. 실행 중인 작업과 사용량 측정은 계속됩니다. 자동 정리는 계속 실행됩니다.",
  pausedHelp:
    "스케줄링이 일시 중지되었습니다. 지원되는 대기 작업은 다시 제출하지 않아도 진행됩니다. 실행 중인 작업과 사용량 측정은 계속됩니다. 일시 중지된 동안에는 새 정리가 시작되지 않습니다.",
  resumeHelp:
    "재개하면 승인 규칙이 복원되며, 규칙이 허용할 때 대기 작업이 시작됩니다.",
  lastConfirmed: "마지막으로 확인된 설정",
  lastCheck: "Governor 확인 시각",
  diagnostics: "Governor 진단",
  revision: "스위치 리비전",
};
