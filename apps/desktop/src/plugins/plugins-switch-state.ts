import { normalizeDesktopError } from "@/bridge/client";
import {
  PLUGINS_SWITCHABLE,
  type PluginSwitchState,
  type SetPluginSwitchRequest,
  type VendorRecord,
} from "@/bridge/plugins.generated";
import type { DesktopClient, DesktopError, Received } from "@/bridge/types";

type Switchable = (typeof PLUGINS_SWITCHABLE)[number];

// One vendor's switch control, the Governor switch model applied to
// plugins.switch.v1: the confirmed value comes only from the daemon (the
// catalogue's observed `enabled`, or a committed mutation received after
// it); a request is shown as Applying… until its reply; a refusal leaves
// the confirmed value; a lost acknowledgement makes the value unknown until
// the next catalogue read.
export interface VendorSwitchSection {
  pending: SetPluginSwitchRequest | null;
  phase: "idle" | "applying" | "uncertain";
  notice: "committed" | "rejected" | null;
  committed: Received<PluginSwitchState> | null;
  // The catalogue receipt current when the outcome became unknown; only a
  // newer catalogue read confirms the switch again.
  uncertainSince: number | null;
  error: DesktopError | null;
}

const idle = (): VendorSwitchSection => ({
  pending: null,
  phase: "idle",
  notice: null,
  committed: null,
  uncertainSince: null,
  error: null,
});

// A refused request was never applied; any other failure after sending is
// a lost acknowledgement.
const REFUSED = new Set(["rejected", "invalid_request", "unsupported"]);

export function isSwitchable(vendor: string): vendor is Switchable {
  return (PLUGINS_SWITCHABLE as readonly string[]).includes(vendor);
}

export class PluginsSwitchState {
  private sections = new Map<Switchable, VendorSwitchSection>();
  constructor(
    private readonly publish: () => void,
    // Re-read the catalogue after a lost acknowledgement.
    private readonly reread: () => void,
  ) {}

  section(vendor: Switchable): VendorSwitchSection {
    return this.sections.get(vendor) ?? idle();
  }

  // The daemon-confirmed switch, or null when it is not known now: the
  // catalogue could not be read, its field is unavailable, or a sent
  // request's outcome is unknown. Never the last value shown.
  confirmed(
    record: VendorRecord,
    catalogue: { received_at_ms: number } | null,
    reachable: boolean,
  ): boolean | null {
    const vendor = record.descriptor.vendor_id;
    if (!isSwitchable(vendor) || !catalogue || !reachable) return null;
    const section = this.section(vendor);
    const at = catalogue.received_at_ms;
    if (section.uncertainSince !== null && at <= section.uncertainSince)
      return null;
    if (section.committed && section.committed.received_at_ms > at)
      return section.committed.data.enabled;
    return record.enabled.availability === "observed"
      ? record.enabled.value
      : null;
  }

  async request(
    client: DesktopClient,
    vendor: Switchable,
    enabled: boolean,
    catalogueAt: number,
  ): Promise<void> {
    const before = this.section(vendor);
    if (before.pending) return;
    const request: SetPluginSwitchRequest = { vendor, enabled };
    this.sections.set(vendor, {
      ...before,
      pending: request,
      phase: "applying",
      notice: null,
      error: null,
    });
    this.publish();
    try {
      const reply = await client.pluginsSwitchSet(request);
      this.sections.set(vendor, {
        ...this.section(vendor),
        pending: null,
        phase: "idle",
        notice: "committed",
        committed: {
          data: reply.data.switch,
          received_at_ms: reply.received_at_ms,
        },
        uncertainSince: null,
      });
      this.publish();
    } catch (error) {
      const failure = normalizeDesktopError(error);
      const refused = REFUSED.has(failure.code);
      this.sections.set(vendor, {
        ...this.section(vendor),
        pending: null,
        phase: refused ? "idle" : "uncertain",
        notice: refused ? "rejected" : null,
        uncertainSince: refused
          ? this.section(vendor).uncertainSince
          : Math.max(
              catalogueAt,
              this.section(vendor).committed?.received_at_ms ?? 0,
            ),
        error: failure,
      });
      this.publish();
      if (!refused) this.reread();
    }
  }
}
