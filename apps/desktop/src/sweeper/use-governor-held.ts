// Switch-catalogue Lane C (SRS 7.3 L624 "global governor OFF가 우선"): whether
// the committed Agent Resource Control master switch is OFF, read through
// the registered governor_get_switch command each time the Sweeper view
// opens. Only a committed OFF holds cleanup; loading, ON and a failed read
// show nothing, so no held state is ever guessed.
import { useEffect, useState } from "react";
import { desktopClient } from "@/bridge/client";
import type { DesktopClient } from "@/bridge/types";

export type GovernorReader = Pick<DesktopClient, "governorGetSwitch">;

export function useGovernorHeld(
  client: GovernorReader = desktopClient,
  open: boolean,
): boolean {
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (!open) return;
    let current = true;
    client.governorGetSwitch({ key: "governor.enabled" }).then(
      (reply) => {
        if (current) setHeld(reply.data.switch.enabled === false);
      },
      () => {
        if (current) setHeld(false);
      },
    );
    return () => {
      current = false;
    };
  }, [client, open]);
  return held;
}
