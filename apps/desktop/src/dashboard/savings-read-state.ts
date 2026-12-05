import { isReceived, normalizeDesktopError } from "@/bridge/client";
import type { SavingsReport } from "@/bridge/savings.types";
import { isSavingsReport } from "@/bridge/savings-contract";
import type { DesktopClient } from "@/bridge/types";
import type { RecordedSection } from "@/dashboard/desktop-refresh-state";

export class SavingsReadState {
  section: RecordedSection<SavingsReport> = {
    value: null,
    loading: false,
    error: null,
    stale: false,
  };
  private automatic = true;
  reprobe(): void {
    this.automatic = true;
  }
  retire(): void {
    this.reprobe();
    this.section = {
      ...this.section,
      loading: false,
      stale: this.section.value !== null,
    };
  }
  async read(
    client: DesktopClient,
    current: () => boolean,
    publish: () => void,
  ): Promise<void> {
    if (!this.automatic || !current()) return;
    this.section = { ...this.section, loading: true };
    publish();
    try {
      const reply = await client.meterSavings();
      if (!current()) return;
      if (!isReceived(reply, isSavingsReport))
        throw { code: "invalid_reply", retryable: false };
      this.section = {
        value: reply,
        loading: false,
        error: null,
        stale: false,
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
