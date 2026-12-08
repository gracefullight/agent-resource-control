// Phase 4 Lane C (AT-GUI-02, ADR-004, DEC-020, G-09): the switch-only
// Settings destination, grouped Build/Test/Traffic, Learning and GC (then
// Privacy and System, where diagnostics.local and the login items are
// switches). Every SRS 15.5 key is a switch on its registered bridge commands
// with the SRS 15.7 acknowledgement and rollback: the Agent Resource
// Control switch is the Dashboard's own (passed in, same state), the policy
// and switch catalogue keys (meter, traffic, detection, cleanup summary
// notifications, login items) use policy_switch_get/set, and the GC rows are
// the Sweeper view's rows (same store, same one-time first-run
// acknowledgement; the catalogue keys are not sweeper keys and never trigger
// it). A dependent line shows under a switch only while its parent switch is
// committed OFF. The locked safety policies are text without a switch role.
// No numeric, range or text input exists here.
import { type ReactNode, useId } from "react";
import type { InstallReleaseClient } from "@/bridge/install-release-client";
import type { PolicySwitchKey } from "@/bridge/learning.types";
import type { LearningClient } from "@/bridge/learning-client";
import type { SweepClient } from "@/bridge/sweep-client";
import { message } from "@/desktop-messages";
import { ConfirmedSwitchRow } from "@/settings/confirmed-switch-row";
import { LeastPrivilegeNotice } from "@/settings/least-privilege-banner";
import {
  CLEANUP_NOTIFICATION_SWITCH_KEYS,
  DIAGNOSTICS_SWITCH_KEYS,
  LEARNING_SWITCH_KEYS,
  settingsMessages as m,
  POLICY_SWITCH_LABELS,
  PRESSURE_ALERT_SWITCH_KEYS,
  STARTUP_SWITCH_KEYS,
  TELEMETRY_SWITCH_KEYS,
  TRAFFIC_SWITCH_KEYS,
} from "@/settings/settings-messages";
import { useConfirmedSwitches } from "@/settings/use-confirmed-switches";
import type { FirstRunStorage } from "@/sweeper/first-run-acknowledgement";
import { SweeperFirstRunNotice } from "@/sweeper/sweeper-first-run-notice";
import {
  SWEEPER_SWITCHES,
  SWEEPER_SWITCH_MESSAGES as sweeperMessages,
} from "@/sweeper/sweeper-switch-messages";
import { useSweeperSwitches } from "@/sweeper/use-sweeper-switches";

// The dependent line a Traffic switch shows while its parent is committed
// OFF: learning (adaptive, foreground) or Build & Test Traffic control
// (the three detectors, and the control's own explanation).
function trafficHelp(
  key: PolicySwitchKey,
  off: { learning: boolean; traffic: boolean },
): string | null {
  switch (key) {
    case "meter.enabled":
      return m.meterHelp;
    case "traffic.enabled":
      return off.traffic ? m.trafficOffHelp : null;
    case "traffic.detect_build":
    case "traffic.detect_test":
    case "traffic.detect_lint":
      return off.traffic ? m.detectOffHelp : null;
    case "traffic.adaptive":
      return off.learning ? m.adaptivePaused : null;
    case "traffic.foreground_priority":
      return off.learning ? m.foregroundDefaultHeadroom : null;
    default:
      return null;
  }
}

export interface SettingsViewProps {
  learning: LearningClient;
  sweep: SweepClient;
  open: boolean;
  firstRunStorage: FirstRunStorage | null;
  // The Dashboard's Agent Resource Control switch, rendered by its owner.
  governorSwitch?: ReactNode;
  // Phase 5 (R-019): the setup.status read behind the least-privilege
  // banner; defaults to the registered setup_status bridge command.
  setup?: Pick<InstallReleaseClient, "setupStatus">;
}

function SettingsGroup({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section
      aria-labelledby={id}
      className="grid gap-3 rounded-xl border border-border bg-background p-5"
    >
      <h3 id={id} className="font-semibold">
        {title}
      </h3>
      {children}
    </section>
  );
}

