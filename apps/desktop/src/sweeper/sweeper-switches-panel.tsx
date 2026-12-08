// Lane C (phase-3-closeout, AT-GUI-03): the SRS 15.5 sweeper.* switches on
// the registered sweep_switch_get / sweep_switch_set bridge commands.
// Switch-only controls (ADR-004, DEC-020: no numeric input), ON and OFF
// with equal weight and no preselected value: each switch shows the value
// the daemon confirmed. A refusal restores the daemon's committed value
// and shows its reason beside the switch. The first ON of a destructive
// key reuses the first-run acknowledgement, shown once, inline. The rows
// and the notice are shared with the Settings GC group (Phase 4 Lane C).
// While Agent Resource Control is committed OFF, a dependent line says the
// switches are held (SRS 7.3 L624); they stay operable and keep their value.
import { useId, useState } from "react";
import type { SweepClient } from "@/bridge/sweep-client";
import { ConfirmedSwitchRow } from "@/settings/confirmed-switch-row";
import {
  defaultFirstRunStorage,
  type FirstRunStorage,
} from "@/sweeper/first-run-acknowledgement";
import { SweeperFirstRunNotice } from "@/sweeper/sweeper-first-run-notice";
import {
  SWEEPER_SWITCH_MESSAGES as m,
  SWEEPER_SWITCHES,
} from "@/sweeper/sweeper-switch-messages";
import {
  type GovernorReader,
  useGovernorHeld,
} from "@/sweeper/use-governor-held";
import { useSweeperSwitches } from "@/sweeper/use-sweeper-switches";

export interface SweeperSwitchesPanelProps {
  sweep: SweepClient;
  open: boolean;
  // Where the first-run acknowledgement is remembered (default: localStorage).
  firstRunStorage?: FirstRunStorage | null | undefined;
  // The committed master switch (default: the governor_get_switch command).
  governor?: GovernorReader;
}

export function SweeperSwitchesPanel({
  sweep,
  open,
  firstRunStorage,
  governor,
}: SweeperSwitchesPanelProps) {
  const titleId = useId();
  const held = useGovernorHeld(governor, open);
  const [storage] = useState(() => firstRunStorage ?? defaultFirstRunStorage());
  const { rows, projectRoots, notice, request, confirmNotice, cancelNotice } =
    useSweeperSwitches(sweep, open, storage);
  return (
    <section aria-labelledby={titleId} className="grid gap-3">
      <h3 id={titleId} className="font-medium">
        {m.title}
      </h3>
      <p className="text-sm text-muted-foreground">{m.intro}</p>
      {held && <p className="text-sm font-medium">{m.governorHeld}</p>}
      {notice && (
        <SweeperFirstRunNotice
          onConfirm={confirmNotice}
          onCancel={cancelNotice}
        />
      )}
      <ul aria-label={m.title} className="grid gap-3">
        {SWEEPER_SWITCHES.map(({ key, label }) => (
          <ConfirmedSwitchRow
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
