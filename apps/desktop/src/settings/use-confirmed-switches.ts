// Phase 4 Lane C (AT-GUI-02, AT-GUI-03): the shared state machine of every
// daemon-confirmed switch, generalized from the Sweeper panel. A switch
// shows only the value the daemon confirmed (SRS 15.6, 15.7): during a
// write it keeps the confirmed value and is marked applying; a CONFLICT or
// REJECTED reply restores the daemon's committed switch from the reply and
// keeps its reason; a lost acknowledgement is an unknown outcome followed by
// one read-back. Nothing is ever re-sent automatically.
//
// Rows live in one store per bridge client, shared by Settings, Sweeper
// and the startup telemetry panel.
import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useSyncExternalStore,
} from "react";
import {
  type BridgeReadQueue,
  BridgeReadQueueContext,
} from "@/bridge/bridge-read-queue";
import { SWEEPER_SWITCH_MESSAGES as m } from "@/sweeper/sweeper-switch-messages";

export type RefusalReason = keyof typeof m.causes;
export interface ConfirmedSwitchState {
  enabled: boolean;
  revision: number;
}
export type ConfirmedSwitchMutation<S> =
  | { status: "COMMITTED"; switch: S }
  | { status: "CONFLICT" | "REJECTED"; switch: S; reason: RefusalReason };
// The registered get/set bridge commands of one switch family.
export interface SwitchPort<K extends string, S> {
  getSwitch(key: K): Promise<{ data: { switch: S } }>;
  setSwitch(request: {
    key: K;
    enabled: boolean;
    expected_revision: number;
    mutation_id: string;
  }): Promise<{ data: ConfirmedSwitchMutation<S> }>;
}

export type ConfirmedSwitchPhase =
  | "loading"
  | "ready"
  | "applying"
  | "unavailable";
export interface ConfirmedSwitchRow<S = ConfirmedSwitchState> {
  state: S | null;
  phase: ConfirmedSwitchPhase;
  // The plain-language cause of the last refusal or unknown outcome.
  cause: string | null;
  // REVISION_EXHAUSTED: no later write can succeed, so none is offered.
  locked: boolean;
}

const INITIAL: ConfirmedSwitchRow<never> = {
  state: null,
  phase: "loading",
  cause: null,
  locked: false,
};

class SwitchStore {
  rows: Readonly<Record<string, ConfirmedSwitchRow<unknown>>> = {};
  private listeners = new Set<() => void>();
  private readGenerations = new Map<string, number>();
  private refreshes = new Map<string, number>();
  private observers = new Map<string, number>();
  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };
  snapshot = () => this.rows;
  row(key: string): ConfirmedSwitchRow<unknown> {
    return this.rows[key] ?? INITIAL;
  }
  private readGeneration(key: string) {
    return this.readGenerations.get(key) ?? 0;
  }
  private invalidateReads(key: string) {
    const generation = this.readGeneration(key) + 1;
    this.readGenerations.set(key, generation);
    return generation;
  }
  beginMutation(key: string) {
    const generation = this.invalidateReads(key);
    this.patch(key, { phase: "applying", cause: null });
    return generation;
  }
  isReadCurrent(key: string, generation: number) {
    return this.observers.has(key) && this.readGeneration(key) === generation;
  }
  watch(
    key: string,
    reads: BridgeReadQueue,
    read: () => Promise<{ data: { switch: unknown } }>,
  ) {
    this.observers.set(key, (this.observers.get(key) ?? 0) + 1);
    this.refresh(key, reads, read);
    return () => {
      const remaining = (this.observers.get(key) ?? 1) - 1;
      if (remaining === 0) {
        this.observers.delete(key);
        this.invalidateReads(key);
      } else {
        this.observers.set(key, remaining);
      }
    };
  }
  refresh(
    key: string,
    reads: BridgeReadQueue,
    read: () => Promise<{ data: { switch: unknown } }>,
  ) {
    if (!this.observers.has(key) || this.row(key).phase === "applying") return;
    const generation = this.readGeneration(key);
    if (this.refreshes.get(key) === generation) return;

    // Settings and startup share one refresh during continuous observation.
    // A mutation or the departure of the last observer invalidates it.
    this.refreshes.set(key, generation);
    const current = () => this.isReadCurrent(key, generation);
    void reads
      .read(read, current)
      .then(
        (reply) => {
          if (!reply || !current()) return;
          const cause = this.row(key).cause;
          this.patch(key, {
            state: reply.data.switch,
            phase: "ready",
            cause: cause === m.outcomeUnknownStale ? m.outcomeUnknown : cause,
          });
        },
        () => {
          if (current()) this.patch(key, { phase: "unavailable" });
        },
      )
      .finally(() => {
        if (this.refreshes.get(key) === generation) this.refreshes.delete(key);
      });
  }
  patch(key: string, change: Partial<ConfirmedSwitchRow<unknown>>) {
    this.rows = { ...this.rows, [key]: { ...this.row(key), ...change } };
    for (const listener of this.listeners) listener();
  }
}
const stores = new WeakMap<object, SwitchStore>();
function storeOf(port: object): SwitchStore {
  let store = stores.get(port);
  if (!store) {
    store = new SwitchStore();
    stores.set(port, store);
  }
  return store;
}

