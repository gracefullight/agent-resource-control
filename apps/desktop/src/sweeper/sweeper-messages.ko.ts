import type { Widen } from "@/locale/localized-catalog";
import type { sweeperMessagesEn } from "@/sweeper/sweeper-messages";

export const sweeperMessagesKo: Widen<typeof sweeperMessagesEn> = {
  title: "Sweeper 및 개인정보",
  intro: "개발 부산물 자동 정리와 익명 사용 통계를 관리합니다.",
  permanent:
    "영구 삭제: 정리된 파일, 에이전트 대화 기록, 다시 만들 수 있는 캐시, Docker 리소스는 휴지통으로 이동하지 않고 완전히 삭제됩니다.",
};
