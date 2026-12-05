import { Switch } from "@base-ui/react/switch";
import { useId } from "react";
import type { VendorRecord } from "@/bridge/plugins.generated";
import { message } from "@/desktop-messages";
import { pluginsSwitchMessages as m } from "@/plugins/plugins-switch-messages";
import {
  isSwitchable,
  type PluginsSwitchState,
} from "@/plugins/plugins-switch-state";

// Lane A (VND-014; ADR-004): the switch-only control for a vendor ARC
// installs into, reusing the Governor switch state model and sending the
// one plugins.switch.v1.set mutation through the registered bridge. It
// shows only a daemon-confirmed value; with none it reads Unavailable and
// offers no switch. There is no confirmation step and no automatic re-enable.
export function PluginsVendorSwitch({
  record,
  switches,
  catalogue,
  reachable,
  onChange,
}: {
  record: VendorRecord;
  switches: PluginsSwitchState;
  catalogue: { received_at_ms: number } | null;
  reachable: boolean;
  onChange(enabled: boolean): void;
}) {
  const id = useId();
  const vendor = record.descriptor.vendor_id;
  if (!isSwitchable(vendor)) return null;
  const section = switches.section(vendor);
  const confirmed = switches.confirmed(record, catalogue, reachable);
  const pending = section.pending !== null;
  const notice =
    section.phase === "applying"
      ? m.applying
      : section.phase === "uncertain" && confirmed === null
        ? m.uncertain
        : section.notice === "rejected"
          ? m.rejected
          : "";
  const status = confirmed === null ? m.unavailable : confirmed ? m.on : m.off;
  return (
    <div className="mt-3 space-y-1 border-t border-border pt-3">
      <div className="flex items-center justify-between gap-4">
        <label id={`${id}-label`} htmlFor={id} className="font-medium">
          {message(m.label, { vendor: record.descriptor.display_name })}
        </label>
        {confirmed !== null && (
          <Switch.Root
            id={id}
            checked={confirmed}
            readOnly={pending}
            aria-disabled={pending}
            aria-busy={pending}
            aria-labelledby={`${id}-label`}
            aria-describedby={`${id}-status ${id}-help`}
            onCheckedChange={(enabled) => {
              if (!pending) onChange(enabled);
            }}
            className="relative inline-flex h-7 w-12 shrink-0 items-center rounded-full border border-input bg-muted px-1 outline-none data-checked:bg-primary focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 aria-disabled:opacity-60"
          >
            <Switch.Thumb className="block size-5 rounded-full bg-input shadow-sm data-checked:bg-background data-checked:translate-x-5" />
          </Switch.Root>
        )}
      </div>
      <p
        id={`${id}-status`}
        role="status"
        aria-live="polite"
        aria-atomic="true"
        className="text-sm"
      >
        {notice ? `${notice} · ${status}` : status}
      </p>
      <p id={`${id}-help`} className="text-xs text-muted-foreground">
        {confirmed === null
          ? m.unavailableHelp
          : message(m.help, { command: vendor })}
      </p>
    </div>
  );
}
