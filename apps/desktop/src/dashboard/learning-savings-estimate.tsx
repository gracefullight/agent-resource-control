// Phase 4 learning and foreground, Lane C (MTR-016 item 1): the savings
// estimate derived from the learned model, in its own subsection beside the
// measured Savings panel, never under its "Performance:" line. It is always
// labelled Estimated, states "Not a measured saving" and shows its basis
// (learned samples, confidence, policy version, inputs). Without a basis it
// is "Unavailable (reason)", never 0.
import { useId } from "react";
import type {
  EstimatedValue,
  EstimateQuantity,
  SavingsEstimate,
} from "@/bridge/learning.types";
import {
  estimateQuantityMessages,
  estimateUnavailableMessages,
  learningEffectMessages as m,
} from "@/dashboard/learning-effect-messages";
import { message } from "@/desktop-messages";

const GIB = 2 ** 30;

export function formatEstimateQuantity(
  quantity: EstimateQuantity,
  value: number | null,
): string {
  if (value === null) return m.estimateValueUnknown;
  switch (quantity) {
    case "reserved_memory_bytes":
      return `${(value / GIB).toFixed(2)} GiB`;
    case "reserved_cpu_millis":
      return message(m.estimateCores, { value: (value / 1000).toFixed(2) });
    case "queue_wait_ms":
      return `${value.toFixed(0)} ms`;
  }
}

function EstimateValueLine({ value }: { value: EstimatedValue }) {
  return (
    <li>
      {message(m.estimateValue, {
        quantity: estimateQuantityMessages[value.quantity],
        staticL0: formatEstimateQuantity(value.quantity, value.static_l0),
        learned: formatEstimateQuantity(value.quantity, value.learned),
      })}
    </li>
  );
}

export function LearningSavingsEstimate({
  estimate,
}: {
  estimate: SavingsEstimate;
}) {
  const titleId = useId();
  const reason = estimate.unavailable_reason;
  const inputs = estimate.inputs;
  return (
    <section
      aria-labelledby={titleId}
      data-estimate={estimate.label}
      className="mt-4 space-y-1 text-sm"
    >
      <h4 id={titleId} className="font-medium">
        {m.estimateHeading}
      </h4>
      <p>{m.notMeasured}</p>
      {reason !== null ? (
        <p>
          {message(m.estimateUnavailable, {
            reason:
              estimateUnavailableMessages[reason] ??
              reason.replaceAll("_", " "),
          })}
        </p>
      ) : (
        <ul className="space-y-1">
          {estimate.values.map((value) => (
            <EstimateValueLine key={value.quantity} value={value} />
          ))}
        </ul>
      )}
      <ul className="space-y-1 text-xs text-muted-foreground">
        <li>{message(m.basisSamples, { count: estimate.sample_count })}</li>
        <li>
          {message(m.basisConfidence, {
            percent: (estimate.confidence_permille / 10).toFixed(1),
          })}
        </li>
        <li>
          {estimate.policy_version === null
            ? m.basisVersionNone
            : message(m.basisVersion, { version: estimate.policy_version })}
        </li>
        <li>
          {message(m.basisInputs, {
            decisions: inputs.recorded_decisions,
            signatures: inputs.learned_signatures,
            policy: inputs.static_policy,
          })}
        </li>
        {inputs.window_start_ms !== null && inputs.window_end_ms !== null && (
          <li>
            {message(m.basisWindow, {
              start: inputs.window_start_ms,
              end: inputs.window_end_ms,
            })}
          </li>
        )}
      </ul>
    </section>
  );
}
