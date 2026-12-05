// Phase 4 learning and foreground, Lane C (POL-013 item 1): recorded
// metrics before and after learning as a semantic table, which is also the
// text alternative. The caption names the split point and the active
// learned policy version (and the version a rollback left). Styling is
// neutral: no colour, no delta arrows, no improvement wording, and a cell
// without recorded rows is "No data", never 0.
import { useId } from "react";
import type {
  BeforeAfter,
  EffectCell,
  EffectMetric,
} from "@/bridge/learning.types";
import { readableTime, type TimeFormat } from "@/components/recorded-time";
import {
  effectMetricMessages,
  learningEffectMessages as m,
} from "@/dashboard/learning-effect-messages";
import { message } from "@/desktop-messages";

export function formatEffectCell(
  metric: EffectMetric,
  cell: EffectCell,
): string {
  if (cell.value === null) return m.noData;
  const digits =
    metric === "pressure_events" || metric === "swap_events" ? 0 : 1;
  const unit = effectMetricMessages[metric].unit;
  const value = `${cell.value.toFixed(digits)}${unit ? ` ${unit}` : ""}`;
  return `${value} (${message(m.samples, { count: cell.sample_count })})`;
}

export function learningEffectCaption(
  beforeAfter: BeforeAfter,
  format: TimeFormat,
): string {
  const split = beforeAfter.split;
  const splitText =
    split === null
      ? m.captionNone
      : split.kind === "activation"
        ? message(m.captionActivation, {
            time: readableTime(split.at_ms, format),
          })
        : message(m.captionVersion, {
            id: split.policy_version_id ?? "",
            time: readableTime(split.at_ms, format),
          });
  const active = beforeAfter.active_policy_version_id;
  const from = beforeAfter.rolled_back_from_id;
  const versionText =
    active === null
      ? m.activeVersionNone
      : from === null
        ? message(m.activeVersion, { id: active })
        : message(m.activeVersionRolledBack, { id: active, from });
  return `${splitText} ${versionText}`;
}

interface LearningBeforeAfterTableProps extends TimeFormat {
  beforeAfter: BeforeAfter;
}
export function LearningBeforeAfterTable({
  beforeAfter,
  ...format
}: LearningBeforeAfterTableProps) {
  const titleId = useId();
  return (
    <section aria-labelledby={titleId} className="mt-4 space-y-2">
      <h4 id={titleId} className="text-sm font-medium">
        {m.tableHeading}
      </h4>
      <p className="text-xs text-muted-foreground">{m.tableHelp}</p>
      <div className="overflow-x-auto">
        <table className="w-full min-w-[20rem] border-collapse text-left text-sm">
          <caption className="caption-top pb-2 text-left text-xs text-muted-foreground">
            {learningEffectCaption(beforeAfter, format)}
          </caption>
          <thead>
            <tr className="border-b border-border">
              <th scope="col" className="py-1 pr-3 font-medium">
                {m.metricColumn}
              </th>
              <th scope="col" className="py-1 pr-3 font-medium">
                {m.beforeColumn}
              </th>
              <th scope="col" className="py-1 font-medium">
                {m.afterColumn}
              </th>
            </tr>
          </thead>
          <tbody>
            {beforeAfter.metrics.map((row) => (
              <tr key={row.metric} className="border-b border-border">
                <th scope="row" className="py-1 pr-3 font-normal">
                  {effectMetricMessages[row.metric].label}
                </th>
                <td className="py-1 pr-3">
                  {formatEffectCell(row.metric, row.before)}
                </td>
                <td className="py-1">
                  {formatEffectCell(row.metric, row.after)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
