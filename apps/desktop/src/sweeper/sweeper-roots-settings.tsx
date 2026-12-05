// Lane A: the Project Sweep folder settings (SWP-026, SRS §12.14, §15.5).
// The same add/remove/pause/resume/list as `arcctl sweep roots`, through the
// one registered `sweep_roots` bridge command. The scope and
// permanent-deletion notice is shown before the add write, naming the
// catalogue ages and the current Delete Unused Dependencies state; the
// derived `sweeper.project_roots` state is read, never written here.
import { useEffect, useRef, useState } from "react";
import type {
  ActivityEntry,
  RootEntry,
  RootsRequest,
  RootsResult,
} from "@/bridge/sweep.types";
import type { SweepClient } from "@/bridge/sweep-client";
import type { DesktopError, Received } from "@/bridge/types";
import { readableTime, type TimeFormat } from "@/components/recorded-time";
import { Button } from "@/components/ui/button";
import { formatReclaimedBytes } from "@/sweeper/format-reclaimed-bytes";

const m = {
  title: "Sweep My Project Folders",
  help: "ARC scans Git repositories under each registered folder every 24 hours and deletes only gitignored, known generated paths.",
  empty: "No project folders registered. Sweep My Project Folders is off.",
  on: "Sweep My Project Folders is on.",
  off: "Sweep My Project Folders is off.",
  checking: "Checking registered folders…",
  pathLabel: "Folder path",
  add: "Add folder",
  pause: "Pause",
  resume: "Resume",
  remove: "Remove",
  active: "Active",
  paused: "Paused",
  lastScan: "last scan",
  nextScan: "next scan",
  notYet: "not yet",
  candidates: "candidates",
  protectedCount: "protected",
  reclaimed: "reclaimed",
  noticeTitle: "Before you register this folder",
  noticeBuild:
    "build output (target/, dist/, build/, .next/ …) inactive for 30 days",
  noticeDeps:
    "dependency directories (node_modules/, .venv/ …) inactive for 90 days, only when Delete Unused Dependencies is ON",
  noticeDepsState: (on: boolean | null) =>
    on === null ? "currently unknown" : on ? "currently ON" : "currently OFF",
  noticeKeep:
    "Tracked files, .env and every gitignored file outside this catalogue are never deleted.",
  noticePermanent:
    "Permanent removal: deleted files do not go to the Trash and cannot be undone.",
  noticeControl: "Pause or remove a folder here at any time.",
  // The specific refusal reason stays on the CLI (arcctl sweep roots).
  refused:
    "The daemon refused the change. Check that the folder exists and is not inside, or containing, another registered folder.",
  // A sent mutation whose reply is lost or is an error reply reaches the
  // WebView as `uncertain`: the folder list is read again, never assumed.
  uncertain:
    "ARC could not confirm the change. The folder list below was read again from the daemon; if the change is missing, check that the folder exists and is not inside, or containing, another registered folder.",
  stale: "The folder list could not be read again and may be out of date.",
  unavailable: "The daemon is not reachable. Try again once it is running.",
  activity: "Recent Project Sweep activity",
  readActivity: "Load activity",
  activityEmpty: "No Project Sweep activity recorded.",
  activityFailed: "Project Sweep activity is unavailable.",
} as const;

function errorText(error: DesktopError): string {
  switch (error.code) {
    case "rejected":
      return m.refused;
    case "uncertain":
      return m.uncertain;
    case "unavailable":
    case "busy":
      return m.unavailable;
    default:
      return `${m.refused} (${error.code})`;
  }
}

const time = (at: number | undefined, format: TimeFormat) =>
  at === undefined ? m.notYet : readableTime(at, format);

function rootFigures(root: RootEntry): string {
  const protectedText = `${root.protected_count ?? 0} ${m.protectedCount}${
    root.top_protection_reason ? ` (${root.top_protection_reason})` : ""
  }`;
  return [
    `${root.candidate_count ?? 0} ${m.candidates}`,
    protectedText,
    `${formatReclaimedBytes(root.reclaimed_bytes ?? 0)} ${m.reclaimed}`,
  ].join(" · ");
}

