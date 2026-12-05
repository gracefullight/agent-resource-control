import type {
  jobMeterMessagesEn,
  missingCoverageMessagesEn,
  unknownAccountingMessagesEn,
} from "@/dashboard/job-meter-messages";
import type { Widen } from "@/locale/localized-catalog";

export const jobMeterMessagesKo: Widen<typeof jobMeterMessagesEn> = {
  title: "작업 측정값",
  cpu: "사용한 CPU",
  run: "실행 경과 시간",
  queue: "대기열 대기 시간",
  cpuHelp: "사용자 + 시스템 CPU 누적값(코어·초)입니다.",
  runHelp:
    "프로세스 시작부터 종료까지의 단조 시계 구간이며 정지된 시간을 포함하고 대기열 대기 시간은 제외합니다.",
  queueHelp: "실행 시간과 별도로 기록됩니다.",
  loading: "작업 측정값을 불러오는 중…",
  refreshing: "작업 측정값을 새로고치는 중…",
  current: "최근 조회를 받음",
  unavailable: "작업 측정값을 사용할 수 없음",
  unsupported: "이 데몬은 작업 측정값을 지원하지 않습니다.",
  none: "기록된 작업 측정값이 없습니다.",
  missing: "일치하는 작업 측정값이 없습니다.",
  missingHelp:
    "측정값이 없다고 해서 만료되었거나 명령이 실행되지 않았다고 단정할 수는 없습니다.",
  expired: "작업 측정값이 90일 메타데이터 정책에 따라 만료되었습니다.",
  retained: "마지막으로 기록된 측정값",
  received: "데스크톱이 측정값을 받은 시각",
  lookup: "데스크톱이 최근 측정값 조회를 받은 시각",
  complete: "기록된 범위에서 완전함",
  partial: "부분적 — {reason}",
  coverageUnknown: "범위를 알 수 없음 — {reason}",
  scope: "집계 범위",
  scopeHelp:
    "CLI가 소유한 자식 프로세스와 네이티브 wait로 전파된 CPU입니다. 분리되었거나 관측되지 않은 작업은 빠질 수 있습니다.",
  basis: "귀속 근거",
  basisHelp: "CLI가 소유한 자식 프로세스의 네이티브 종료 집계입니다.",
  details: "집계 상세",
  user: "사용자 CPU",
  system: "시스템 CPU",
  total: "정확한 CPU 사용량",
  exactRun: "정확한 실행 경과 시간",
  exactQueue: "정확한 대기열 대기 시간",
  queueBasis: "대기열 기준 / 시계",
  observer: "CLI 관찰자 식별 정보",
  child: "소유한 자식 프로세스 식별 정보",
  process: "PID {pid} · 시작 토큰 {token} · 부팅 {boot}",
  report: "보고서 ID",
  terminated: "네이티브 종료가 기록됨",
  included: "집계 루트 {root}에 포함됨. 합산 대상 아님.",
  root: "집계 루트 {root}",
  unverified: "집계 계보가 확인되지 않음. 합산 대상 아님.",
  announcement: "작업 측정값: {state}",
};

export const missingCoverageMessagesKo: Widen<
  typeof missingCoverageMessagesEn
> = {
  unobserved_descendants: "관측되지 않은 하위 프로세스가 빠졌을 수 있음",
  detached_descendants: "분리된 하위 프로세스는 집계되지 않음",
  native_usage_unavailable: "네이티브 CPU 집계를 사용할 수 없음",
  run_duration_unavailable: "실행 시간을 사용할 수 없음",
  lineage_unverified: "집계 계보가 확인되지 않음",
  interrupted: "집계가 중단됨",
  unsupported: "네이티브 집계를 지원하지 않음",
};

export const unknownAccountingMessagesKo: Widen<
  typeof unknownAccountingMessagesEn
> = {
  legacy: "이전 방식의 측정값을 사용할 수 없음",
  interrupted: "집계가 중단되어 종료 측정값이 기록되지 않았습니다.",
  unavailable: "기록된 작업 측정값이 없습니다.",
  not_terminated: "종료 집계를 기다리는 중입니다.",
  unsupported: "이 데몬은 작업 측정값을 지원하지 않습니다.",
};
