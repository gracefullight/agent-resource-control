// NFR-006 item 2 (MET-029 proxy; Phase 4 closeout Lane C):
// ui.sample_to_render_ms, the delay from the bridge's receipt of a Meter
// sample (Received.received_at_ms, stamped by the registered bridge) to the
// committed render that shows it. The render time is read from an injected
// clock in a layout effect, right after React commits the render carrying
// that reply, once per reply. Both ends are Unix wall-clock milliseconds; a
// negative or non-finite difference (a clock step) is not a measurement and
// is reported as null, never clamped. The sample's own delay to the bridge
// is the daemon's monotonic MeterSnapshot.age_ms.
import { useLayoutEffect, useRef, useState } from "react";
import type { Received } from "@/bridge/types";

export const SAMPLE_TO_RENDER_METRIC = "ui.sample_to_render_ms";
export type RenderClock = () => number;
export const wallClock: RenderClock = () => Date.now();

export function sampleToRenderMs(
  receivedAtMs: number,
  renderedAtMs: number,
): number | null {
  const delay = renderedAtMs - receivedAtMs;
  return Number.isFinite(delay) && delay >= 0 ? delay : null;
}

// The measured delay of the reply currently rendered, or null before its
// commit, without a reply, or when the clocks disagree.
export function useSampleToRenderDelay(
  reply: Received<unknown> | null,
  clock: RenderClock = wallClock,
): number | null {
  const measured = useRef<Received<unknown> | null>(null);
  const [delay, setDelay] = useState<{
    reply: Received<unknown>;
    ms: number;
  } | null>(null);
  useLayoutEffect(() => {
    if (measured.current === reply) return;
    measured.current = reply;
    const ms = reply ? sampleToRenderMs(reply.received_at_ms, clock()) : null;
    setDelay(reply && ms !== null ? { reply, ms } : null);
  }, [reply, clock]);
  return delay && delay.reply === reply ? delay.ms : null;
}
