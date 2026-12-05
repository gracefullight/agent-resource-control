import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type { DesktopClient } from "@/bridge/types";
import type { VendorResources } from "@/bridge/vendor-resources.types";
import { isVendorResources } from "@/bridge/vendor-resources-contract";
import type { RecordedSection } from "@/dashboard/desktop-refresh-state";

// The controller owns polling and generation retirement; this object never
// schedules work or retries an execution.
export class VendorResourcesReadState {
  section: RecordedSection<VendorResources> = {
    value: null,
    loading: false,
    error: null,
    stale: false,
  };
  private automatic = true;
  private receivedAt: number | null = null;
  reprobe(): void {
    this.automatic = true;
  }
  retire(): void {
    this.reprobe();
    this.receivedAt = null;
    this.section = {
      ...this.section,
      loading: false,
      stale: this.section.value !== null,
    };
  }
  expire(now: number, staleAfterMs: number): number | null {
    if (this.receivedAt === null || !this.section.value || this.section.stale)
      return null;
    const age = now - this.receivedAt;
    if (!Number.isFinite(age) || age < 0 || age >= staleAfterMs) {
      this.section = { ...this.section, stale: true };
      return null;
    }
    return staleAfterMs - age;
  }
  async read(
    client: DesktopClient,
    current: () => boolean,
    publish: () => void,
    now: () => number = () => performance.now(),
  ): Promise<void> {
    if (!this.automatic || !current()) return;
    this.section = {
      ...this.section,
      loading: true,
      stale: this.section.stale || this.section.value !== null,
    };
    publish();
    try {
      const reply = await client.meterVendorResources();
      if (!current()) return;
      if (!isReceived(reply, isVendorResources))
        throw { code: "invalid_reply", retryable: false };
      const receivedAt = now();
      this.receivedAt = Number.isFinite(receivedAt) ? receivedAt : null;
      this.section = {
        value: reply,
        loading: false,
        error: null,
        stale: this.receivedAt === null,
      };
    } catch (error) {
      if (!current()) return;
      const failure = normalizeDesktopError(error);
      this.automatic = failure.retryable;
      this.section = {
        ...this.section,
        loading: false,
        error: failure,
        stale: this.section.value !== null,
      };
    }
    if (current()) publish();
  }
}
