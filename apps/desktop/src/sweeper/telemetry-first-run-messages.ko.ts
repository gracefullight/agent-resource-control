import type { Widen } from "@/locale/localized-catalog";
import type { telemetryFirstRunMessagesEn } from "@/sweeper/telemetry-first-run-messages";

export const telemetryFirstRunMessagesKo: Widen<
  typeof telemetryFirstRunMessagesEn
> = {
  title: "익명 사용 통계 공유",
  intro:
    "ARC의 백그라운드 서비스가 익명 집계 사용 통계를 전송합니다. 이 창은 아무것도 직접 전송하지 않습니다. 지금 또는 언제든지 끌 수 있습니다.",
  collectedTitle: "수집하는 항목",
  collected: [
    "앱 및 데몬 버전",
    "OS 종류와 아키텍처",
    "스위치 상태",
    "정리 횟수와 회수한 크기 (범위)",
    "명령 분류별 횟수",
    "오류 코드",
    "재설치하면 초기화되는 무작위 설치 ID",
  ],
  neverTitle: "수집하지 않는 항목",
  never: [
    "경로",
    "파일 이름",
    "argv",
    "프로젝트 이름",
    "사용자 이름",
    "프로세스 ID(PID)",
    "대화 내용",
    "환경 변수",
    "IP 주소",
  ],
  sweepTitle: "자동 정리",
  sweep: [
    "등록된 프로젝트 폴더의 빌드 산출물 (30일 동안 사용하지 않은 경우)",
    "의존성 폴더 (90일 후, 켜 둔 경우에만)",
    "30일이 지난 사용하지 않는 Docker 이미지와 중지된 컨테이너",
    "90일이 지난 연결되지 않은 익명 Docker 볼륨. 이름 있는 볼륨은 꺼져 있습니다",
    "일정 기간 사용하지 않은, 이 Mac에 저장된 에이전트 대화 기록",
    "에이전트가 빌드를 실행한 폴더의 다시 만들 수 있는 캐시. 공유 의존성 캐시는 꺼져 있습니다",
  ],
  permanent: "영구 삭제이며 휴지통을 거치지 않습니다.",
  keep: "공유 유지",
  off: "공유 끄기",
  checking: "현재 설정을 확인하는 중…",
  on: "익명 사용 통계가 켜져 있습니다.",
  offStatus:
    "익명 사용 통계가 꺼져 있습니다. 전송되지 않은 이벤트는 폐기되었습니다.",
  unavailable: "현재 설정을 읽을 수 없습니다.",
  failed: "설정이 변경되지 않았습니다. 다시 시도해 주세요.",
  applying: "적용 중…",
  saved:
    "선택이 저장되었습니다. Sweeper 및 개인정보에서 언제든지 바꿀 수 있습니다.",
  dismiss: "닫기",
};