const nonce = () =>
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (v) =>
    v.toString(16).padStart(2, "0"),
  ).join("");

const errorCode = (error: unknown) =>
  typeof error === "object" && error !== null && "code" in error
    ? (error as { code: unknown }).code
    : undefined;

// `keys` must be a stable (module-level) array.
export function useConfirmedSwitches<
  K extends string,
  S extends ConfirmedSwitchState,
>(keys: readonly K[], port: SwitchPort<K, S>, open: boolean) {
  const reads = useContext(BridgeReadQueueContext);
  const store = storeOf(port);
  const all = useSyncExternalStore(store.subscribe, store.snapshot);
  const rows = useMemo(
    () =>
      Object.fromEntries(
        keys.map((key) => [key, all[key] ?? INITIAL]),
      ) as Record<K, ConfirmedSwitchRow<S>>,
    [all, keys],
  );

  useEffect(() => {
    if (!open) return;
    const unwatch = keys.map((key) =>
      store.watch(key, reads, () => port.getSwitch(key)),
    );
    return () => {
      for (const stop of unwatch) stop();
    };
  }, [keys, port, open, reads, store]);

  const write = useCallback(
    async (key: K, enabled: boolean) => {
      const row = store.row(key) as ConfirmedSwitchRow<S>;
      if (!row.state || row.phase !== "ready" || row.locked) return false;
      const before = row.state;
      const readSwitch = () => port.getSwitch(key);
      const generation = store.beginMutation(key);
      const current = () => store.isReadCurrent(key, generation);
      let refreshAfterWrite = false;
      try {
        const reply = await port.setSwitch({
          key,
          enabled,
          expected_revision: before.revision,
          mutation_id: `${before.revision}-${nonce()}`,
        });
        const outcome = reply.data;
        if (outcome.status === "COMMITTED") {
          store.patch(key, { state: outcome.switch, phase: "ready" });
          return true;
        }
        // Refused: show the daemon's committed switch and its reason.
        store.patch(key, {
          state: outcome.switch,
          phase: "ready",
          cause: m.causes[outcome.reason],
          locked: outcome.reason === "REVISION_EXHAUSTED",
        });
      } catch (error) {
        if (errorCode(error) === "rejected") {
          // The bridge confirmed no effect: the confirmed value stands.
          store.patch(key, { phase: "ready", cause: m.busy });
          refreshAfterWrite = true;
          return false;
        }
        const read = current()
          ? await reads.read(readSwitch, current).catch(() => undefined)
          : undefined;
        if (read && current()) {
          store.patch(key, {
            state: read.data.switch,
            phase: "ready",
            cause: m.outcomeUnknown,
          });
          return false;
        }
        store.patch(key, {
          phase: current() ? "unavailable" : "loading",
          cause: m.outcomeUnknownStale,
        });
      } finally {
        // A visit that started during the write could not refresh until now.
        if (refreshAfterWrite || !current())
          store.refresh(key, reads, readSwitch);
      }
      return false;
    },
    [port, reads, store],
  );

  return { rows, write };
}
