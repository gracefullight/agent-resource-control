// notifications.cleanup (SRS 15.4 L2120 "GC 성공: 조용히 Counter 업데이트;
// 알림 ON인 경우 요약 표시", SRS 15.5 L2153): the newest cleanup summary,
// read through the registered sweep_cleanup_summary command once for each
// Meter reading the Dashboard's refresh delivers (the refresh key), the
// pattern of the pressure alert. ONE role=status entry for the newest
// summary, so a repeated identical reading is not announced again; never a
// toast or an alert role. Each kind's count, then the reclaimed size,
// measured or labelled an estimate. With the switch OFF a quiet note
// replaces it, so an earlier summary is never shown as current; a failed
// read renders nothing.
import { useEffect, useState } from "react";
import type {
  CleanupSummaries,
  CleanupSummary,
} from "@/bridge/switch-catalogue.types";
import {
  type SwitchCatalogueClient,
  switchCatalogueClient,
} from "@/bridge/switch-catalogue-client";
import { readableTime, type TimeFormat } from "@/components/recorded-time";
import { cleanupSummaryMessages as m } from "@/dashboard/cleanup-summary-messages";
import { message } from "@/desktop-messages";
import { formatReclaimedBytes } from "@/sweeper/format-reclaimed-bytes";

export interface CleanupSummaryStatusProps extends TimeFormat {
  client?: Pick<SwitchCatalogueClient, "cleanupSummary">;
  open: boolean;
  // Changes when the Dashboard refresh delivers a new Meter reading.
  refreshKey: number | null;
}

/** The sentence of one summary: counts per kind, then the reclaimed size. */
export function cleanupSummarySentence(
  summary: CleanupSummary,
  format: TimeFormat,
): string {
  const counts = summary.counts
    .map(({ kind, deleted }) => {
      const forms = m.kind[kind];
      return deleted === 1
        ? forms.one
        : message(forms.other, { count: deleted });
    })
    .join(m.separator);
  const size = formatReclaimedBytes(summary.reclaimed_bytes);
  return message(m.cleaned, {
    time: readableTime(summary.recorded_at_ms, format),
    counts,
    size: message(
      summary.bytes_basis === "measured" ? m.measured : m.estimate,
      { size },
    ),
  });
}

export function CleanupSummaryStatus({
  client = switchCatalogueClient,
  open,
  refreshKey,
  ...format
}: CleanupSummaryStatusProps) {
  const [read, setRead] = useState<CleanupSummaries | null>(null);
  useEffect(() => {
    // One read per delivered Meter reading (the first one included).
    if (!open || refreshKey === null) return;
    let current = true;
    client.cleanupSummary().then(
      (reply) => {
        if (current) setRead(reply.data);
      },
      () => {
        if (current) setRead(null);
      },
    );
    return () => {
      current = false;
    };
  }, [client, open, refreshKey]);

  if (!read) return null;
  if (!read.enabled)
    return <p className="mt-2 text-xs text-muted-foreground">{m.off}</p>;
  const newest = read.summaries[0];
  if (!newest) return null;
  return (
    <p role="status" aria-label={m.label} className="mt-2 text-sm">
      {cleanupSummarySentence(newest, format)}
    </p>
  );
}
