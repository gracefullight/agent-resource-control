import type { Widen } from "@/locale/localized-catalog";
import type {
  installRouteKindLabelsEn,
  listingStatusLabelsEn,
  pluginsInstallRoutesMessagesEn,
} from "@/plugins/plugins-install-routes-messages";

export const pluginsInstallRoutesMessagesKo: Widen<
  typeof pluginsInstallRoutesMessagesEn
> = {
  heading: "설치 경로",
  primary: "{kind} (기본)",
  docs: "문서",
  notListed: "ARC가 아직 등록되지 않음 · {url}",
  fallbackOnly: "마켓플레이스 없음 · {command}",
};

export const installRouteKindLabelsKo: Widen<typeof installRouteKindLabelsEn> =
  {
    marketplace: "마켓플레이스",
    catalogue: "카탈로그",
    local: "로컬 대체 설치",
  };

export const listingStatusLabelsKo: Widen<typeof listingStatusLabelsEn> = {
  not_submitted: "ARC 등록 미제출",
  submitted: "ARC 등록 제출됨",
  listed: "ARC 등록됨",
};
