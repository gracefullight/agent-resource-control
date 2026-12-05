import type { savingsMessagesEn } from "@/dashboard/savings-messages";
import type { Widen } from "@/locale/localized-catalog";

export const savingsMessagesKo: Widen<typeof savingsMessagesEn> = {
  unavailableConnection: "이 연결에서는 절감량을 확인할 수 없습니다.",
  heading: "절감량",
  lastKnown: "마지막으로 알려진 결과",
  performance: "성능: {label} {percent}% ({ns} ns)",
  sample:
    "샘플: 같은 워크로드, 선언된 범위, 결과에 대한 ARC 끔 기준 실행 1회와 ARC 켬 관측 1회.",
  model:
    "이 모델은 기록된 실행을 비교할 뿐 인과적인 절감량을 측정하지 않습니다.",
  formula:
    "공식: (ARC 끔 경과 시간 − ARC 켬 경과 시간) / ARC 끔 경과 시간 × 100.",
  basis:
    "기준: 프로세스 시작부터 종료까지의 단조 시계 실제 경과 시간. ARC 켬에는 래퍼와 대기열 시간이 포함됩니다.",
  baseline: "ARC 끔 기준 {id}: {elapsed} ns, {start}–{end} Unix ms.",
  observation: "ARC 켬 관측 {id}: {elapsed} ns, {start}–{end} Unix ms.",
  managedJob: "기록된 관리 작업: {id}",
  workloadDigest: "워크로드 다이제스트: {digest}",
  workloadRevision: "워크로드 리비전: {revision} (실행 전후에 각각 읽음)",
  scopeDigest: "선언된 범위 다이제스트: {digest}",
  outcomeExit: "결과: 종료 {code}",
  outcomeSignal: "결과: 시그널 {signal}",
  performanceUnavailable: "성능: 사용할 수 없음 ({reason}).",
  reclaimed:
    "회수한 저장 공간: {value} ({availability}; 기록된 작업 {eligible}건 중 {measured}건, {from}–{to} Unix ms).",
  reclaimedValue: "{label} {bytes} 바이트",
  unavailable: "사용할 수 없음",
  estimateLabels: { Estimated: "추정" },
  reclaimedLabels: { Measured: "측정" },
  reclaimedAvailability: {
    complete: "전체",
    partial: "일부",
    unavailable: "사용할 수 없음",
  },
  reasons: {
    missing_baseline: "기준 실행 없음",
    missing_observation: "관측 없음",
    invalid_observation: "올바르지 않은 관측",
    mode_mismatch: "모드 불일치",
    workload_mismatch: "워크로드 불일치",
    workload_revision_mismatch: "워크로드 리비전 불일치",
    workload_revision_unverified: "워크로드 리비전 미확인",
    scope_mismatch: "범위 불일치",
    outcome_or_basis_mismatch: "결과 또는 기준 불일치",
  },
};