export interface SweeperRootsSettingsProps extends TimeFormat {
  sweep: SweepClient;
  open: boolean;
}
export function SweeperRootsSettings({
  sweep,
  open,
  ...format
}: SweeperRootsSettingsProps) {
  const [result, setResult] = useState<Received<RootsResult> | null>(null);
  const [dependencyDirs, setDependencyDirs] = useState<boolean | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<DesktopError | null>(null);
  const [pending, setPending] = useState<string | null>(null);
  const [status, setStatus] = useState("");
  const [stale, setStale] = useState(false);
  const [path, setPath] = useState("");
  const [activity, setActivity] = useState<ActivityEntry[] | null>(null);
  const [activityLoading, setActivityLoading] = useState(false);
  const [activityFailed, setActivityFailed] = useState(false);
  const mounted = useRef(false);

  async function read() {
    setLoading(true);
    setError(null);
    setStale(false);
    try {
      const reply = await sweep.roots({ action: "list" });
      const deps = await sweep.getSwitch("sweeper.dependency_dirs");
      if (!mounted.current) return;
      setResult(reply);
      setDependencyDirs(deps.data.switch.enabled);
    } catch (cause) {
      if (mounted.current) setError(cause as DesktopError);
    } finally {
      if (mounted.current) setLoading(false);
    }
  }

  // biome-ignore lint/correctness/useExhaustiveDependencies: read only when the destination opens
  useEffect(() => {
    mounted.current = true;
    if (open) void read();
    return () => {
      mounted.current = false;
    };
  }, [open, sweep]);

  // After an unconfirmed mutation, show the daemon's observed list.
  async function reread() {
    try {
      const reply = await sweep.roots({ action: "list" });
      if (mounted.current) setResult(reply);
    } catch {
      if (mounted.current) setStale(true);
    }
  }

  async function mutate(request: RootsRequest, verb: string, subject: string) {
    setPending(verb);
    setError(null);
    setStatus("");
    setStale(false);
    try {
      const reply = await sweep.roots(request);
      if (!mounted.current) return;
      setResult(reply);
      setStatus(
        reply.data.changed ? `${verb}: ${subject}` : `No change: ${subject}`,
      );
      if (request.action === "add") setPath("");
    } catch (cause) {
      if (!mounted.current) return;
      const failure = cause as DesktopError;
      setError(failure);
      if (failure.code === "uncertain") await reread();
    } finally {
      if (mounted.current) setPending(null);
    }
  }

  async function readActivity() {
    setActivityLoading(true);
    setActivityFailed(false);
    try {
      const reply = await sweep.history({ kind: "project" });
      if (mounted.current) setActivity(reply.data.entries);
    } catch {
      if (mounted.current) setActivityFailed(true);
    } finally {
      if (mounted.current) setActivityLoading(false);
    }
  }

  const roots = result?.data.roots ?? [];
  const trimmed = path.trim();
  return (
    <section aria-labelledby="sweeper-roots-title" className="grid gap-2">
      <h3 id="sweeper-roots-title" className="font-medium">
        {m.title}
      </h3>
      <p className="text-sm text-muted-foreground">{m.help}</p>
      <div
        role="status"
        aria-live="polite"
        aria-atomic="true"
        className="text-sm"
      >
        {loading && <p>{m.checking}</p>}
        {error && <p className="text-destructive">{errorText(error)}</p>}
        {stale && <p className="text-destructive">{m.stale}</p>}
        {!loading && !error && status && <p>{status}</p>}
        {!loading && !error && !status && result && (
          <p>{result.data.project_roots_enabled ? m.on : m.off}</p>
        )}
      </div>
      {result && roots.length === 0 && <p className="text-sm">{m.empty}</p>}
      {roots.length > 0 && (
        <ul aria-label={m.title} className="grid gap-2 text-sm">
          {roots.map((root) => (
            <li
              key={root.path}
              className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-2"
            >
              <div className="min-w-0">
                <p className="break-all font-medium">{root.path}</p>
                <p className="text-xs text-muted-foreground">
                  {root.state === "active" ? m.active : m.paused} · {m.lastScan}{" "}
                  {time(root.last_scan_at_ms, format)} · {m.nextScan}{" "}
                  {time(root.next_scan_at_ms, format)}
                </p>
                <p className="text-xs text-muted-foreground">
                  {rootFigures(root)}
                </p>
              </div>
              <div className="flex gap-2">
                <Button
                  variant="outline"
                  className="h-auto min-h-9"
                  disabled={pending !== null}
                  onClick={() =>
                    void mutate(
                      root.state === "active"
                        ? { action: "pause", path: root.path }
                        : { action: "resume", path: root.path },
                      root.state === "active" ? "Paused" : "Resumed",
                      root.path,
                    )
                  }
                >
                  {root.state === "active" ? m.pause : m.resume}
                </Button>
                <Button
                  variant="outline"
                  className="h-auto min-h-9"
                  disabled={pending !== null}
                  onClick={() =>
                    void mutate(
                      { action: "remove", path: root.path },
                      "Removed",
                      root.path,
                    )
                  }
                >
                  {m.remove}
                </Button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {trimmed !== "" && (
        <fieldset
          aria-label={m.noticeTitle}
          className="grid gap-1 rounded-md border border-border p-3 text-sm"
        >
          <p className="font-medium">
            {m.noticeTitle}: {trimmed}
          </p>
          <ul className="list-disc pl-5">
            <li>{m.noticeBuild}</li>
            <li>
              {m.noticeDeps} ({m.noticeDepsState(dependencyDirs)})
            </li>
          </ul>
          <p>{m.noticeKeep}</p>
          <p className="font-medium">{m.noticePermanent}</p>
          <p className="text-xs text-muted-foreground">{m.noticeControl}</p>
        </fieldset>
      )}
      <div className="flex flex-wrap items-end gap-2">
        <label className="grid gap-1 text-sm">
          {m.pathLabel}
          <input
            className="h-9 min-w-64 rounded-md border border-border bg-background px-2 font-mono text-sm"
            value={path}
            disabled={pending !== null}
            onChange={(event) => setPath(event.target.value)}
            placeholder="/Users/you/projects"
          />
        </label>
        <Button
          variant="outline"
          className="h-auto min-h-9"
          disabled={
            pending !== null || trimmed === "" || !trimmed.startsWith("/")
          }
          onClick={() =>
            void mutate({ action: "add", path: trimmed }, "Registered", trimmed)
          }
        >
          {m.add}
        </Button>
      </div>
      <section aria-label={m.activity} className="grid gap-2 text-sm">
        <Button
          variant="outline"
          className="w-fit"
          disabled={activityLoading}
          onClick={() => void readActivity()}
        >
          {m.readActivity}
        </Button>
        {activityFailed && <p role="status">{m.activityFailed}</p>}
        {activity?.length === 0 && <p>{m.activityEmpty}</p>}
        {activity && activity.length > 0 && (
          <ul aria-label={m.activity} className="grid gap-2">
            {activity.map((entry) => (
              <li
                key={JSON.stringify(entry)}
                className="rounded-md border border-border p-2"
              >
                <p>{entry.masked_path}</p>
                <p>
                  {entry.catalogue_class === "dependency_dir"
                    ? "Dependency directory"
                    : "Build output"}
                </p>
                <p>{entry.last_activity_evidence}</p>
                {entry.protection_reason && <p>{entry.protection_reason}</p>}
                {entry.reclaimed_bytes !== undefined && (
                  <p>Reclaimed {entry.reclaimed_bytes} bytes</p>
                )}
                {entry.reclaimed_bytes === undefined &&
                  entry.estimated_bytes !== undefined && (
                    <p>Estimated {entry.estimated_bytes} bytes</p>
                  )}
              </li>
            ))}
          </ul>
        )}
      </section>
    </section>
  );
}