export function SettingsView({
  learning,
  sweep,
  open,
  firstRunStorage,
  governorSwitch,
  setup,
}: SettingsViewProps) {
  const traffic = useConfirmedSwitches(TRAFFIC_SWITCH_KEYS, learning, open);
  const learn = useConfirmedSwitches(LEARNING_SWITCH_KEYS, learning, open);
  const telemetry = useConfirmedSwitches(TELEMETRY_SWITCH_KEYS, sweep, open);
  const alerts = useConfirmedSwitches(
    PRESSURE_ALERT_SWITCH_KEYS,
    learning,
    open,
  );
  const diagnostics = useConfirmedSwitches(
    DIAGNOSTICS_SWITCH_KEYS,
    learning,
    open,
  );
  const cleanupNotes = useConfirmedSwitches(
    CLEANUP_NOTIFICATION_SWITCH_KEYS,
    learning,
    open,
  );
  const startup = useConfirmedSwitches(STARTUP_SWITCH_KEYS, learning, open);
  const gc = useSweeperSwitches(sweep, open, firstRunStorage);
  const off = {
    learning: learn.rows["learning.enabled"].state?.enabled === false,
    traffic: traffic.rows["traffic.enabled"].state?.enabled === false,
  };
  const meterOff = traffic.rows["meter.enabled"].state?.enabled === false;
  return (
    <section aria-labelledby="settings-title" className="grid gap-6">
      <div className="grid gap-1">
        <h2 id="settings-title" className="text-lg font-semibold">
          {m.title}
        </h2>
        <p className="text-sm text-muted-foreground">{m.intro}</p>
      </div>
      <LeastPrivilegeNotice client={setup} open={open} />
      <SettingsGroup title={m.trafficGroup}>
        {governorSwitch}
        <ul aria-label={m.trafficGroup} className="grid gap-3">
          {TRAFFIC_SWITCH_KEYS.map((key) => (
            <ConfirmedSwitchRow
              key={key}
              label={POLICY_SWITCH_LABELS[key]}
              row={traffic.rows[key]}
              help={trafficHelp(key, off)}
              onChange={(enabled) => void traffic.write(key, enabled)}
            />
          ))}
        </ul>
      </SettingsGroup>
      <SettingsGroup title={m.learningGroup}>
        <ul aria-label={m.learningGroup} className="grid gap-3">
          {LEARNING_SWITCH_KEYS.map((key) => (
            <ConfirmedSwitchRow
              key={key}
              label={POLICY_SWITCH_LABELS[key]}
              row={learn.rows[key]}
              help={meterOff ? m.learningPausedHelp : null}
              onChange={(enabled) => void learn.write(key, enabled)}
            />
          ))}
        </ul>
        <p className="text-sm text-muted-foreground">{m.learningLocal}</p>
      </SettingsGroup>
      <SettingsGroup title={m.gcGroup}>
        {gc.notice && (
          <SweeperFirstRunNotice
            onConfirm={gc.confirmNotice}
            onCancel={gc.cancelNotice}
          />
        )}
        <ul aria-label={m.gcGroup} className="grid gap-3">
          {SWEEPER_SWITCHES.map(({ key, label }) => (
            <ConfirmedSwitchRow
              key={key}
              label={label}
              row={gc.rows[key]}
              onChange={(enabled) => gc.request(key, enabled)}
            />
          ))}
          {CLEANUP_NOTIFICATION_SWITCH_KEYS.map((key) => (
            <ConfirmedSwitchRow
              key={key}
              label={POLICY_SWITCH_LABELS[key]}
              row={cleanupNotes.rows[key]}
              help={m.cleanupNotificationsHelp}
              onChange={(enabled) => void cleanupNotes.write(key, enabled)}
            />
          ))}
        </ul>
        <p className="text-sm">
          {sweeperMessages.projectRootsLabel}
          {": "}
          {gc.projectRoots &&
            `${gc.projectRoots.enabled ? sweeperMessages.projectRootsOn : sweeperMessages.projectRootsOff} · `}
          {sweeperMessages.projectRoots}
        </p>
      </SettingsGroup>
      <SettingsGroup title={m.systemGroup}>
        <ul aria-label={m.systemGroup} className="grid gap-3">
          <ConfirmedSwitchRow
            label={m.telemetryLabel}
            row={telemetry.rows["telemetry.enabled"]}
            onChange={(enabled) =>
              void telemetry.write("telemetry.enabled", enabled)
            }
          />
          <ConfirmedSwitchRow
            label={POLICY_SWITCH_LABELS["notifications.critical_pressure"]}
            row={alerts.rows["notifications.critical_pressure"]}
            help={m.criticalPressureHelp}
            onChange={(enabled) =>
              void alerts.write("notifications.critical_pressure", enabled)
            }
          />
          <ConfirmedSwitchRow
            label={POLICY_SWITCH_LABELS["diagnostics.local"]}
            row={diagnostics.rows["diagnostics.local"]}
            help={m.diagnosticsHelp}
            onChange={(enabled) =>
              void diagnostics.write("diagnostics.local", enabled)
            }
          />
          {STARTUP_SWITCH_KEYS.map((key) => (
            <ConfirmedSwitchRow
              key={key}
              label={POLICY_SWITCH_LABELS[key]}
              row={startup.rows[key]}
              help={
                key === "startup.desktop"
                  ? m.startupDesktopHelp
                  : m.startupDaemonHelp
              }
              onChange={(enabled) => void startup.write(key, enabled)}
            />
          ))}
        </ul>
      </SettingsGroup>
      <section
        aria-labelledby="settings-locked-title"
        className="grid gap-1 rounded-xl border border-border bg-background p-5"
      >
        <h3 id="settings-locked-title" className="font-semibold">
          {m.lockedTitle}
        </h3>
        <p className="text-sm text-muted-foreground">{m.lockedHelp}</p>
        <ul aria-label={m.lockedTitle} className="list-disc pl-5 text-sm">
          {sweeperMessages.locked.map((rule) => (
            <li key={rule}>{message(m.lockedRule, { rule })}</li>
          ))}
        </ul>
      </section>
    </section>
  );
}
