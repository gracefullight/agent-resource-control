// Lane C (phase-3-closeout, AT-GUI-03): the state of the Sweeper switch
// panel. The switch rows are the shared confirmed-switch state
// (settings/use-confirmed-switches.ts, Phase 4 Lane C), so the Settings GC
// group and the Sweeper view render the same daemon-confirmed rows. This
// hook adds the one-time first-run acknowledgement before the first ON of
// a destructive key and the read-only `sweeper.project_roots` state.
import { useCallback, useContext, useEffect, useState } from "react";
import { BridgeReadQueueContext } from "@/bridge/bridge-read-queue";
import type { SweepSwitchState } from "@/bridge/sweep.types";
import type { SweepClient } from "@/bridge/sweep-client";
import {
  type ConfirmedSwitchPhase,
  type ConfirmedSwitchRow,
  useConfirmedSwitches,
} from "@/settings/use-confirmed-switches";
import {
  type FirstRunStorage,
  isFirstRunAcknowledged,
  rememberFirstRunAcknowledged,
} from "@/sweeper/first-run-acknowledgement";
import {
  isDestructiveSweeperKey,
  SWEEPER_SWITCHES,
  type WritableSweeperKey,
} from "@/sweeper/sweeper-switch-messages";

export type SweeperSwitchPhase = ConfirmedSwitchPhase;
export type SweeperSwitchRow = ConfirmedSwitchRow<SweepSwitchState>;

const SWEEPER_KEYS: readonly WritableSweeperKey[] = SWEEPER_SWITCHES.map(
  ({ key }) => key,
);

export function useSweeperSwitches(
  sweep: SweepClient,
  open: boolean,
  storage: FirstRunStorage | null,
) {
  const { rows, write } = useConfirmedSwitches(SWEEPER_KEYS, sweep, open);
  const [projectRoots, setProjectRoots] = useState<SweepSwitchState | null>(
    null,
  );
  const [notice, setNotice] = useState<WritableSweeperKey | null>(null);
  const reads = useContext(BridgeReadQueueContext);

  useEffect(() => {
    if (!open) return;
    let current = true;
    void reads
      .read(
        () => sweep.getSwitch("sweeper.project_roots"),
        () => current,
      )
      .then(
        (reply) => {
          if (current && reply) setProjectRoots(reply.data.switch);
        },
        () => undefined,
      );
    return () => {
      current = false;
    };
  }, [sweep, open, reads]);

  // The first ON of a destructive key waits for the one-time first-run
  // acknowledgement; nothing is sent before it.
  const request = useCallback(
    (key: WritableSweeperKey, enabled: boolean) => {
      if (
        enabled &&
        isDestructiveSweeperKey(key) &&
        !isFirstRunAcknowledged(storage)
      ) {
        setNotice(key);
        return;
      }
      void write(key, enabled);
    },
    [storage, write],
  );

  const confirmNotice = useCallback(() => {
    if (!notice) return;
    rememberFirstRunAcknowledged(storage);
    setNotice(null);
    void write(notice, true);
  }, [notice, storage, write]);

  const cancelNotice = useCallback(() => setNotice(null), []);

  return { rows, projectRoots, notice, request, confirmNotice, cancelNotice };
}
