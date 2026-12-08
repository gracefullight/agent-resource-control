import type { cleanupSummaryMessagesEn } from "@/dashboard/cleanup-summary-messages";
import type { Widen } from "@/locale/localized-catalog";

export const cleanupSummaryMessagesKo: Widen<typeof cleanupSummaryMessagesEn> =
  {
    label: "정리 요약",
    cleaned: "{time}에 정리함: {counts} · {size}",
    separator: ", ",
    measured: "{size} 회수",
    estimate: "약 {size} 회수(추정치)",
    kind: {
      project: { one: "빌드 폴더 1개", other: "빌드 폴더 {count}개" },
      docker: { one: "Docker 항목 1개", other: "Docker 항목 {count}개" },
      worktree: { one: "Worktree 1개", other: "Worktree {count}개" },
      browser: {
        one: "브라우저 프로필 1개",
        other: "브라우저 프로필 {count}개",
      },
      process: { one: "프로세스 1개", other: "프로세스 {count}개" },
      conversation: { one: "대화 기록 1개", other: "대화 기록 {count}개" },
      cache: { one: "캐시 1개", other: "캐시 {count}개" },
    },
    off: "정리 요약이 꺼져 있습니다. 정리 카운터는 계속 갱신되며 요약은 기록하지 않습니다.",
  };
