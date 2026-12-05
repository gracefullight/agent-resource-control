import type {
  effectMetricMessagesEn,
  estimateQuantityMessagesEn,
  estimateUnavailableMessagesEn,
  learningEffectMessagesEn,
} from "@/dashboard/learning-effect-messages";
import type { Widen } from "@/locale/localized-catalog";

export const learningEffectMessagesKo: Widen<typeof learningEffectMessagesEn> =
  {
    heading: "학습 효과",
    loading: "학습 효과를 읽는 중…",
    unavailable: "학습 효과를 읽을 수 없습니다.",
    noData: "데이터 없음",
    coreHoursHeading: "CPU 코어·시간당 완료된 작업",
    coreHoursWindow: "최근 24시간 (UTC 기준 시 단위)",
    coreHoursValue: "코어·시간당 작업 {value}개",
    coreHoursBasis:
      "완료된 작업 {completed}개 중 {measured}개 측정됨. CPU {hours} 코어·시간.",
    coreHoursNoCpu:
      "완료된 작업 {completed}개 중 {measured}개 측정됨. 기록된 CPU 코어·시간이 없습니다.",
    estimateHeading: "학습 모델 기반 추정",
    notMeasured: "측정된 절감량이 아님",
    estimateUnavailable: "사용할 수 없음 ({reason})",
    estimateValue: "{quantity}: 정적 L0 {staticL0} · 학습 {learned}",
    estimateValueUnknown: "알 수 없음",
    estimateCores: "{value}코어",
    basisSamples: "학습 샘플: {count}",
    basisConfidence: "신뢰도: {percent}%",
    basisVersion: "정책 버전: {version}",
    basisVersionNone: "정책 버전: 기록 없음",
    basisInputs:
      "입력: 기록된 승인 결정 {decisions}건, 학습된 워크로드 시그니처 {signatures}개, 정적 정책 {policy}와 비교.",
    basisWindow: "결정 구간 (Unix ms): {start}–{end}",
    tableHeading: "학습 전후에 기록된 지표",
    tableHelp:
      "각 칸은 기록된 값과 샘플 수입니다. 이 표는 기록된 내용을 보여 줄 뿐 같은 워크로드의 실행을 서로 비교하지 않습니다.",
    metricColumn: "지표",
    beforeColumn: "학습 전",
    afterColumn: "학습 후",
    samples: "샘플 {count}개",
    captionActivation: "기록된 학습 활성화 시점({time})을 기준으로 나눴습니다.",
    captionVersion:
      "처음 기록된 학습 정책 버전 {id}({time})을 기준으로 나눴습니다.",
    captionNone:
      "기록된 학습 활성화나 학습 정책 버전이 없어 나눌 기준이 없습니다.",
    activeVersion: "활성 학습 정책 버전: {id}.",
    activeVersionRolledBack: "활성 학습 정책 버전: {id} ({from}에서 되돌림).",
    activeVersionNone: "활성 학습 정책 버전이 없습니다.",
  };

export const effectMetricMessagesKo: Widen<typeof effectMetricMessagesEn> = {
  prediction_error_percent: {
    label: "예측 오차 (평균 절대값)",
    unit: "%",
  },
  jobs_per_core_hour: { label: "CPU 코어·시간당 작업", unit: "" },
  pressure_events: { label: "메모리 압력 이벤트", unit: "" },
  swap_events: { label: "스왑이 늘어난 작업", unit: "" },
  queue_wait_ms: { label: "대기열 대기 시간 (평균)", unit: "ms" },
};

export const estimateQuantityMessagesKo: Widen<
  typeof estimateQuantityMessagesEn
> = {
  queue_wait_ms: "승인된 작업당 대기열 대기 시간",
  reserved_memory_bytes: "승인된 작업당 예약 메모리",
  reserved_cpu_millis: "승인된 작업당 예약 CPU",
};

export const estimateUnavailableMessagesKo: Widen<
  typeof estimateUnavailableMessagesEn
> = {
  no_recorded_decisions: "기록된 학습 승인 결정이 없음",
  no_learned_samples: "기록된 결정에 대한 학습 샘플이 없음",
};
