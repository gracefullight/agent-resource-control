import type { Widen } from "@/locale/localized-catalog";
import type { leastPrivilegeMessagesEn } from "@/settings/least-privilege-messages";

export const leastPrivilegeMessagesKo: Widen<typeof leastPrivilegeMessagesEn> =
  {
    title: "ARC가 축소된 권한으로 실행 중입니다",
    reasons: {
      flag: "로그인 서비스 없이(--no-login-service) ARC를 설치했습니다.",
      launchctl_refused: "macOS가 ARC 로그인 서비스 등록을 거부했습니다.",
    },
    reduced: {
      login_service:
        "로그인 서비스 없음: 로그인할 때가 아니라 ARC를 열 때만 시작됩니다.",
    },
    reducedLabel: "축소된 기능",
    recovery: "전체 모드로 되돌리려면 다음을 실행하세요:",
  };
