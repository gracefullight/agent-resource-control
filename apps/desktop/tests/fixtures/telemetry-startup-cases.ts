import { expect, test } from "bun:test";
import type { SweepInvoke } from "@/bridge/sweep-client";
import { FIRST_RUN_STORAGE_KEY } from "@/sweeper/first-run-acknowledgement";
import {
  act,
  cleanup,
  createElement,
  FakeClock,
  FakeVisibility,
  fireEvent,
  NativeFixture,
  render,
  settle,
  T,
  within,
} from "./desktop-test-harness";

const { createSweepClient } = await import("@/bridge/sweep-client");
const { DesktopApplication } = await import("@/desktop-application");

const PANEL = "Share Anonymous Usage Statistics";
const COLLECTED = [
  "App and daemon version",
  "OS type and architecture",
  "Switch states",
  "Sweep counts and reclaimed size (ranges)",
  "Command classification counts",
  "Error codes",
  "A random install ID that resets when you reinstall",
];

type SetRequest = {
  key: string;
  enabled: boolean;
  expected_revision: number;
  mutation_id: string;
};

// One daemon-side switch shared by every "launch" of a case.
function daemonSwitch(failSet: boolean) {
  const calls: { command: string; args: unknown }[] = [];
  let enabled = true;
  let revision = 0;
  let updatedAt: number | undefined;
  const invoke: SweepInvoke = async (command, args) => {
    calls.push({ command, args });
    const at = T + calls.length;
    // A written switch (revision > 0) always carries updated_at_ms; only the
    // never-written default omits it, as the daemon does.
    if (command === "sweep_switch_get")
      return {
        data: {
          switch: {
            key: "telemetry.enabled",
            enabled,
            revision,
            ...(updatedAt === undefined ? {} : { updated_at_ms: updatedAt }),
          },
        },
        received_at_ms: at,
      };
    if (command === "sweep_switch_set" && args && "request" in args) {
      if (failSet) throw { code: "rejected", retryable: false };
      const request = args.request as SetRequest;
      const changed = request.enabled !== enabled;
      enabled = request.enabled;
      if (changed) {
        revision += 1;
        updatedAt = at;
      }
      return {
        data: {
          status: "COMMITTED",
          mutation_id: request.mutation_id,
          switch: {
            key: "telemetry.enabled",
            enabled,
            revision,
            updated_at_ms: at,
          },
          changed,
          replayed: false,
        },
        received_at_ms: at,
      };
    }
    throw { code: "unsupported", retryable: false };
  };
  return {
    calls,
    invoke,
    sets: () => calls.filter((call) => call.command === "sweep_switch_set"),
    failSet: (value: boolean) => {
      failSet = value;
    },
  };
}

function memoryStorage() {
  const values = new Map<string, string>();
  return {
    values,
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => void values.set(key, value),
  };
}

function launch(
  daemon: ReturnType<typeof daemonSwitch>,
  storage: ReturnType<typeof memoryStorage>,
) {
  return render(
    createElement(DesktopApplication, {
      client: new NativeFixture().client,
      sweep: createSweepClient(daemon.invoke),
      clock: new FakeClock(),
      visibility: new FakeVisibility(),
      firstRunStorage: storage,
      locale: "en-US",
      timeZone: "UTC",
    }),
  );
}

async function withFetchTrap(run: (fetched: () => number) => Promise<void>) {
  const realFetch = globalThis.fetch;
  let fetched = 0;
  globalThis.fetch = (() => {
    fetched++;
    throw new Error("the WebView never sends");
  }) as unknown as typeof fetch;
  try {
    await run(() => fetched);
  } finally {
    globalThis.fetch = realFetch;
  }
}

