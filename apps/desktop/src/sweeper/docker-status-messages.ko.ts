import type { Widen } from "@/locale/localized-catalog";
import type { dockerStatusMessagesEn } from "@/sweeper/docker-status-messages";

export const dockerStatusMessagesKo: Widen<typeof dockerStatusMessagesEn> = {
  title: "사용하지 않는 Docker 리소스 정리",
  available: "로컬 Docker 엔진에서 사용할 수 있습니다.",
  unavailable: "사용할 수 없음",
  unavailableWithReason: "사용할 수 없음: {reason}",
  loading: "Docker 확인 중…",
  failed: "Docker 상태를 읽을 수 없습니다.",
  switchOn: "스위치 켜짐",
  switchOff: "스위치 꺼짐",
  namedOn: "이름 있는 볼륨도 삭제: 켜짐",
  namedOff: "이름 있는 볼륨도 삭제: 꺼짐",
  switches: "{switch} · {named}",
  lastChecked: "마지막 확인",
  nextCheck: "다음 확인",
  labelled: "{label}: {time}",
  utc: "{time} UTC",
  estimated:
    "Docker는 이미지나 볼륨을 마지막으로 사용한 시점을 기록하지 않으므로 ARC의 마지막 사용 시각은 추정값입니다.",
};
