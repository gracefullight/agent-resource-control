import { normalizeDesktopError } from "@/bridge/client";
import type { DesktopClient, DesktopError, JobId } from "@/bridge/types";
import {
  type DashboardSnapshot,
  failedDetail,
  invalidReply,
  loadingDetail,
  missingDetail,
  readyDetail,
} from "@/dashboard/desktop-refresh-state";
import { consistentDetail } from "@/dashboard/job-detail-consistency";

interface DetailReadContext {
  client: DesktopClient;
  jobId: JobId;
  current: () => boolean;
  snapshot: () => DashboardSnapshot;
  publish: (patch: Partial<DashboardSnapshot>) => void;
  recordReceipt: () => void;
  expire: () => void;
  onFailure: (failure: DesktopError) => void;
}

// The controller retains ownership of generations and timers; this reads only
// the selected detail and discards a reply once its selection is retired.
export async function readSelectedJobDetail({
  client,
  jobId,
  current,
  snapshot,
  publish,
  recordReceipt,
  expire,
  onFailure,
}: DetailReadContext): Promise<void> {
  const summaryUpdated = snapshot().recent.value?.data.jobs.find(
    (job) => job.job_id === jobId,
  )?.updated_at_ms;
  publish({ detail: loadingDetail(snapshot().detail, summaryUpdated) });
  try {
    const reply = await client.jobById(jobId);
    if (!current()) return;
    if (reply.data.kind === "not_found") {
      publish({
        detail: missingDetail(snapshot().detail, reply.received_at_ms),
      });
      return;
    }
    const job = reply.data.job;
    const previous = snapshot().detail.value?.data;
    if (job.job_id !== jobId || (previous && !consistentDetail(previous, job)))
      throw invalidReply();
    // A valid receipt can still lag the latest accepted summary for this ID.
    const latestSummary = snapshot().recent.value?.data.jobs.find(
      (summary) => summary.job_id === jobId,
    );
    recordReceipt();
    publish({
      detail: readyDetail(
        job,
        reply.received_at_ms,
        latestSummary?.updated_at_ms,
      ),
    });
    expire();
  } catch (error) {
    // A failed reply from a retired selection must not replace current detail.
    if (!current()) return;
    const failure = normalizeDesktopError(error);
    onFailure(failure);
    publish({ detail: failedDetail(snapshot().detail, failure) });
  }
}
