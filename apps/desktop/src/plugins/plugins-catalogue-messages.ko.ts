import type { Widen } from "@/locale/localized-catalog";
import type {
  osLabelsEn,
  pluginsCatalogueMessagesEn,
} from "@/plugins/plugins-catalogue-messages";

export const pluginsCatalogueMessagesKo: Widen<
  typeof pluginsCatalogueMessagesEn
> = {
  heading: "이 벤더에 대해",
  summary: "요약",
  vendorOs: "벤더 지원 OS",
  arcTestedOs: "ARC 테스트 OS",
  permissions: "권한",
  nextStep: "다음 단계",
  vendorOsEmpty: "벤더가 문서화하지 않음",
  arcTestedOsEmpty: "ARC가 테스트하지 않음",
};

export const osLabelsKo: Widen<typeof osLabelsEn> = {
  macos: "macOS",
  linux: "Linux",
  windows: "Windows",
};
