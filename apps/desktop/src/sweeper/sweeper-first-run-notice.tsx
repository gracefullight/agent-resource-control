// The one-time first-run acknowledgement shown inline before the first ON
// of a destructive sweeper switch (SRS 15.5), in the Sweeper panel and the
// Settings GC group alike.
import { Button } from "@/components/ui/button";
import { SWEEPER_SWITCH_MESSAGES as m } from "@/sweeper/sweeper-switch-messages";
import { TELEMETRY_FIRST_RUN_MESSAGES as firstRun } from "@/sweeper/telemetry-first-run-messages";

export function SweeperFirstRunNotice({
  onConfirm,
  onCancel,
}: {
  onConfirm(): void;
  onCancel(): void;
}) {
  return (
    <fieldset className="grid gap-2 rounded-md border border-border p-3">
      <legend className="px-1 text-sm font-medium">{m.noticeTitle}</legend>
      <p className="text-sm">{m.noticeIntro}</p>
      <ul className="list-disc pl-5 text-sm">
        {firstRun.sweep.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
      <p className="text-sm font-medium">{firstRun.permanent}</p>
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" onClick={onConfirm}>
          {m.noticeConfirm}
        </Button>
        <Button variant="outline" onClick={onCancel}>
          {m.noticeCancel}
        </Button>
      </div>
    </fieldset>
  );
}
