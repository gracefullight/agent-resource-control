// Phase 4 Lane C (MTR-013, SRS 10.9 L1127): the selected job's recorded
// decision as one plain sentence, followed by a disclosure with its
// measured evidence (learned estimate and P95, window before and after
// with its reason, confidence and sample count, fallback_reason and memory
// pressure, and for an expected-time backfill its two times). Each value is
// labelled Learned, Default or Unknown; a missing
// value is Unknown, never 0. Learned and fallback decisions always have a
// sentence of their own, never "Unknown".
import type { HistoryEntry } from "@/bridge/learning.types";
import type { LearnedEvidence, LearningReason } from "@/bridge/policy.types";
import {
  explanationMessages as m,
  negotiatedReasonMessages,
  pressureMessages,
} from "@/dashboard/decision-explanation-messages";
import {
  decisionReasonMessages,
  fallbackReasonMessages,
  learningReasonMessages,
} from "@/dashboard/policy-messages";
import type { DecisionHistorySection } from "@/dashboard/use-decision-history";
import { message } from "@/desktop-messages";
import { intlLocale } from "@/locale/active-locale";
import { formatReclaimedBytes } from "@/sweeper/format-reclaimed-bytes";

const isLearningReason = (reason: string): reason is LearningReason =>
  Object.hasOwn(learningReasonMessages, reason);
// The static safe policy decided; anything learned is shown as Default.
const STATIC_REASONS: readonly string[] = ["fallback_l0", "learning_disabled"];

function learnedSuffix(evidence?: LearnedEvidence): string {
  if (!evidence || evidence.sample_count < 1) return "";
  return ` (${
    evidence.sample_count === 1
      ? m.learnedSuffixOne
      : message(m.learnedSuffix, { count: evidence.sample_count })
  })`;
}

export function decisionSentence(entry: HistoryEntry): string {
  const evidence = entry.evidence;
  if (entry.reason === "fallback_l0") {
    const cause = evidence?.fallback_reason
      ? fallbackReasonMessages[evidence.fallback_reason]
      : evidence?.pressure
        ? message(m.pressureCause, {
            pressure: pressureMessages[evidence.pressure],
          })
        : null;
    return cause ? `${m.safeDefaults}: ${cause}` : m.safeDefaults;
  }
  if (isLearningReason(entry.reason)) {
    const before = evidence?.window_before;
    const after = evidence?.window_after;
    const summary =
      entry.reason === "window_shrunk" &&
      before != null &&
      after != null &&
      after < before
        ? message(m.windowShrunk, { before, after })
        : learningReasonMessages[entry.reason];
    return `${summary}${entry.reason === "learning_disabled" ? "" : learnedSuffix(evidence)}`;
  }
  const known =
    (decisionReasonMessages as Readonly<Record<string, string>>)[
      entry.reason
    ] ?? negotiatedReasonMessages[entry.reason];
  const suffix =
    evidence?.fallback_reason && entry.kind === "wait"
      ? ""
      : learnedSuffix(evidence);
  return `${known ?? `${m.recorded}: ${entry.reason.replaceAll("_", " ")}`}${suffix}`;
}

type Source = "learned" | "default";
function sourced(value: string | null, source: Source): string {
  if (value === null) return m.unknown;
  return `${value} · ${source === "learned" ? m.learned : m.default}`;
}
const bytes = (v: number | null = null) =>
  v === null ? null : formatReclaimedBytes(v);
const count = (v: number | null = null) => (v === null ? null : String(v));
function change(before: string | null, after: string | null): string | null {
  if (before === null && after === null) return null;
  return `${before ?? m.unknown} → ${after ?? m.unknown}`;
}

function executionWindowReason(
  reason: string,
  evidence?: LearnedEvidence,
): string {
  if (!evidence) return m.unknown;
  if (evidence.fallback_reason) {
    return message(m.windowFallback, {
      cause: fallbackReasonMessages[evidence.fallback_reason],
    });
  }
  if (reason === "fallback_l0") return m.windowDefault;
  if (reason === "window_shrunk") return m.windowReduced;
  if (reason === "learning_disabled" || reason === "window_grown") {
    return learningReasonMessages[reason];
  }
  const { window_before: before, window_after: after } = evidence;
  if (before === null || after === null) return m.unknown;
  if (after < before) return m.windowReduced;
  if (after > before) return m.windowIncreased;
  return m.windowUnchanged;
}

