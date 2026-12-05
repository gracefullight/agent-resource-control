// Lane C (phase-3-closeout, AT-GUI-03): the state of the Sweeper switch
// panel. A switch shows only the value the daemon confirmed (SRS 15.6,
// 15.7): during a write it keeps the confirmed value and is marked
// applying; a CONFLICT or REJECTED reply restores the daemon's committed
// switch from the reply and keeps its reason; a lost acknowledgement is an
// unknown outcome followed by one read-back. Nothing is ever re-sent
// automatically.
import { useCallback, useEffect, useRef, useState } from "react";
import type { SweepSwitchState } from "@/bridge/sweep.types";
import type { SweepClient } from "@/bridge/sweep-client";
import {
  type FirstRunStorage,
  isFirstRunAcknowledged,
  rememberFirstRunAcknowledged,
} from "@/sweeper/first-run-acknowledgement";
import {
  isDestructiveSweeperKey,
  SWEEPER_SWITCH_MESSAGES as m,
  SWEEPER_SWITCHES,
  type WritableSweeperKey,
} from "@/sweeper/sweeper-switch-messages";

export type SweeperSwitchPhase =
  | "loading"
  | "ready"
  | "applying"
  | "unavailable";
export interface SweeperSwitchRow {
  state: SweepSwitchState | null;
  phase: SweeperSwitchPhase;
  // The plain-language cause of the last refusal or unknown outcome.
  cause: string | null;
  // REVISION_EXHAUSTED: no later write can succeed, so none is offered.
  locked: boolean;
}
type Rows = Record<WritableSweeperKey, SweeperSwitchRow>;

const initialRows = (): Rows =>
  Object.fromEntries(
    SWEEPER_SWITCHES.map(({ key }) => [
      key,
      { state: null, phase: "loading", cause: null, locked: false },
    ]),
  ) as Rows;

const nonce = () =>
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (v) =>
    v.toString(16).padStart(2, "0"),
  ).join("");

const errorCode = (error: unknown) =>
  typeof error === "object" && error !== null && "code" in error
    ? (error as { code: unknown }).code
    : undefined;

export function useSweeperSwitches(
  sweep: SweepClient,
  open: boolean,
  storage: FirstRunStorage | null,
) {
  const [rows, setRows] = useState<Rows>(initialRows);
  const [projectRoots, setProjectRoots] = useState<SweepSwitchState | null>(
    null,
  );
  const [notice, setNotice] = useState<WritableSweeperKey | null>(null);
  const live = useRef(true);
  const rowsRef = useRef(rows);
  rowsRef.current = rows;

  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  const patch = useCallback(
    (key: WritableSweeperKey, change: Partial<SweeperSwitchRow>) => {
      if (!live.current) return;
      setRows((current) => ({
        ...current,
        [key]: { ...current[key], ...change },
      }));
    },
    [],
  );

  useEffect(() => {
    if (!open) return;
    let current = true;
    for (const { key } of SWEEPER_SWITCHES) {
      sweep.getSwitch(key).then(
        (reply) => {
          if (current) patch(key, { state: reply.data.switch, phase: "ready" });
        },
        () => {
          if (current) patch(key, { phase: "unavailable" });
        },
      );
    }
    sweep.getSwitch("sweeper.project_roots").then(
      (reply) => {
        if (current && live.current) setProjectRoots(reply.data.switch);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [sweep, open, patch]);

  const write = useCallback(
    async (key: WritableSweeperKey, enabled: boolean) => {
      const row = rowsRef.current[key];
      if (!row.state || row.phase !== "ready" || row.locked) return;
      const before = row.state;
      patch(key, { phase: "applying", cause: null });
      try {
        const reply = await sweep.setSwitch({
          key,
          enabled,
          expected_revision: before.revision,
          mutation_id: `${before.revision}-${nonce()}`,
        });
        const outcome = reply.data;
        if (outcome.status === "COMMITTED") {
          patch(key, { state: outcome.switch, phase: "ready" });
          return;
        }
        // Refused: show the daemon's committed switch and its reason.
        patch(key, {
          state: outcome.switch,
          phase: "ready",
          cause: m.causes[outcome.reason],
          locked: outcome.reason === "REVISION_EXHAUSTED",
        });
      } catch (error) {
        if (errorCode(error) === "rejected") {
          // The bridge confirmed no effect: the confirmed value stands.
          patch(key, { phase: "ready", cause: m.busy });
          return;
        }
        patch(key, { cause: m.outcomeUnknown });
        try {
          const read = await sweep.getSwitch(key);
          patch(key, { state: read.data.switch, phase: "ready" });
        } catch {
          patch(key, { phase: "unavailable", cause: m.outcomeUnknownStale });
        }
      }
    },
    [sweep, patch],
  );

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
