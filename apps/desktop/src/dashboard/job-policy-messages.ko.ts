import type { jobPolicyMessagesEn } from "@/dashboard/job-policy-messages";
import type { Widen } from "@/locale/localized-catalog";

export const jobPolicyMessagesKo: Widen<typeof jobPolicyMessagesEn> = {
  retainedAvailability: "유지 중인 관측 가용성",
  availability: "관측 가용성",
  retainedPressure: "유지 중인 압력",
  pressure: "압력",
  observationAge: "관측 경과 시간 (ms)",
  freshnessLimit: "유효 기간 한도 (ms)",
  observedMonotonic: "관측 시각 단조 시계 (ms)",
  observedUnix: "관측 시각 Unix (ms)",
  samplerIdentity: "샘플러 식별 정보",
  sequence: "순번",
  unknown: "알 수 없음",
  jobDecision: "작업 결정: {availability}",
  decisionAvailability: {
    available: "사용 가능",
    not_recorded: "기록되지 않음",
    expired: "만료됨",
    not_found: "찾을 수 없음",
  },
  lastRecordedDecision: "마지막으로 기록된 작업 결정: {reason}",
  lastReceivedPolicy: "마지막으로 받은 정책: {version} · {profile}",
  effectivePolicy: "적용 중인 정책: {version} · {profile}",
  lastReceivedMode: "마지막으로 받은 모드: {mode}",
  effectiveMode: "적용 중인 모드: {mode}",
  lastReceivedReason:
    "마지막으로 받은 사유: {reason} (현재 승인 상태는 확인되지 않음)",
  effectiveReason: "적용 중인 사유: {reason}",
  recordedDecision: "기록된 작업 결정 · {version} · Unix ms {ms}",
};
