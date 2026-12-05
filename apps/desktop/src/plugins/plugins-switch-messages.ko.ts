import type { Widen } from "@/locale/localized-catalog";
import type { pluginsSwitchMessagesEn } from "@/plugins/plugins-switch-messages";

export const pluginsSwitchMessagesKo: Widen<typeof pluginsSwitchMessagesEn> = {
  label: "{vendor}을(를) ARC로 처리",
  on: "켜짐 · ARC가 이 벤더의 훅 이벤트를 처리합니다",
  off: "꺼짐 · 명령은 그대로 통과하며 훅은 설치된 채로 남습니다",
  unavailable: "사용할 수 없음",
  unavailableHelp:
    "데몬이 확인하면 스위치가 다시 표시됩니다. 벤더를 새로고침해 확인하세요.",
  applying: "적용 중…",
  rejected: "변경되지 않음 · 데몬이 요청을 거부했습니다",
  uncertain: "결과를 알 수 없음 · 데몬을 다시 확인하는 중",
  help: "일시 중지해도 훅은 설치된 채로 남습니다. 여기서 다시 켜거나 arcctl plugins enable {command} 명령을 사용하세요.",
};
