// Lane C (phase-3-closeout, AT-GUI-03): the SRS 15.5 sweeper.* switches on
// the registered sweep_switch_get / sweep_switch_set bridge commands.
// Switch-only controls (ADR-004, DEC-020: no numeric input), ON and OFF
// with equal weight and no preselected value: each switch shows the value
// the daemon confirmed. A refusal restores the daemon's committed value
// and shows its reason beside the switch. The first ON of a destructive
// key reuses the first-run acknowledgement, shown once, inline.
import { Switch } from "@base-ui/react/switch";
import { useId, useState } from "react";
import type { SweepClient } from "@/bridge/sweep-client";
import { Button } from "@/components/ui/button";
import {
  defaultFirstRunStorage,
  type FirstRunStorage,
} from "@/sweeper/first-run-acknowledgement";
import {
  SWEEPER_SWITCH_MESSAGES as m,
  SWEEPER_SWITCHES,
} from "@/sweeper/sweeper-switch-messages";
import { TELEMETRY_FIRST_RUN_MESSAGES as firstRun } from "@/sweeper/telemetry-first-run-panel";
import {
  type SweeperSwitchRow,
  useSweeperSwitches,
} from "@/sweeper/use-sweeper-switches";

export interface SweeperSwitchesPanelProps {
  sweep: SweepClient;
  open: boolean;
  // Where the first-run acknowledgement is remembered (default: localStorage).
  firstRunStorage?: FirstRunStorage | null | undefined;
}

function rowStatus(row: SweeperSwitchRow): string {
  if (row.phase === "applying") return m.applying;
  if (row.cause) return row.cause;
  if (row.phase === "loading") return m.checking;
  if (row.phase === "unavailable" || !row.state) return m.unavailable;
  return row.state.enabled ? m.on : m.off;
}

function SweeperSwitchRowControl({
  label,
  row,
  onChange,
}: {
  label: string;
  row: SweeperSwitchRow;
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
            aria-describedby={`${id}-status`}
            onCheckedChange={(enabled) => {
              if (!blocked) onChange(enabled);
            }}
            className="relative inline-flex h-7 w-12 shrink-0 items-center rounded-full border border-border bg-muted px-1 outline-none data-checked:bg-primary focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 aria-disabled:opacity-60"
          >
            <Switch.Thumb className="block size-5 rounded-full bg-background shadow-sm data-checked:translate-x-5" />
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
        {rowStatus(row)}
      </p>
    </li>
  );
}

export function SweeperSwitchesPanel({
  sweep,
  open,
  firstRunStorage,
}: SweeperSwitchesPanelProps) {
  const titleId = useId();
  const [storage] = useState(() => firstRunStorage ?? defaultFirstRunStorage());
  const { rows, projectRoots, notice, request, confirmNotice, cancelNotice } =
    useSweeperSwitches(sweep, open, storage);
  return (
    <section aria-labelledby={titleId} className="grid gap-3">
      <h3 id={titleId} className="font-medium">
        {m.title}
      </h3>
      <p className="text-sm text-muted-foreground">{m.intro}</p>
      {notice && (
        <fieldset className="grid gap-2 rounded-md border border-border p-3">
          <legend className="px-1 text-sm font-medium">{m.noticeTitle}</legend>
          <p className="text-sm">{m.noticeIntro}</p>
          <ul className="list-disc pl-5 text-sm">
            {firstRun.sweep.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          <p className="text-sm font-medium">{firstRun.permanent}</p>
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" onClick={confirmNotice}>
              {m.noticeConfirm}
            </Button>
            <Button variant="outline" onClick={cancelNotice}>
              {m.noticeCancel}
            </Button>
          </div>
        </fieldset>
      )}
      <ul aria-label={m.title} className="grid gap-3">
        {SWEEPER_SWITCHES.map(({ key, label }) => (
          <SweeperSwitchRowControl
            key={key}
            label={label}
            row={rows[key]}
            onChange={(enabled) => request(key, enabled)}
          />
        ))}
      </ul>
      <dl className="grid gap-1 text-sm">
        <dt className="font-medium">{m.projectRootsLabel}</dt>
        <dd>
          {projectRoots && (
            <span>
              {projectRoots.enabled ? m.projectRootsOn : m.projectRootsOff}
              {" · "}
            </span>
          )}
          {m.projectRoots}
        </dd>
      </dl>
      <div className="grid gap-1">
        <h4 className="text-sm font-medium">{m.lockedTitle}</h4>
        <ul aria-label={m.lockedTitle} className="list-disc pl-5 text-sm">
          {m.locked.map((rule) => (
            <li key={rule}>{rule}</li>
          ))}
        </ul>
      </div>
    </section>
  );
}
