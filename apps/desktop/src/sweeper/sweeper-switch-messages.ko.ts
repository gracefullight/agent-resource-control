import type { Widen } from "@/locale/localized-catalog";
import type {
  sweeperSwitchLabelsEn,
  sweeperSwitchMessagesEn,
} from "@/sweeper/sweeper-switch-messages";

export const sweeperSwitchLabelsKo: Widen<typeof sweeperSwitchLabelsEn> = {
  "sweeper.enabled": "개발 부산물 자동 정리",
  "sweeper.processes": "고아 에이전트 프로세스 종료",
  "sweeper.browsers": "고아 에이전트 브라우저 제거",
  "sweeper.conversations": "오래된 에이전트 대화 기록 삭제",
  "sweeper.worktrees": "방치된 워크트리 삭제",
  "sweeper.cache": "다시 만들 수 있는 캐시 정리",
  "sweeper.shared_cache": "공유 의존성 캐시 정리",
  "sweeper.disk_pressure": "디스크 부족 시 더 많이 정리",
  "sweeper.scan_only": "스캔만 (삭제 안 함)",
  "sweeper.build_artifacts": "오래된 빌드 산출물 삭제 (30일)",
  "sweeper.dependency_dirs": "사용하지 않는 의존성 삭제 (90일)",
  "sweeper.docker": "사용하지 않는 Docker 리소스 정리",
  "sweeper.docker_named_volumes": "이름 있는 볼륨도 삭제",
};

export const sweeperSwitchMessagesKo: Widen<typeof sweeperSwitchMessagesEn> = {
  title: "Sweeper 스위치",
  intro:
    "각 스위치는 ARC가 확인한 설정을 보여 줍니다. 변경은 ARC가 수락한 뒤에만 표시됩니다.",
  governorHeld:
    "보류됨: Agent Resource Control이 일시 중지되어 새 정리를 시작하지 않습니다.",
  projectRootsLabel: "내 프로젝트 폴더 정리",
  projectRoots:
    "아래 프로젝트 폴더 섹션에 등록한 폴더를 따르며 여기서는 전환할 수 없습니다.",
  projectRootsOn: "켜짐",
  projectRootsOff: "꺼짐",
  lockedTitle: "항상 켜져 있는 안전 규칙",
  locked: [
    "원격 CI는 건드리지 않습니다",
    "활성 에이전트 세션은 보호됩니다",
    "개인 브라우저 프로필은 보호됩니다",
    "소유권이 증명되지 않으면 아무것도 삭제하지 않습니다",
    "메인 워크트리는 보호됩니다",
  ],
  checking: "확인 중…",
  applying: "적용 중…",
  on: "켜짐",
  off: "꺼짐",
  unavailable: "현재 설정을 읽을 수 없습니다.",
  causes: {
    REVISION_EXHAUSTED:
      "변경되지 않음: ARC가 이 스위치의 변경을 더 이상 기록할 수 없습니다. 아무것도 바뀌지 않았습니다.",
    RECEIPT_CAPACITY:
      "변경되지 않음: 최근 변경이 너무 많습니다. 잠시 후 다시 시도해 주세요.",
    REVISION_CONFLICT:
      "변경되지 않음: 이 스위치가 다른 곳(예: arcctl)에서 변경되었습니다. 현재 설정을 표시합니다.",
    MUTATION_ID_CONFLICT:
      "변경되지 않음: ARC가 이 요청으로 이미 다른 변경을 기록했습니다. 현재 설정을 표시합니다.",
    LOGIN_ITEM_REFUSED:
      "변경되지 않음: macOS(launchctl)가 이 로그인 항목의 변경을 거부했습니다. 아무것도 바뀌지 않았습니다.",
    LOGIN_ITEM_UNAVAILABLE:
      "변경되지 않음: ARC가 launchctl에 접근하지 못했거나 로그인 항목이 설치되어 있지 않습니다. arcctl setup status를 실행해 확인해 주세요. 아무것도 바뀌지 않았습니다.",
  },
  busy: "변경되지 않음: ARC가 바빠서 변경을 적용하지 못했습니다. 다시 시도해 주세요.",
  outcomeUnknown:
    "결과를 알 수 없음: ARC가 변경을 확인하지 못했습니다. ARC에서 다시 읽은 설정을 표시합니다.",
  outcomeUnknownStale:
    "결과를 알 수 없음: ARC가 변경을 확인하지 못했고 설정도 다시 읽지 못했습니다.",
  noticeTitle: "자동 삭제를 켜기 전에",
  noticeIntro:
    "이 패널의 스위치는 에이전트가 만들었음을 ARC가 증명한 개발 부산물을 영구적으로 삭제합니다:",
  noticeConfirm: "켜기",
  noticeCancel: "꺼 두기",
};
