import type { Widen } from "@/locale/localized-catalog";
import type {
  policySwitchLabelsEn,
  settingsMessagesEn,
} from "@/settings/settings-messages";

export const policySwitchLabelsKo: Widen<typeof policySwitchLabelsEn> = {
  "traffic.adaptive": "적응형 실행 창",
  "traffic.foreground_priority": "포그라운드 작업 우선",
  "traffic.start_rate_control": "작업 폭주 완화",
  "learning.enabled": "로컬 워크로드 학습",
  "notifications.critical_pressure": "리소스 압력 알림",
  "diagnostics.local": "로컬 진단 정보 보관",
  "meter.enabled": "에이전트 사용량 측정",
  "traffic.enabled": "Build 및 Test 트래픽 제어",
  "traffic.detect_build": "Build 감지",
  "traffic.detect_test": "Test 감지",
  "traffic.detect_lint": "Lint 및 Typecheck 감지",
  "notifications.cleanup": "정리 요약 알림",
  "startup.daemon": "로그인 시 Governor 시작",
  "startup.desktop": "메뉴 막대 / 트레이에 ARC 표시",
};

export const settingsMessagesKo: Widen<typeof settingsMessagesEn> = {
  title: "설정",
  intro:
    "모든 정책은 스위치입니다. 각 스위치는 ARC가 확인한 설정을 보여 주며, 변경은 ARC가 수락한 뒤에만 표시됩니다. 한도, 실행 창, 임계값은 이 Mac에서 자동으로 조정됩니다.",
  trafficGroup: "Build, Test 및 트래픽",
  learningGroup: "학습",
  gcGroup: "GC (Sweeper)",
  systemGroup: "개인정보 및 시스템",
  telemetryLabel: "익명 사용 통계 공유",
  adaptivePaused: "학습이 꺼져 있는 동안 적응형 실행 창이 일시 중지됩니다",
  foregroundDefaultHeadroom:
    "학습이 꺼져 있는 동안 포그라운드 우선은 기본 여유 공간을 사용합니다",
  learningLocal:
    "학습된 추정치는 이 Mac의 Build와 Test에서만 만들어지며 이 Mac 밖으로 나가지 않습니다.",
  criticalPressureHelp:
    "꺼짐: ARC가 리소스 압력 알림을 기록하지 않습니다. 켜짐: 메모리 또는 디스크 압력이 위험 수준이 되면 알림을 기록하고 대시보드에 표시합니다.",
  diagnosticsHelp:
    "꺼짐: ARC가 새 진단 항목을 기록하지 않으며, 이미 보관된 항목은 삭제되지 않습니다. 켜짐: 오류와 거부된 작업을 민감한 정보를 가린 작은 로그로 이 Mac의 ARC 데이터 폴더에 보관합니다. 아무것도 전송하지 않습니다.",
  detectOffHelp:
    "Build 및 Test 트래픽 제어가 꺼져 있는 동안에는 영향이 없습니다",
  learningPausedHelp: "사용량 측정이 꺼져 있는 동안 일시 중지됩니다",
  trafficOffHelp:
    "명령이 대기열 없이 그대로 실행됩니다. 정리는 계속 실행됩니다. 모든 것을 일시 중지하려면 Agent Resource Control을 사용하세요.",
  startupDesktopHelp:
    "꺼짐: 로그인할 때 ARC 창과 메뉴 막대 아이콘이 열리지 않습니다. 지금 열려 있는 앱은 그대로 유지됩니다.",
  startupDaemonHelp:
    "꺼짐: 로그인할 때 Governor가 시작되지 않습니다. 로그아웃할 때까지는 계속 실행됩니다.",
  cleanupNotificationsHelp:
    "꺼짐: ARC가 정리 요약을 기록하지 않으며, 정리 카운터는 계속 갱신됩니다. 켜짐: 무언가를 삭제한 정리마다 요약이 ARC에 표시됩니다.",
  meterHelp:
    "꺼짐: ARC가 사용량 기록을 중단하며, 이미 기록된 데이터는 유지됩니다. 리소스 보호는 계속 실행됩니다.",
  lockedTitle: "항상 켜짐 (잠김)",
  lockedRule: "{rule} — 항상 켜짐 (잠김)",
  lockedHelp: "이 안전 정책은 설정이 아니며 끌 수 없습니다.",
};
