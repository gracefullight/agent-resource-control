// Lane C: user-facing strings of the catalogue information (VND-011),
// worded exactly as the CLI renderer (arc-cli plugins/render.rs info_lines).
import type { OsName } from "@/bridge/plugins.generated";
import { localized } from "@/locale/localized-catalog";
import {
  osLabelsKo,
  pluginsCatalogueMessagesKo,
} from "@/plugins/plugins-catalogue-messages.ko";

export const pluginsCatalogueMessagesEn = {
  heading: "About this vendor",
  summary: "Summary",
  vendorOs: "Vendor runs on",
  arcTestedOs: "ARC tested on",
  permissions: "Permissions",
  nextStep: "Next step",
  vendorOsEmpty: "Not documented by the vendor",
  arcTestedOsEmpty: "Not tested by ARC",
} as const;
export const pluginsCatalogueMessages = localized(
  "pluginsCatalogueMessages",
  pluginsCatalogueMessagesEn,
  pluginsCatalogueMessagesKo,
);

export const osLabelsEn: Record<OsName, string> = {
  macos: "macOS",
  linux: "Linux",
  windows: "Windows",
};
export const osLabels = localized("osLabels", osLabelsEn, osLabelsKo);

// The OS names in the order Rust sends them, or the empty-state text.
export function osText(values: readonly OsName[], empty: string): string {
  return values.length === 0
    ? empty
    : values.map((os) => osLabels[os]).join(", ");
}