function evidenceRows(entry: HistoryEntry): [string, string][] {
  const evidence = entry.evidence;
  const fallback = evidence?.fallback_reason;
  const source: Source = STATIC_REASONS.includes(entry.reason)
    ? "default"
    : "learned";
  return [
    [
      m.memoryEstimate,
      sourced(bytes(evidence?.estimate_memory_bytes), "learned"),
    ],
    [m.memoryP95, sourced(bytes(evidence?.p95_memory_bytes), "learned")],
    [m.cpuEstimate, sourced(count(evidence?.estimate_cpu_millis), "learned")],
    [
      m.memoryReservation,
      sourced(
        change(
          bytes(evidence?.reservation_memory_before_bytes),
          bytes(evidence?.reservation_memory_after_bytes),
        ),
        source,
      ),
    ],
    [
      m.cpuReservation,
      sourced(
        change(
          count(evidence?.reservation_cpu_before_millis),
          count(evidence?.reservation_cpu_after_millis),
        ),
        source,
      ),
    ],
    [
      m.window,
      sourced(
        change(count(evidence?.window_before), count(evidence?.window_after)),
        fallback ? "default" : source,
      ),
    ],
    [m.windowReason, executionWindowReason(entry.reason, evidence)],
    [
      m.confidence,
      evidence && evidence.sample_count > 0
        ? sourced(
            `${(evidence.confidence_permille / 10).toFixed(1)}%`,
            "learned",
          )
        : m.unknown,
    ],
    [m.samples, count(evidence?.sample_count) ?? m.unknown],
    [
      m.fallback,
      fallback
        ? fallbackReasonMessages[fallback]
        : evidence && entry.reason !== "fallback_l0"
          ? m.none
          : m.unknown,
    ],
    [
      m.pressure,
      evidence?.pressure ? pressureMessages[evidence.pressure] : m.unknown,
    ],
    [m.policyVersion, evidence?.policy_version ?? m.unknown],
    ...expectedTimeRows(evidence),
  ];
}

// TRF-022: the short job's expected completion and the waiting job's
// earliest start, in local time, and whether the duration was learned (P95)
// or the default class estimate. Shown only when the decision recorded them.
function expectedTimeRows(evidence?: LearnedEvidence): [string, string][] {
  const completion = evidence?.expected_completion_at_ms;
  const start = evidence?.waiting_start_at_ms;
  if (completion === undefined || start === undefined) return [];
  const source: Source =
    evidence?.estimate_basis === "learned" ? "learned" : "default";
  const time = (ms: number) => new Date(ms).toLocaleString(intlLocale());
  return [
    [m.expectedCompletion, sourced(time(completion), source)],
    [m.waitingStart, time(start)],
    [m.estimateBasis, source === "learned" ? m.learned : m.default],
  ];
}

export function DecisionExplanation({
  section,
  variant,
}: {
  section: DecisionHistorySection;
  variant: "memory" | "traffic";
}) {
  const entry = section.value?.decisions.at(-1);
  if (!entry) return null;
  return (
    <div className="space-y-1" data-explanation={variant}>
      <p className="font-medium">{decisionSentence(entry)}</p>
      {section.failed && (
        <p className="text-xs text-muted-foreground">{m.unavailable}</p>
      )}
      <details>
        <summary className="cursor-pointer rounded-sm text-xs focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
          {m.details}
        </summary>
        {!entry.evidence && <p className="mt-2 text-xs">{m.noEvidence}</p>}
        <dl className="mt-2 space-y-1 break-words text-xs">
          {evidenceRows(entry).map(([label, value]) => (
            <div key={label}>
              <dt className="text-muted-foreground">{label}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
      </details>
    </div>
  );
}
