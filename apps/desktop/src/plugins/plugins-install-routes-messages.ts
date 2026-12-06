// Phase 5 Lane B (G-10, R-017): user-facing strings of a vendor's install
// routes, worded as the CLI renderer (arc-cli plugins/render/install_routes.rs).
import type {
  InstallRouteKind,
  ListingStatus,
} from "@/bridge/plugins.generated";
import { localized } from "@/locale/localized-catalog";
import {
  installRouteKindLabelsKo,
  listingStatusLabelsKo,
  pluginsInstallRoutesMessagesKo,
} from "@/plugins/plugins-install-routes-messages.ko";

export const pluginsInstallRoutesMessagesEn = {
  heading: "Install routes",
  primary: "{kind} (primary)",
  docs: "Docs",
  notListed: "ARC is not listed yet · {url}",
  fallbackOnly: "No marketplace · {command}",
} as const;
export const pluginsInstallRoutesMessages = localized(
  "pluginsInstallRoutesMessages",
  pluginsInstallRoutesMessagesEn,
  pluginsInstallRoutesMessagesKo,
);

export const installRouteKindLabelsEn: Record<InstallRouteKind, string> = {
  marketplace: "Marketplace",
  catalogue: "Catalogue",
  local: "Local fallback",
};
export const installRouteKindLabels = localized(
  "installRouteKindLabels",
  installRouteKindLabelsEn,
  installRouteKindLabelsKo,
);

export const listingStatusLabelsEn: Record<ListingStatus, string> = {
  not_submitted: "ARC listing not submitted",
  submitted: "ARC listing submitted",
  listed: "ARC listed",
};
export const listingStatusLabels = localized(
  "listingStatusLabels",
  listingStatusLabelsEn,
  listingStatusLabelsKo,
);
