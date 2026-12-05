// Phase 4 Lane C (MTR-011, SRS 10.9 L1125, 15.6): the Meter view's Hour,
// Day, Week and Month usage trend through the registered meter_trend
// command. A segmented range control (exploration, not policy) selects the
// range; the trend is read only while the Dashboard is open and when the
// range changes, never on an animation loop. A late reply for an earlier
// range is dropped.
import { useContext, useEffect, useId, useState } from "react";
import { BridgeReadQueueContext } from "@/bridge/bridge-read-queue";
import type { TrendRange, TrendResult } from "@/bridge/learning.types";
import type { LearningClient } from "@/bridge/learning-client";
import type { TimeFormat } from "@/components/recorded-time";
import { Button } from "@/components/ui/button";
import { MeterTrendChart } from "@/dashboard/meter-trend-chart";
import {
  meterTrendMessages as m,
  TREND_RANGE_ORDER,
  trendRangeMessages,
} from "@/dashboard/meter-trend-messages";

export interface MeterTrendPanelProps extends TimeFormat {
  learning: LearningClient;
  open: boolean;
  // Unix milliseconds of the window end (default: the wall clock).
  now?: () => number;
}

type TrendState =
  | { phase: "loading"; value: TrendResult | null }
  | { phase: "ready"; value: TrendResult }
  | { phase: "failed"; value: TrendResult | null };

export function MeterTrendPanel({
  learning,
  open,
  now = Date.now,
  ...format
}: MeterTrendPanelProps) {
  const titleId = useId();
  const reads = useContext(BridgeReadQueueContext);
  const [range, setRange] = useState<TrendRange>("day");
  const [state, setState] = useState<TrendState>({
    phase: "loading",
    value: null,
  });
  useEffect(() => {
    if (!open) return;
    let current = true;
    setState((previous) => ({ phase: "loading", value: previous.value }));
    const query = { range, end_ms: Math.floor(now()) };
    void reads
      .retry(
        () => learning.trend(query),
        () => current,
      )
      .then(
        (reply) => {
          if (current && reply) setState({ phase: "ready", value: reply.data });
        },
        () => {
          if (current)
            setState((previous) => ({
              phase: "failed",
              value: previous.value,
            }));
        },
      );
    return () => {
      current = false;
    };
  }, [learning, open, range, now, reads]);
  const shown = state.value?.query.range === range ? state.value : null;
  return (
    <section
      aria-labelledby={titleId}
      aria-busy={state.phase === "loading"}
      className="grid gap-3 rounded-xl border border-border bg-background p-5"
    >
      <h2 id={titleId} className="text-lg font-semibold">
        {m.heading}
      </h2>
      <fieldset className="m-0 flex min-w-0 flex-wrap gap-2 border-0 p-0">
        <legend className="sr-only">{m.rangeGroup}</legend>
        {TREND_RANGE_ORDER.map((key) => (
          <Button
            key={key}
            variant={range === key ? "secondary" : "ghost"}
            aria-pressed={range === key}
            className="h-auto min-h-9"
            onClick={() => setRange(key)}
          >
            {trendRangeMessages[key].label}
          </Button>
        ))}
      </fieldset>
      <p className="text-sm">{trendRangeMessages[range].help}</p>
      <p className="text-xs text-muted-foreground">{m.rollupHelp}</p>
      {state.phase === "loading" && !shown && (
        <p className="text-sm">{m.loading}</p>
      )}
      {state.phase === "failed" && (
        <p role="status" className="text-sm text-destructive">
          {m.unavailable}
        </p>
      )}
      {shown && <MeterTrendChart trend={shown} {...format} />}
    </section>
  );
}
