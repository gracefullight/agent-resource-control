import { createContext } from "react";
import { normalizeDesktopError } from "@/bridge/client";
import {
  type RefreshClock,
  refreshClock,
} from "@/dashboard/desktop-refresh-timing";

export class BridgeReadQueue {
  private tail = Promise.resolve();

  constructor(private readonly schedule: RefreshClock["schedule"]) {}

  async retry<T>(request: () => Promise<T>, current: () => boolean) {
    let delayMs = 100;
    while (current()) {
      try {
        return await request();
      } catch (error) {
        // The native permit may be held by a Dashboard refresh or a write.
        const { code, retryable } = normalizeDesktopError(error);
        if (code !== "busy" || !retryable) throw error;
        if (current())
          await new Promise<void>((resolve) => this.schedule(resolve, delayMs));
        delayMs = Math.min(1_000, delayMs * 2);
      }
    }
  }

  read<T>(request: () => Promise<T>, current: () => boolean) {
    const result = this.tail.then(() => this.retry(request, current));
    this.tail = result.then(
      () => undefined,
      () => undefined,
    );
    return result;
  }
}

export const BridgeReadQueueContext = createContext(
  new BridgeReadQueue(refreshClock.schedule),
);
