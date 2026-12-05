import type {
  trafficClassMessagesEn,
  trafficClassWaitMessagesEn,
  trafficMessagesEn,
  trafficStateMessagesEn,
  trafficWaitMessagesEn,
} from "@/dashboard/traffic-messages";
import type { Widen } from "@/locale/localized-catalog";

export const trafficMessagesKo: Widen<typeof trafficMessagesEn> = {
  heading: "트래픽 승인",
  loading: "스케줄링 상세를 불러오는 중…",
  unsupported: "이 데몬은 스케줄링 상세를 지원하지 않습니다.",
  unavailable:
    "스케줄링 상세를 사용할 수 없습니다. 실행과 예약 상태는 확인되지 않았습니다.",
  missing: "스케줄링 기록이 없습니다. 실행과 예약 상태는 확인되지 않았습니다.",
  retained: "마지막으로 알려진 스케줄링 상세를 유지합니다.",
  stale: "현재 승인 상태가 확인되지 않았습니다.",
  executionStale: "현재 실행 상태가 확인되지 않았습니다.",
  recorded: "마지막 기록: {status}",
  recordedHelp:
    "기록된 스케줄링 사실입니다. 이 조회는 프로세스 생존 여부를 새로 확인하지 않습니다.",
  classification: "기록된 유형",
  classUnknown: "분류를 사용할 수 없음",
  queuedUnknown: "대기 중 · 대기 원인을 알 수 없음",
  outcome: "실행 결과가 기록됨",
  bypass: "스케줄링 우회 · 혼합 워크로드",
  admissionUnknown: "스케줄링 상세를 사용할 수 없음. 예약 상태는 확인되지 않음",
  remote: "원격 워크로드 · 로컬 예약 없음",
  details: "스케줄링 및 예약 상세",
  estimates:
    "예약은 스케줄링 추정치이며 측정된 사용량이나 운영체제 한도와는 별개입니다.",
  reservation: "기록된 예약",
  noReservation: "이 스냅샷에는 기록된 허가가 없습니다",
  permitActive: "활성 · 마지막 기록",
  permitReleased: "해제됨 · 마지막 기록",
  permit: "허가 상태",
  root: "예약 루트 작업",
  generation: "허가 세대",
  cpu: "CPU 예약 (밀리코어)",
  memory: "메모리 예약 (바이트)",
  queueWait: "기록된 대기열 대기 시간 (ms)",
  window: "기록된 {class} 실행 창",
  sharedCpu: "공유 CPU 예산 (밀리코어)",
  sharedMemory: "공유 메모리 예산 (바이트)",
  historicalDecision: "과거 결정: {reason}",
  recordedAt: "데몬이 스케줄링을 기록한 시각",
  receivedAt: "데스크톱이 스케줄링을 받은 시각",
  cancelledBeforeStart: "취소됨 · 시작되지 않음",
};

export const trafficClassMessagesKo: Widen<typeof trafficClassMessagesEn> = {
  BUILD: "Build",
  TEST: "Test",
  LINT: "Lint",
  TYPECHECK: "Typecheck",
  REMOTE_CI: "원격 CI",
  REMOTE_EXEC: "원격 실행",
  MIXED: "혼합 워크로드",
  UNKNOWN: "분류되지 않은 워크로드",
};

export const trafficStateMessagesKo: Widen<typeof trafficStateMessagesEn> = {
  QUEUED: "대기 중 · 대기 원인을 알 수 없음",
  RESERVED: "허가 부여됨 · 명령 시작은 확인되지 않음",
  RUNNING: "실행 중",
  COMPLETED: "실행 결과가 기록됨",
  CANCELLED: "취소됨 · 실행 결과는 확인되지 않음",
  ABANDONED: "추적 중단됨 · 실행 결과는 확인되지 않음",
  UNCONFIRMED: "승인 상태가 확인되지 않음",
  UNRESERVED: "기록된 로컬 예약 없음",
};

export const trafficWaitMessagesKo: Widen<typeof trafficWaitMessagesEn> = {
  memory_pressure: "메모리를 기다리는 중",
  fifo: "앞선 작업을 기다리는 중",
  class_window: "유형별 슬롯을 기다리는 중",
  cpu_budget: "공유 리소스를 기다리는 중 · CPU 예약",
  memory_budget: "공유 리소스를 기다리는 중 · 메모리 예약",
  disk_io_pressure: "디스크 활동이 잦아들기를 기다리는 중",
  resource_conflict: "다른 작업이 점유한 단독 리소스를 기다리는 중",
};

export const trafficClassWaitMessagesKo: Widen<
  typeof trafficClassWaitMessagesEn
> = {
  BUILD: "다른 Build를 기다리는 중",
  TEST: "다른 Test를 기다리는 중",
  LINT: "다른 Lint 검사를 기다리는 중",
  TYPECHECK: "다른 Typecheck를 기다리는 중",
};
