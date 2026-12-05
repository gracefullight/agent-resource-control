// One daemon-confirmed switch (AT-GUI-02, AT-GUI-03), shared by the
// Settings view and the Sweeper panel. The switch shows only the confirmed
// value; while a change is pending it is aria-busy and blocked, and its
// role=status line announces the pending change, a refusal's cause (the
// switch is restored to the daemon's value) or the confirmed state.
import { Switch } from "@base-ui/react/switch";
import { useId } from "react";
import type {
  ConfirmedSwitchState,
  ConfirmedSwitchRow as Row,
} from "@/settings/use-confirmed-switches";
import { SWEEPER_SWITCH_MESSAGES as m } from "@/sweeper/sweeper-switch-messages";

export function confirmedSwitchStatus(row: Row<ConfirmedSwitchState>): string {
  if (row.phase === "applying") return m.applying;
  if (row.cause) return row.cause;
  if (row.phase === "loading") return m.checking;
  if (row.phase === "unavailable" || !row.state) return m.unavailable;
  return row.state.enabled ? m.on : m.off;
}

export function ConfirmedSwitchRow({
  label,
  row,
  help,
  onChange,
}: {
  label: string;
  row: Row<ConfirmedSwitchState>;
  // A dependent line shown under the switch (for example a paused effect).
  help?: string | null;
  onChange(enabled: boolean): void;
}) {
  const id = useId();
  const blocked = row.phase !== "ready" || row.locked;
  return (
    <li className="grid gap-1 border-t border-border pt-3">
      <div className="flex items-center justify-between gap-4">
        <label id={`${id}-label`} htmlFor={id} className="text-sm font-medium">
          {label}
        </label>
        {row.state ? (
          <Switch.Root
            id={id}
            checked={row.state.enabled}
            readOnly={blocked}
            aria-disabled={blocked}
            aria-busy={row.phase === "applying"}
            aria-labelledby={`${id}-label`}
            aria-describedby={help ? `${id}-status ${id}-help` : `${id}-status`}
            onCheckedChange={(enabled) => {
              if (!blocked) onChange(enabled);
            }}
            className="relative inline-flex h-7 w-12 shrink-0 items-center rounded-full border border-input bg-muted px-1 outline-none data-checked:bg-primary focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 aria-disabled:opacity-60"
          >
            <Switch.Thumb className="block size-5 rounded-full bg-input shadow-sm data-checked:bg-background data-checked:translate-x-5" />
          </Switch.Root>
        ) : (
          <span id={id} aria-hidden="true" className="text-muted-foreground">
            …
          </span>
        )}
      </div>
      <p
        id={`${id}-status`}
        role="status"
        aria-live="polite"
        aria-atomic="true"
        className="text-sm"
      >
        {confirmedSwitchStatus(row)}
      </p>
      {help && (
        <p id={`${id}-help`} className="text-sm text-muted-foreground">
          {help}
        </p>
      )}
    </li>
  );
}
