import type {
  decisionReasonMessagesEn,
  fallbackReasonMessagesEn,
  learningReasonMessagesEn,
  policyMessagesEn,
  policyReasonMessagesEn,
} from "@/dashboard/policy-messages";
import type { Widen } from "@/locale/localized-catalog";

export const policyMessagesKo: Widen<typeof policyMessagesEn> = {
  heading: "메모리 승인",
  waiting: "메모리를 기다리는 중",
  recovery:
    "메모리에 여유가 생기면 자동으로 시작합니다. 다른 대기열 규칙은 계속 적용됩니다.",
  held: "메모리를 많이 쓰는 새 작업이 메모리를 기다리고 있습니다.",
  l0: "초기 정책 적용 중 (L0)",
  stale: "오래된 정책 · 현재 승인 상태가 확인되지 않음",
  unsupported: "이 데몬은 메모리 승인 상세를 지원하지 않습니다.",
  unknown: "메모리 승인 상태를 알 수 없습니다.",
  retained:
    "마지막으로 알려진 정책을 유지합니다. 현재 승인 상태는 확인되지 않았습니다.",
  historicalHold:
    "마지막으로 기록된 결정: 메모리 대기. 현재 대기 중임을 확인하는 것은 아닙니다.",
  details: "정책 및 관측 상세",
};

export const policyReasonMessagesKo: Widen<typeof policyReasonMessagesEn> = {
  pressure_normal: "최신 메모리 측정값: 정상",
  pressure_warning: "최신 메모리 측정값: 경고",
  memory_critical: "최신 메모리 측정값: 위험",
  observation_missing: "메모리 측정값 없음",
  observation_stale: "메모리 측정값이 오래됨",
  observation_failed: "메모리 측정 실패",
  observation_unsupported: "메모리 측정을 지원하지 않음",
  observation_denied: "메모리 측정 권한 거부됨",
  observation_invalid: "메모리 측정값이 올바르지 않음",
  sampler_mismatch: "메모리 샘플러 식별 정보 불일치",
  clock_invalid: "메모리 관측 시계가 올바르지 않음",
};

export const decisionReasonMessagesKo: Widen<typeof decisionReasonMessagesEn> =
  {
    memory_pressure: "메모리를 기다리는 중",
    fifo: "앞선 작업을 기다리는 중",
    class_window: "유형별 슬롯을 기다리는 중",
    cpu_budget: "CPU 예약을 기다리는 중",
    memory_budget: "메모리 예약을 기다리는 중",
    admitted: "허가 부여됨",
    existing_reservation: "기존 예약 사용 중",
    running: "실행 중인 작업 유지됨",
    remote: "원격 워크로드 우회",
    unknown: "알 수 없는 워크로드 우회",
    unsupported: "지원되지 않는 워크로드 우회",
    cancelled: "취소됨",
  };

export const learningReasonMessagesKo: Widen<typeof learningReasonMessagesEn> =
  {
    learned_estimate: "이전 실행에서 학습한 메모리 추정치로 시작했습니다",
    window_shrunk:
      "동시에 실행할 수 있는 이 유형의 작업이 줄어 슬롯을 기다리는 중입니다",
    window_grown: "최근 정상 실행으로 얻은 추가 슬롯에서 시작했습니다",
    reservation_raised:
      "실행 중인 작업이 예상보다 메모리를 더 써서 예약을 늘렸습니다",
    fallback_l0: "안전 기본값 사용 중",
    learning_disabled: "학습이 꺼져 있어 안전 기본 정책을 사용합니다",
    foreground_headroom_raised:
      "이제 직접 하는 포그라운드 작업을 위해 더 많은 여유를 남겨 둡니다",
    foreground_headroom_lowered:
      "이제 직접 하는 포그라운드 작업을 위해 남겨 두는 여유가 줄었습니다",
    expected_time_backfill:
      "먼저 시작함: 다음 대기 작업이 시작되기 전에 끝날 것으로 예상됩니다",
    exploration: "안전한 다른 병렬 작업 수를 시험하면서 시작했습니다",
    budget_exhausted: "탐색 일시 중지: 예산을 모두 사용했습니다",
    policy_rolled_back: "이전 학습 정책 버전으로 되돌렸습니다",
    host_profile_rescaled:
      "다른 Mac에서 학습한 값을 이 Mac에 맞게 조정했습니다",
    host_profile_low_confidence:
      "다른 Mac에서 학습한 값은 이 Mac에서 사용하지 않았습니다",
    rebuild_cost_ordered: "다시 만드는 데 오래 걸리는 캐시는 나중에 정리합니다",
  };

export const fallbackReasonMessagesKo: Widen<typeof fallbackReasonMessagesEn> =
  {
    under_prediction_critical:
      "메모리가 위험 수준일 때 작업이 예측보다 더 많은 메모리를 사용했습니다",
    failure_rate_regression: "최근 실패한 작업이 이전보다 늘었습니다",
    swap_growth_regression: "최근 실행에서 스왑 사용량이 늘었습니다",
    invalid_learned_policy: "학습된 값이 안전 한계를 벗어났습니다",
    foreground_wait_regression:
      "변경 후 포그라운드 작업의 대기 시간이 길어졌습니다",
  };
