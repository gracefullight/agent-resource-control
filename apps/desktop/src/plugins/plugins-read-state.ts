import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type {
  CoverageMode,
  Enforcement,
  PluginCatalogueReport,
  VendorRecord,
} from "@/bridge/plugins.generated";
import { isPluginCatalogueReport } from "@/bridge/plugins-contract";
import type { DesktopClient, DesktopError, Received } from "@/bridge/types";
import { enforcementLabels, modeLabels } from "@/plugins/plugins-messages";

export interface PluginsSection {
  value: Received<PluginCatalogueReport> | null;
  loading: boolean;
  error: DesktopError | null;
}

// One explicit read of the catalogue. The view calls it only when the
// destination opens or on Refresh; it never schedules, polls or retries.
export class PluginsReadState {
  section: PluginsSection = { value: null, loading: false, error: null };
  private generation = 0;
  async read(client: DesktopClient, publish: () => void): Promise<void> {
    const generation = ++this.generation;
    this.section = { ...this.section, loading: true };
    publish();
    try {
      // VND-011: negotiated; an older daemon answers without information.
      const reply = await client.pluginsList({ catalogueInfo: true });
      if (generation !== this.generation) return;
      if (!isReceived(reply, isPluginCatalogueReport))
        throw { code: "invalid_reply", retryable: false };
      this.section = { value: reply, loading: false, error: null };
    } catch (error) {
      if (generation !== this.generation) return;
      this.section = {
        ...this.section,
        loading: false,
        error: normalizeDesktopError(error),
      };
    }
    publish();
  }
  retire(): void {
    this.generation++;
    this.section = { ...this.section, loading: false };
  }
}

// Found in some scope: installed, or present with an unreadable version.
// The desktop's missing project root is not a finding.
export function isDiscovered(record: VendorRecord): boolean {
  return record.detections.some(
    (d) =>
      d.state === "installed" ||
      (d.state === "unavailable" && d.reason !== "project_scope_not_requested"),
  );
}

const RANK: Record<CoverageMode, number> = {
  observe: 0,
  guard: 1,
  rewrite: 2,
  managed: 3,
};

// The grade shown for one event path: never above the vendor's resolved
// mode, so a downgraded vendor's paths never read Rewrite or Managed.
export function pathGrade(
  enforcement: Enforcement,
  resolved: CoverageMode,
): string {
  if (enforcement === "unsupported" || enforcement === "excluded")
    return enforcementLabels[enforcement];
  return modeLabels[
    RANK[enforcement] > RANK[resolved] ? resolved : enforcement
  ];
}
