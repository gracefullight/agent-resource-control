import type { InstallRoute, VendorRecord } from "@/bridge/plugins.generated";
import { message } from "@/desktop-messages";
import {
  installRouteKindLabels,
  listingStatusLabels,
  pluginsInstallRoutesMessages as m,
} from "@/plugins/plugins-install-routes-messages";

// Phase 5 Lane B (G-10, R-017): a vendor's install routes as the daemon
// serves them, primary first. Commands and URLs are copyable text, never a
// button or a link that acts: the Plugins view installs nothing (ADR-004,
// G-09). A vendor without a usable marketplace shows ARC's local fallback,
// `arcctl plugins install <vendor>`, as its primary route.
export function PluginsInstallRoutes({ record }: { record: VendorRecord }) {
  const routes = record.descriptor.install_routes ?? [];
  if (routes.length === 0) return null;
  const id = `plugin-routes-${record.descriptor.vendor_id}`;
  return (
    <section aria-labelledby={id} className="mt-3">
      <h5 id={id} className="text-sm font-medium">
        {m.heading}
      </h5>
      <ol aria-labelledby={id} className="mt-2 grid gap-2 text-sm">
        {routes.map((route) => {
          const kind = installRouteKindLabels[route.kind];
          return (
            <li key={`${route.kind}-${route.command_or_url}`}>
              <span className={route.primary ? "font-medium" : undefined}>
                {route.primary ? message(m.primary, { kind }) : kind}
              </span>
              {": "}
              <code className="select-all break-all font-mono">
                {route.command_or_url}
              </code>
              {route.citation_url && (
                <>
                  {` · ${m.docs} `}
                  <code className="select-all break-all font-mono">
                    {route.citation_url}
                  </code>
                </>
              )}
              {` · ${listingStatusLabels[route.listing_status]}`}
            </li>
          );
        })}
      </ol>
    </section>
  );
}

// The Marketplace field when ARC has no cited listing: the official route
// ARC is not listed on yet, or the local fallback when the vendor offers no
// marketplace; `null` when the daemon served no routes.
export function routeSummary(
  routes: readonly InstallRoute[] | undefined,
): string | null {
  if (!routes || routes.length === 0) return null;
  const official = routes.find((route) => route.kind !== "local");
  if (official) return message(m.notListed, { url: official.command_or_url });
  const local = routes.find((route) => route.kind === "local");
  return local
    ? message(m.fallbackOnly, { command: local.command_or_url })
    : null;
}
