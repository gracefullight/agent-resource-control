import type { vendorResourcesMessagesEn } from "@/dashboard/vendor-resources-messages";
import type { Widen } from "@/locale/localized-catalog";

export const vendorResourcesMessagesKo: Widen<
  typeof vendorResourcesMessagesEn
> = {
  heading: "벤더별 로컬 리소스 사용량",
  activeSessions: "활성 세션: 알 수 없음 · 세션 상태를 관측하지 않았습니다",
  unsupported: "이 데몬에서는 사용할 수 없음",
  failed: "벤더 리소스 사용량을 사용할 수 없음",
  stale: "오래됨",
  loading: "불러오는 중",
  unavailable: "사용할 수 없음",
  rangeHelp: "이 구간에 등록된 작업 (시작 포함, 종료 제외):",
  from: "시작",
  to: "종료",
  rangeStart: "벤더 사용량 구간 시작",
  rangeEnd: "벤더 사용량 구간 종료",
  sumHelp:
    "CPU와 쓰기량은 루트 작업을 기준으로 합산하며, 중첩된 작업은 사용량을 다시 더하지 않고 개수만 셉니다. 원격 작업은 제외됩니다.",
  peakHelp:
    "샘플링한 최대 메모리는 작업별 최댓값 중 가장 큰 값이며 동시 사용량의 합이 아닙니다.",
  remoteJobs: "제외된 원격 작업: {count}",
  noJobs: "이 구간에 기록된 로컬 작업이 없습니다.",
  vendorJobsOne: "{name} · 작업 1개",
  vendorJobs: "{name} · 작업 {count}개",
  cpu: "CPU",
  memoryPeak: "샘플링한 최대 메모리",
  diskWrites: "누적 디스크 쓰기",
  coreSeconds: "{value} 코어·초",
  lessThanCoreSeconds: "<0.01 코어·초",
  moreThanZero: "0 코어·초 초과",
  atLeast: "최소 {value} 코어·초",
  bytes: "{value} 바이트",
  eligible: "대상 작업 {eligible}개 중 {measured}개 측정됨",
  availability: {
    partial: "부분적 · 하한값",
    complete: "완전함",
    unavailable: "사용할 수 없음",
  },
  vendorNames: {
    "claude-code": "Claude Code",
    codex: "Codex",
    cursor: "Cursor",
    antigravity: "Antigravity",
    "grok-build": "Grok Build",
    kiro: "Kiro",
    "qwen-code": "Qwen Code",
    "deepseek-harness": "DeepSeek Harness",
    pi: "Pi",
    "command-code": "Command Code",
    opencode: "OpenCode",
    none: "벤더 지정 없음",
  },
  basis: {
    tree_samples: "프로세스 트리 샘플",
    waited_rusage: "wait한 프로세스 사용량",
    tree_samples_and_waited_rusage:
      "프로세스 트리 샘플과 wait한 프로세스 사용량",
  },
  reasons: {
    no_eligible_jobs: "대상 작업 없음",
    no_recorded_report: "기록된 보고서 없음",
    not_sampled: "기록된 샘플 없음",
  },
};
