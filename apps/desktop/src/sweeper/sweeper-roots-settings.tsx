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
import { message } from "@/desktop-messages";
import { formatReclaimedBytes } from "@/sweeper/format-reclaimed-bytes";
import { sweeperRootsMessages } from "@/sweeper/sweeper-roots-messages";

const m = sweeperRootsMessages;
type MutationVerb = "Registered" | "Paused" | "Resumed" | "Removed";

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
      return message(m.refusedWithCode, { code: error.code });
  }
}

const time = (at: number | undefined, format: TimeFormat) =>
  at === undefined ? m.notYet : readableTime(at, format);

function rootFigures(root: RootEntry): string {
  const protectedCount = root.protected_count ?? 0;
  return [
    message(m.figureCandidates, { count: root.candidate_count ?? 0 }),
    root.top_protection_reason
      ? message(m.figureProtectedWithReason, {
          count: protectedCount,
          reason: root.top_protection_reason,
        })
      : message(m.figureProtected, { count: protectedCount }),
    message(m.figureReclaimed, {
      size: formatReclaimedBytes(root.reclaimed_bytes ?? 0),
    }),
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

  async function mutate(
    request: RootsRequest,
    verb: MutationVerb,
    subject: string,
  ) {
    setPending(verb);
    setError(null);
    setStatus("");
    setStale(false);
    try {
      const reply = await sweep.roots(request);
      if (!mounted.current) return;
      setResult(reply);
      setStatus(
        message(reply.data.changed ? m[`status${verb}`] : m.statusNoChange, {
          subject,
        }),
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
                  {message(m.rootLine, {
                    state: root.state === "active" ? m.active : m.paused,
                    last: time(root.last_scan_at_ms, format),
                    next: time(root.next_scan_at_ms, format),
                  })}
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
            {message(m.noticeHeading, { path: trimmed })}
          </p>
          <ul className="list-disc pl-5">
            <li>{m.noticeBuild}</li>
            <li>
              {message(m.noticeDepsLine, {
                deps: m.noticeDeps,
                state:
                  dependencyDirs === null
                    ? m.depsUnknown
                    : dependencyDirs
                      ? m.depsOn
                      : m.depsOff,
              })}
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
            className="h-9 min-w-64 rounded-md border border-input bg-background px-2 font-mono text-sm placeholder:text-muted-foreground"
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
                    ? m.classDependency
                    : m.classBuild}
                </p>
                <p>{entry.last_activity_evidence}</p>
                {entry.protection_reason && <p>{entry.protection_reason}</p>}
                {entry.reclaimed_bytes !== undefined && (
                  <p>
                    {message(m.activityReclaimed, {
                      bytes: entry.reclaimed_bytes,
                    })}
                  </p>
                )}
                {entry.reclaimed_bytes === undefined &&
                  entry.estimated_bytes !== undefined && (
                    <p>
                      {message(m.activityEstimated, {
                        bytes: entry.estimated_bytes,
                      })}
                    </p>
                  )}
              </li>
            ))}
          </ul>
        )}
      </section>
    </section>
  );
}