export function registerTelemetryStartupCases() {
  test("first launch presents the usage-statistics panel before navigation, OFF commits once through sweep_switch_set, and relaunch skips it", async () => {
    await withFetchTrap(async (fetched) => {
      const daemon = daemonSwitch(false);
      const storage = memoryStorage();
      const first = launch(daemon, storage);
      await settle();

      // Before any navigation: Dashboard is still the current destination.
      expect(
        first
          .getByRole("button", { name: "Dashboard" })
          .getAttribute("aria-current"),
      ).toBe("page");
      const panel = within(first.getByRole("region", { name: PANEL }));
      expect(
        within(panel.getByRole("list", { name: "Collected" }))
          .getAllByRole("listitem")
          .map((item) => item.textContent),
      ).toEqual(COLLECTED);
      const scope = within(
        panel.getByRole("list", { name: "Automatic cleanup" }),
      )
        .getAllByRole("listitem")
        .map((item) => item.textContent ?? "");
      expect(scope).toHaveLength(6);
      expect(scope[0]).toContain(
        "Build outputs in registered project folders after 30 days",
      );
      expect(scope[1]).toContain(
        "Dependency folders after 90 days, only when switched on",
      );
      expect(scope[2]).toContain(
        "Docker images and stopped containers after 30 days",
      );
      expect(scope[3]).toContain("anonymous Docker volumes after 90 days");
      expect(scope[3]).toContain("named volumes stay off");
      expect(scope[4]).toContain("Agent chat histories stored on this Mac");
      expect(scope[5]).toContain("Rebuildable caches");
      expect(scope[5]).toContain("shared dependency caches stay off");
      // No internal threshold is shown (DEC-020) and nothing offers Undo.
      expect(scope[4]).not.toMatch(/\d/);
      expect(scope[5]).not.toMatch(/\d/);
      for (const line of scope) expect(line).not.toMatch(/\bundo\b|restore/i);
      expect(panel.getByText("Permanent removal, no Trash.")).toBeTruthy();
      const keep = panel.getByRole("button", { name: "Keep sharing" });
      const off = panel.getByRole("button", { name: "Turn off sharing" });
      expect(off.className).toBe(keep.className);
      expect(off.hasAttribute("disabled")).toBe(false);
      expect(daemon.sets()).toHaveLength(0);

      await act(async () => {
        off.click();
      });
      await settle();
      expect(daemon.sets()).toHaveLength(1);
      const sent = daemon.sets()[0]?.args as { request: SetRequest };
      expect(sent.request.key).toBe("telemetry.enabled");
      expect(sent.request.enabled).toBe(false);
      expect(sent.request.expected_revision).toBe(0);
      expect(sent.request.mutation_id).toMatch(/^0-[0-9a-f]{32}$/);
      expect(storage.values.get(FIRST_RUN_STORAGE_KEY)).toBe("acknowledged");
      expect(first.queryByRole("region", { name: PANEL })).toBeNull();
      first.unmount();
      cleanup();

      // Relaunch with the same storage: not presented at startup.
      const second = launch(daemon, storage);
      await settle();
      expect(second.queryByRole("region", { name: PANEL })).toBeNull();
      expect(daemon.sets()).toHaveLength(1);

      // The privacy control stays in Sweeper & Privacy.
      fireEvent.click(
        second.getByRole("button", { name: "Sweeper & Privacy" }),
      );
      await settle();
      const settings = within(second.getByRole("region", { name: PANEL }));
      expect(settings.getByRole("status").textContent).toBe(
        "Anonymous usage statistics are off. Unsent events were discarded.",
      );
      expect(
        settings
          .getByRole("button", { name: "Turn off sharing" })
          .getAttribute("aria-pressed"),
      ).toBe("true");
      expect(
        settings.getByRole("button", { name: "Keep sharing" }),
      ).toBeTruthy();
      expect(fetched()).toBe(0);
    });
  });

  test("a failed switch command is shown, not remembered, and the panel returns on relaunch", async () => {
    await withFetchTrap(async (fetched) => {
      const daemon = daemonSwitch(true);
      const storage = memoryStorage();
      const first = launch(daemon, storage);
      await settle();
      const panel = within(first.getByRole("region", { name: PANEL }));
      await act(async () => {
        panel.getByRole("button", { name: "Turn off sharing" }).click();
      });
      await settle();
      expect(daemon.sets()).toHaveLength(1);
      expect(panel.getByRole("status").textContent).toBe(
        "The setting was not changed. Try again.",
      );
      expect(storage.values.size).toBe(0);
      first.unmount();
      cleanup();

      daemon.failSet(false);
      const second = launch(daemon, storage);
      await settle();
      expect(second.getByRole("region", { name: PANEL })).toBeTruthy();
      expect(storage.values.size).toBe(0);
      expect(fetched()).toBe(0);
    });
  });
}
