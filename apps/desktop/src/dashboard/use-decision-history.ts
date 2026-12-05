// Phase 4 Lane C (MTR-013): the selected job's recorded decisions through
// the registered traffic_decision_history command. Read when the job, or
// the Dashboard's refresh of its Traffic or policy read, changes and only
// while the Dashboard is active; a late reply for another job is dropped.
import { useEffect, useState } from "react";
import type { BridgeReadQueue } from "@/bridge/bridge-read-queue";
import type { DecisionHistory } from "@/bridge/learning.types";
import type { LearningClient } from "@/bridge/learning-client";

export interface DecisionHistorySection {
  jobId: string | null;
  value: DecisionHistory | null;
  failed: boolean;
}

export function useDecisionHistory(
  learning: LearningClient,
  jobId: string | null,
  refreshKey: number | null,
  active: boolean,
  reads: BridgeReadQueue,
): DecisionHistorySection {
  const [section, setSection] = useState<DecisionHistorySection>({
    jobId: null,
    value: null,
    failed: false,
  });
  useEffect(() => {
    if (!active || !jobId) return;
    let current = true;
    // `refreshKey` only re-runs this read after a newer Dashboard refresh.
    void refreshKey;
    void reads
      .retry(
        () => learning.decisionHistory(jobId),
        () => current,
      )
      .then(
        (reply) => {
          if (current && reply)
            setSection({ jobId, value: reply.data, failed: false });
        },
        () => {
          if (!current) return;
          setSection((previous) =>
            previous.jobId === jobId
              ? { ...previous, failed: true }
              : { jobId, value: null, failed: true },
          );
        },
      );
    return () => {
      current = false;
    };
  }, [learning, jobId, refreshKey, active, reads]);
  return section.jobId === jobId
    ? section
    : { jobId, value: null, failed: false };
}
