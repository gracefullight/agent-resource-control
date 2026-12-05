import type {
  explanationMessagesEn,
  negotiatedReasonMessagesEn,
  pressureMessagesEn,
} from "@/dashboard/decision-explanation-messages";
import type { Widen } from "@/locale/localized-catalog";

export const negotiatedReasonMessagesKo: Widen<
  typeof negotiatedReasonMessagesEn
> = {
  start_rate: "대기 중: 작업이 몰린 뒤 시작 속도를 조절하고 있습니다",
  project_fair_turn: "프로젝트별 공정 순서에 따라 시작했습니다",
  vendor_fair_turn: "에이전트별 공정 순서에 따라 시작했습니다",
  foreground_preference: "포그라운드 작업이어서 먼저 시작했습니다",
  short_job_preference: "짧은 작업이어서 먼저 시작했습니다",
  backfill: "여유 용량에서 시작했습니다",
  expected_time_backfill:
    "먼저 시작함: 다음 대기 작업이 시작되기 전에 끝날 것으로 예상됩니다",
  aged_turn: "순서를 기다린 뒤 시작했습니다",
  disk_io_pressure: "디스크 활동이 잦아들기를 기다리는 중입니다",
  resource_conflict: "다른 작업이 점유한 단독 리소스를 기다리는 중입니다",
  coalesced: "이미 실행 중이던 동일한 명령에 합류했습니다",
  superseded: "취소됨: 더 새로운 동일 명령이 대신했습니다",
};

export const explanationMessagesKo: Widen<typeof explanationMessagesEn> = {
  heading: "이 결정의 이유",
  details: "측정된 근거",
  recorded: "기록된 결정",
  learnedSuffix: "학습됨, 샘플 {count}개",
  learnedSuffixOne: "학습됨, 샘플 1개",
  safeDefaults: "안전 기본값 사용 중",
  pressureCause: "메모리 측정값 {pressure}",
  unknown: "알 수 없음",
  none: "없음",
  learned: "학습됨",
  default: "기본값",
  memoryEstimate: "메모리 추정치 (평균)",
  memoryP95: "메모리 추정치 (P95)",
  cpuEstimate: "CPU 추정치 (밀리코어)",
  memoryReservation: "메모리 예약 (이전 → 이후)",
  cpuReservation: "CPU 예약, 밀리코어 (이전 → 이후)",
  window: "실행 창 (이전 → 이후)",
  windowReason: "실행 창 사유",
  windowUnchanged: "변경 없음",
  windowShrunk:
    "실행 창이 {before}에서 {after}(으)로 줄어 슬롯을 기다리는 중입니다",
  windowReduced: "실행 창이 줄었습니다",
  windowIncreased: "실행 창이 늘었습니다",
  windowDefault: "기본 실행 창을 사용 중입니다",
  windowFallback: "기본 실행 창을 사용 중입니다. {cause}.",
  confidence: "신뢰도",
  samples: "샘플",
  fallback: "대체 사유",
  pressure: "메모리 압력",
  policyVersion: "학습 정책 버전",
  noEvidence: "이 결정에 대해 기록된 학습 근거가 없습니다.",
  expectedCompletion: "완료 예상",
  waitingStart: "다음 대기 작업이 시작할 수 있는 시각",
  estimateBasis: "소요 시간 추정",
  headroom: "포그라운드 작업을 위해 남겨 둔 여유 (이전 → 이후)",
  foregroundWait: "포그라운드 대기 시간 (기록)",
  explorationBudget: "탐색 예산 (이전 → 이후)",
  policyVersionChange: "학습 정책 버전 (이전 → 이후)",
  hostProfile: "이 Mac",
  learnedHostProfile: "학습한 환경",
  hostProfileValue: "코어 {cores}개, 메모리 {memory}",
  rebuildCost: "재빌드 비용 (CPU, 시간)",
  unavailable: "결정 기록을 읽을 수 없습니다.",
};

export const pressureMessagesKo: Widen<typeof pressureMessagesEn> = {
  normal: "정상",
  warning: "경고",
  critical: "위험",
};
