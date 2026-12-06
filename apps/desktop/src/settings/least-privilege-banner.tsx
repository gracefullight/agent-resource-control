// Phase 5 Lane A (R-019, SRS L3400; DEC-023): the least-privilege warning.
// The desktop shows what `arcctl setup status` reports, from the daemon's
// setup.status read on the registered setup_status bridge command: a
// role=status banner (never a modal, never a control) naming why ARC is
// reduced, each reduced capability and the one recovery command. Nothing is
// shown in full or not-installed mode, or when the read fails.
import { useEffect, useId, useState } from "react";
import type { SetupStatus } from "@/bridge/install-release.generated";
import {
  type InstallReleaseClient,
  installReleaseClient,
} from "@/bridge/install-release-client";
import { leastPrivilegeMessages as m } from "@/settings/least-privilege-messages";

export function LeastPrivilegeBanner({
  status,
}: {
  status: SetupStatus | null;
}) {
  const id = useId();
  if (status?.mode !== "least_privilege" || status.reason === null) return null;
  return (
    <section
      role="status"
      aria-live="polite"
      aria-labelledby={`${id}-title`}
      className="grid gap-2 rounded-xl border border-border bg-background p-5"
    >
      <h3 id={`${id}-title`} className="font-semibold">
        {m.title}
      </h3>
      <p className="text-sm">{m.reasons[status.reason]}</p>
      <ul aria-label={m.reducedLabel} className="list-disc pl-5 text-sm">
        {status.reduced.map((capability) => (
          <li key={capability}>{m.reduced[capability]}</li>
        ))}
      </ul>
      {status.recovery_command && (
        <p className="text-sm">
          {m.recovery} <code>{status.recovery_command}</code>
        </p>
      )}
    </section>
  );
}

// Read setup.status once each time the view opens; a failed read shows no
// banner rather than a guessed mode.
export function useSetupStatus(
  client: Pick<InstallReleaseClient, "setupStatus">,
  open: boolean,
): SetupStatus | null {
  const [status, setStatus] = useState<SetupStatus | null>(null);
  useEffect(() => {
    if (!open) return;
    let live = true;
    client.setupStatus().then(
      (reply) => {
        if (live) setStatus(reply.data);
      },
      () => {
        if (live) setStatus(null);
      },
    );
    return () => {
      live = false;
    };
  }, [client, open]);
  return status;
}

export function LeastPrivilegeNotice({
  client = installReleaseClient,
  open,
}: {
  client?: Pick<InstallReleaseClient, "setupStatus"> | undefined;
  open: boolean;
}) {
  return <LeastPrivilegeBanner status={useSetupStatus(client, open)} />;
}
