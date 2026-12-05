import type { ReactNode } from "react";
import type { PolicyObservation } from "@/bridge/policy.types";
import { governorMessages } from "@/dashboard/governor-messages";
import type { GovernorSection } from "@/dashboard/governor-switch-state";
import { jobPolicyMessages as jm } from "@/dashboard/job-policy-messages";
import {
  decisionReasonMessages,
  policyMessages as m,
  policyReasonMessages,
} from "@/dashboard/policy-messages";
import type { PolicySection } from "@/dashboard/policy-read-state";
import { desktopErrorMessages, message } from "@/desktop-messages";

export function policyAnnouncement(
  section: PolicySection,
  terminal = false,
  governor?: GovernorSection,
): string {
  if (
    governor?.value?.data.enabled === false &&
    !governor.stale &&
    !governor.error
  )
    return governorMessages.pausedHelp;
  if (governor && (!governor.value || governor.stale || governor.error))
    return m.unknown;
  if (section.error?.code === "unsupported") return m.unsupported;
  if (section.error)
    return `${section.value ? m.retained : m.unknown} ${desktopErrorMessages[section.error.code]}`;
  const effective = section.value?.data,
    decision = section.job?.data.last_decision;
  if (!effective) return m.unknown;
  if (section.stale) return m.stale;
  if (
    !terminal &&
    decision?.reason === "memory_pressure" &&
    effective.mode === "memory_hold"
  )
    return m.waiting;
  return `${effective.mode === "memory_hold" ? m.held : m.l0} · ${policyReasonMessages[effective.reason]}`;
}
function ObservationDetails({
  observation,
  age,
  retained = false,
}: {
  observation: PolicyObservation;
  age: number | null;
  retained?: boolean;
}) {
  return (
    <dl className="space-y-1 break-all text-xs">
      <div>
        <dt>{retained ? jm.retainedAvailability : jm.availability}</dt>
        <dd>{observation.availability}</dd>
      </div>
      <div>
        <dt>{retained ? jm.retainedPressure : jm.pressure}</dt>
        <dd>{observation.pressure ?? jm.unknown}</dd>
      </div>
      <div>
        <dt>{jm.observationAge}</dt>
        <dd>{age ?? jm.unknown}</dd>
      </div>
      <div>
        <dt>{jm.freshnessLimit}</dt>
        <dd>{observation.stale_after_ms ?? jm.unknown}</dd>
      </div>
      <div>
        <dt>{jm.observedMonotonic}</dt>
        <dd>{observation.observed_monotonic_ms ?? jm.unknown}</dd>
      </div>
      <div>
        <dt>{jm.observedUnix}</dt>
        <dd>{observation.observed_at_ms ?? jm.unknown}</dd>
      </div>
      <div>
        <dt>{jm.samplerIdentity}</dt>
        <dd>
          {observation.sampler
            ? JSON.stringify(observation.sampler)
            : jm.unknown}
        </dd>
      </div>
      <div>
        <dt>{jm.sequence}</dt>
        <dd>{observation.sequence ?? jm.unknown}</dd>
      </div>
    </dl>
  );
}
export function JobPolicyPanel({
  section,
  terminal = false,
  governor,
  explanation,
}: {
  section: PolicySection;
  terminal?: boolean;
  governor?: GovernorSection;
  // MTR-013: the recorded decision sentence and its evidence, shown first.
  explanation?: ReactNode;
}) {
  const effective = section.value?.data,
    result = section.job?.data,
    decision = result?.last_decision;
  const paused =
    governor?.value?.data.enabled === false &&
    !governor.stale &&
    !governor.error;
  const confirmedHold =
    (!governor || (!!governor.value && !governor.stale && !governor.error)) &&
    !paused &&
    !terminal &&
    !section.error &&
    !section.stale &&
    effective?.mode === "memory_hold" &&
    decision?.reason === "memory_pressure";
  const retained =
    section.stale ||
    !!section.error ||
    paused ||
    (!!governor && (!governor.value || governor.stale || !!governor.error));
  return (
    <section aria-label={m.heading} className="mt-4 space-y-2 text-sm">
      <h3 className="font-semibold">{m.heading}</h3>
      {explanation}
      <p>{policyAnnouncement(section, terminal, governor)}</p>
      {confirmedHold && <p>{m.recovery}</p>}
      {decision?.reason === "memory_pressure" && !confirmedHold && (
        <p>{m.historicalHold}</p>
      )}
      {result && !decision && (
        <p>
          {message(jm.jobDecision, {
            availability: jm.decisionAvailability[result.decision_availability],
          })}
        </p>
      )}
      {decision && decision.reason !== "memory_pressure" && (
        <p>
          {message(jm.lastRecordedDecision, {
            reason: decisionReasonMessages[decision.reason],
          })}
        </p>
      )}
      {effective && (
        <>
          <p className="break-all text-xs text-muted-foreground">
            {message(retained ? jm.lastReceivedPolicy : jm.effectivePolicy, {
              version: effective.policy_version,
              profile: effective.profile,
            })}
          </p>
          <details>
            <summary className="cursor-pointer rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
              {m.details}
            </summary>
            <p>
              {message(retained ? jm.lastReceivedMode : jm.effectiveMode, {
                mode: effective.mode,
              })}
            </p>
            <p>
              {retained
                ? message(jm.lastReceivedReason, { reason: effective.reason })
                : message(jm.effectiveReason, {
                    reason: policyReasonMessages[effective.reason],
                  })}
            </p>
            <ObservationDetails
              observation={effective.observation}
              age={section.ageMs}
              retained={retained}
            />
            {decision && (
              <div className="mt-3">
                <p>
                  {message(jm.recordedDecision, {
                    version: decision.policy_version,
                    ms: decision.decided_at_ms,
                  })}
                </p>
                <ObservationDetails
                  observation={decision.observation}
                  age={decision.observation.age_ms}
                />
              </div>
            )}
          </details>
        </>
      )}
    </section>
  );
}
