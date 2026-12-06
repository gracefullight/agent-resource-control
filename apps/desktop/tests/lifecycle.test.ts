import { afterEach, describe, expect, test } from "bun:test";
import type { SweepInvoke } from "@/bridge/sweep-client";
import { desktopVisibility } from "@/shell/desktop-visibility";
import {
  A,
  act,
  advance,
  cleanup,
  createElement,
  deferred,
  golden,
  mountDesktop,
  NativeFixture,
  render,
  settle,
  T,
  within,
} from "./fixtures/desktop-test-harness";
import { meterFixture, meterReply, nextMeter } from "./fixtures/meter-fixture";
import { registerPolicyLifecycleCases } from "./fixtures/policy-interaction-cases";
import { registerTelemetryStartupCases } from "./fixtures/telemetry-startup-cases";

// Loaded after the harness installs the shared DOM, like the application.
const { createSweepClient } = await import("@/bridge/sweep-client");
const { TelemetryFirstRunPanel } = await import(
  "@/sweeper/telemetry-first-run-panel"
);
const { SweeperSwitchesPanel } = await import(
  "@/sweeper/sweeper-switches-panel"
);
const { LeastPrivilegeNotice } = await import(
  "@/settings/least-privilege-banner"
);
const { initializeLocale } = await import("@/locale/active-locale");

afterEach(cleanup);

describe("production desktop component lifecycle", () => {
  registerPolicyLifecycleCases();
  test("hidden pending Meter replies retire before one serialized reopen cycle and new accounting window", async () => {
    const native = new NativeFixture(),
      first = meterFixture();
    native.meter = meterReply(first);
    const view = mountDesktop(native);
    await settle();
    const pending = deferred<unknown>();
    native.enqueue("meter_snapshot", () => pending.promise);
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    const main = view.getByRole("main"),
      calls = native.calls.length;
    await act(async () => {
      view.visibility.hide();
    });
    await advance(view.clock, 40_000);
    expect(native.calls).toHaveLength(calls);
    expect(view.clock.pending).toBe(0);
    const fresh = nextMeter(first);
    fresh.daemon_instance.start_token = "123457";
    fresh.sequence = 1;
    native.meter = meterReply(fresh);
    await act(async () => {
      view.visibility.show();
      view.visibility.show();
    });
    const metrics = within(
      view.getByRole("region", { name: "Resource availability" }),
    );
    expect(metrics.getByRole("status").textContent).toContain("Stale");
    expect(native.calls).toHaveLength(calls);
    const late = nextMeter(first);
    late.sequence = 999;
    await act(async () => {
      pending.resolve(meterReply(late));
    });
    await settle();
    expect(view.getByRole("main")).toBe(main);
    expect(native.count("meter_snapshot")).toBe(3);
    expect(metrics.getByRole("status").textContent).toContain(
      "Daemon restarted · new accounting window",
    );
    expect(metrics.getByRole("status").textContent).not.toContain("Stale");
    expect(native.maxInFlight).toBe(1);
  });

  test("desktop-only quit with a pending Meter read retires it and visibility never restarts inspection", async () => {
    const native = new NativeFixture(),
      pending = deferred<unknown>();
    native.enqueue("meter_snapshot", () => pending.promise);
    const view = mountDesktop(native);
    await settle();
    await view.user.click(
      view.getByRole("button", { name: "Quit Desktop (Daemon continues)" }),
    );
    const calls = native.calls.length;
    await act(async () => {
      pending.resolve(meterReply());
      view.visibility.show();
    });
    await settle();
    await advance(view.clock, 300_000);
    expect(native.calls).toHaveLength(calls);
    expect(native.count("quit_desktop")).toBe(1);
    expect(view.clock.pending).toBe(0);
    expect(view.container.textContent).not.toContain("25.0%");
  });
  test("Hide Dashboard retires late native replies and Open Dashboard resumes the same React window", async () => {
    const native = new NativeFixture();
    const pending = deferred<unknown>();
    native.enqueue("daemon_health", () => pending.promise);
    const view = mountDesktop(native);
    const main = view.getByRole("main");
    await view.user.click(view.getByRole("button", { name: "Hide Dashboard" }));
    expect(native.count("hide_dashboard")).toBe(1);
    expect(view.clock.pending).toBe(0);
    await act(async () => {
      pending.resolve(golden.health);
    });
    await settle();
    expect(native.count("recent_jobs")).toBe(0);
    expect(view.queryByText("Daemon connected")).toBeNull();
    await advance(view.clock, 60_000);
    expect(native.count("daemon_health")).toBe(1);
    await view.user.click(view.getByRole("button", { name: "Dashboard" }));
    await settle();
    expect(native.count("open_dashboard")).toBe(1);
    expect(view.getByRole("main")).toBe(main);
    expect(view.getByText("Daemon connected")).toBeDefined();
    expect(native.count("daemon_health")).toBe(2);
    expect(native.count("job_by_id")).toBe(1);
  });

  test("reopen arriving before a retired read settles queues one fresh cycle and never overlaps reads", async () => {
    const native = new NativeFixture();
    const pending = deferred<unknown>();
    native.enqueue("daemon_health", () => pending.promise);
    const view = mountDesktop(native);
    await settle(); // Governor read precedes the deliberately pending health read.
    await act(async () => {
      view.visibility.hide();
      view.visibility.show();
      view.visibility.show();
    });
    expect(native.count("daemon_health")).toBe(1);
    await act(async () => {
      pending.resolve(golden.health);
    });
    await settle();
    expect(native.count("daemon_health")).toBe(2);
    expect(native.count("recent_jobs")).toBe(1);
    expect(native.maxInFlight).toBe(1);
    expect(view.getByText("Daemon connected")).toBeDefined();
  });

  test("desktop-only quit requests quit_desktop, stops refreshes and never sends a daemon action", async () => {
    const view = mountDesktop();
    await settle();
    expect(
      view.getByText(/Closing this window hides ARC Desktop/),
    ).toBeDefined();
    const jobs = view.native.count("job_by_id");
    await view.user.click(
      view.getByRole("button", { name: "Quit Desktop (Daemon continues)" }),
    );
    await settle();
    const calls = view.native.calls.length;
    expect(view.native.count("quit_desktop")).toBe(1);
    expect(view.clock.pending).toBe(0);
    await act(async () => {
      view.visibility.show();
      view.visibility.show();
    });
    await advance(view.clock, 300_000);
    expect(view.native.calls).toHaveLength(calls);
    expect(view.native.count("job_by_id")).toBe(jobs);
    expect(
      view.native.calls.every((call) =>
        [
          "governor_get_switch",
          "daemon_health",
          "meter_snapshot",
          "meter_summary",
          "meter_vendor_resources",
          "meter_savings",
          "policy_current",
          "policy_job",
          "traffic_job_diagnostics",
          "recent_jobs",
          "job_by_id",
          "desktop_metadata",
          "quit_desktop",
        ].includes(call.command),
      ),
    ).toBe(true);
  });

  test("visibility hide/show retains selection and timestamped results, then refreshes once", async () => {
    const view = mountDesktop();
    await settle();
    const main = view.getByRole("main");
    await act(async () => {
      view.visibility.hide();
    });
    await advance(view.clock, 20_000);
    expect(view.native.count("daemon_health")).toBe(1);
    const pending = deferred<unknown>();
    view.native.enqueue("daemon_health", () => pending.promise);
    await act(async () => {
      view.visibility.show();
      view.visibility.show();
    });
    const selected = within(view.getByRole("region", { name: "Selected job" }));
    expect(selected.getByText(A)).toBeDefined();
    expect(selected.getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(
      selected.getByText("Stale · showing last recorded data", {
        selector: '[aria-labelledby="selected-heading"] > p',
      }),
    ).toBeDefined();
    expect(
      selected
        .getByLabelText("Exact time for Status received by desktop")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(T).toISOString());
    await act(async () => {
      pending.resolve(golden.health);
    });
    await settle();
    expect(view.getByRole("main")).toBe(main);
    expect(view.native.count("daemon_health")).toBe(2);
    expect(
      selected.queryByText("Stale · showing last recorded data"),
    ).toBeNull();
  });

  test("StrictMode leaves one subscription and unmount clears timers and ignores pending detail", async () => {
    const native = new NativeFixture();
    const pending = deferred<unknown>();
    native.enqueue("job_by_id", () => pending.promise);
    const view = mountDesktop(native, undefined, undefined, true);
    await settle();
    expect(view.visibility.count).toBe(1);
    expect(native.maxInFlight).toBe(1);
    view.unmount();
    expect(view.visibility.count).toBe(0);
    expect(view.clock.pending).toBe(0);
    const count = native.calls.length;
    await act(async () => {
      pending.resolve(golden.exit_zero);
    });
    await settle();
    await advance(view.clock, 60_000);
    expect(native.calls).toHaveLength(count);
    expect(view.container.innerHTML).toBe("");
  });

  test("a failed local hide/quit action is visible and resumes inspection without leaking diagnostics", async () => {
    const native = new NativeFixture();
    native.enqueue("hide_dashboard", () =>
      Promise.reject("SECRET action diagnostic"),
    );
    const view = mountDesktop(native);
    await settle();
    await view.user.click(view.getByRole("button", { name: "Hide Dashboard" }));
    await settle();
    expect(
      view.getByText("The desktop action could not be completed. Try again."),
    ).toBeDefined();
    expect(view.container.textContent).not.toContain("SECRET");
    expect(view.getByText("Daemon connected")).toBeDefined();
    expect(native.count("daemon_health")).toBe(2);
  });

  test("the real document visibility adapter subscribes and cleans up without another lifecycle command", () => {
    let shown = 0;
    let hidden = 0;
    const before = Object.getOwnPropertyDescriptor(document, "hidden");
    Object.defineProperty(document, "hidden", {
      configurable: true,
      value: false,
    });
    const dispose = desktopVisibility.subscribe(
      () => shown++,
      () => hidden++,
    );
    Object.defineProperty(document, "hidden", {
      configurable: true,
      value: true,
    });
    document.dispatchEvent(new Event("visibilitychange"));
    expect(hidden).toBe(1);
    Object.defineProperty(document, "hidden", {
      configurable: true,
      value: false,
    });
    document.dispatchEvent(new Event("visibilitychange"));
    expect(shown).toBe(1);
    dispose();
    document.dispatchEvent(new Event("visibilitychange"));
    expect(shown).toBe(1);
    if (before) Object.defineProperty(document, "hidden", before);
    else Reflect.deleteProperty(document, "hidden");
  });
});

// SRS 17.5 / DEC-027: the first-run panel lists every collected item and
// offers OFF with the same prominence as keeping it; OFF goes only through
// the registered switch command, and the WebView never sends.
describe("usage-statistics first-run panel", () => {
  const COLLECTED = [
    "App and daemon version",
    "OS type and architecture",
    "Switch states",
    "Sweep counts and reclaimed size (ranges)",
    "Command classification counts",
    "Error codes",
    "A random install ID that resets when you reinstall",
  ];
  const NEVER = [
    "paths",
    "file names",
    "argv",
    "project names",
    "user names",
    "PIDs",
    "chat text",
    "environment variables",
    "IP addresses",
  ];

  test("lists every collected item and turns telemetry OFF through the registered command only", async () => {
    const calls: { command: string; args: unknown }[] = [];
    let revision = 0;
    let enabled = true;
    const invoke: SweepInvoke = async (command, args) => {
      calls.push({ command, args });
      const at = T + calls.length;
      if (command === "sweep_switch_get")
        return {
          data: { switch: { key: "telemetry.enabled", enabled, revision } },
          received_at_ms: at,
        };
      if (command === "sweep_switch_set" && args && "request" in args) {
        const request = args.request as {
          enabled: boolean;
          mutation_id: string;
        };
        const changed = request.enabled !== enabled;
        enabled = request.enabled;
        if (changed) revision += 1;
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
      throw new Error(`unexpected ${command}`);
    };
    const realFetch = globalThis.fetch;
    let fetched = 0;
    globalThis.fetch = (() => {
      fetched++;
      throw new Error("the WebView never sends");
    }) as unknown as typeof fetch;
    try {
      const view = render(
        createElement(TelemetryFirstRunPanel, {
          sweep: createSweepClient(invoke),
          open: true,
        }),
      );
      await settle();
      const panel = within(
        view.getByRole("region", { name: "Share Anonymous Usage Statistics" }),
      );
      const collected = within(panel.getByRole("list", { name: "Collected" }));
      expect(
        collected.getAllByRole("listitem").map((item) => item.textContent),
      ).toEqual(COLLECTED);
      const never = within(
        panel.getByRole("list", { name: "Never collected" }),
      );
      expect(
        never.getAllByRole("listitem").map((item) => item.textContent),
      ).toEqual(NEVER);
      expect(panel.getByText("Permanent removal, no Trash.")).toBeTruthy();
      expect(panel.getByRole("status").textContent).toBe(
        "Anonymous usage statistics are on.",
      );
      const keep = panel.getByRole("button", { name: "Keep sharing" });
      const off = panel.getByRole("button", { name: "Turn off sharing" });
      for (const button of [keep, off]) {
        expect(button.hasAttribute("hidden")).toBe(false);
        expect(button.hasAttribute("disabled")).toBe(false);
      }
      expect(off.className).toBe(keep.className);
      await act(async () => {
        off.click();
      });
      await settle();
      expect(panel.getByRole("status").textContent).toBe(
        "Anonymous usage statistics are off. Unsent events were discarded.",
      );
      expect(calls.map((call) => call.command)).toEqual([
        "sweep_switch_get",
        "sweep_switch_set",
      ]);
      const sent = calls[1]?.args as {
        request: {
          key: string;
          enabled: boolean;
          expected_revision: number;
          mutation_id: string;
        };
      };
      expect(sent.request.key).toBe("telemetry.enabled");
      expect(sent.request.enabled).toBe(false);
      expect(sent.request.expected_revision).toBe(0);
      expect(sent.request.mutation_id).toMatch(/^0-[0-9a-f]{32}$/);
      expect(off.getAttribute("aria-pressed")).toBe("true");
      expect(fetched).toBe(0);
    } finally {
      globalThis.fetch = realFetch;
    }
  });

  test("a closed panel reads nothing", async () => {
    let calls = 0;
    render(
      createElement(TelemetryFirstRunPanel, {
        sweep: createSweepClient(async () => {
          calls++;
          throw new Error("closed");
        }),
        open: false,
      }),
    );
    await settle();
    expect(calls).toBe(0);
  });
});

describe("first-run usage-statistics panel at application startup", () => {
  registerTelemetryStartupCases();
});

// AT-GUI-03 item 1 (phase-3-closeout Lane C): the Sweeper switch panel
// shows only the value the daemon confirmed. A daemon refusal restores the
// previous state, shows the daemon's reason beside the switch and is never
// re-sent automatically; a lost acknowledgement is an unknown outcome
// followed by one read-back.
describe("Sweeper switch panel rollback (AT-GUI-03)", () => {
  const DOCKER = "Sweep Unused Docker Resources";
  const MAX_REVISION = Number.MAX_SAFE_INTEGER;
  type Setting = { enabled: boolean; revision: number };
  type SetRequest = {
    key: string;
    enabled: boolean;
    expected_revision: number;
    mutation_id: string;
  };

  // A daemon whose sweeper.docker setting is seeded; every other key reads
  // its default. `reply` answers the one sweep_switch_set call.
  function daemon(
    docker: Setting,
    reply: (request: SetRequest) => Promise<unknown>,
  ) {
    const calls: { command: string; args: unknown }[] = [];
    const settings = new Map<string, Setting>([["sweeper.docker", docker]]);
    const state = (key: string) => {
      const value = settings.get(key);
      return value
        ? { key, ...value, updated_at_ms: T }
        : { key, enabled: !DEFAULT_OFF.has(key), revision: 0 };
    };
    const invoke: SweepInvoke = async (command, args) => {
      calls.push({ command, args });
      if (command === "sweep_switch_get" && args && "key" in args)
        return { data: { switch: state(args.key) }, received_at_ms: T };
      if (command === "sweep_switch_set" && args && "request" in args)
        return reply(args.request as SetRequest);
      throw { code: "unsupported", retryable: false };
    };
    return {
      calls,
      settings,
      state,
      invoke,
      sets: () => calls.filter((call) => call.command === "sweep_switch_set"),
      gets: (key: string) =>
        calls.filter(
          (call) =>
            call.command === "sweep_switch_get" &&
            (call.args as { key: string }).key === key,
        ).length,
    };
  }
  const firstSet = (fake: ReturnType<typeof daemon>) => {
    const call = fake.sets()[0];
    if (!call) throw new Error("no sweep_switch_set call");
    return (call.args as { request: SetRequest }).request;
  };
  const DEFAULT_OFF = new Set([
    "sweeper.scan_only",
    "sweeper.project_roots",
    "sweeper.dependency_dirs",
    "sweeper.docker_named_volumes",
    "sweeper.shared_cache",
  ]);
  // The first-run notice was already answered, so OFF and ON write at once.
  const acknowledged = () => {
    const values = new Map([["arc.firstRun.v1", "acknowledged"]]);
    return {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => void values.set(key, value),
    };
  };
  async function mount(fake: ReturnType<typeof daemon>) {
    const view = render(
      createElement(SweeperSwitchesPanel, {
        sweep: createSweepClient(fake.invoke),
        open: true,
        firstRunStorage: acknowledged(),
      }),
    );
    await settle();
    const panel = within(
      view.getByRole("region", { name: "Sweeper Switches" }),
    );
    const control = panel.getByRole("switch", { name: DOCKER });
    const status = () => {
      const id = control.getAttribute("aria-describedby") ?? "";
      const element = document.getElementById(id);
      expect(element?.getAttribute("role")).toBe("status");
      return element?.textContent;
    };
    return { view, panel, control, status };
  }
  const refusal = (
    request: SetRequest,
    status: "CONFLICT" | "REJECTED",
    reason: string,
    current: { key: string; enabled: boolean; revision: number },
  ) => ({
    data: {
      status,
      mutation_id: request.mutation_id,
      switch: { ...current, updated_at_ms: T },
      reason,
    },
    received_at_ms: T,
  });

  test("REVISION_EXHAUSTED rolls the switch back to the daemon's value, shows the cause and never re-writes", async () => {
    const answer = deferred<unknown>();
    const fake = daemon(
      { enabled: true, revision: MAX_REVISION },
      () => answer.promise,
    );
    const { panel, control, status } = await mount(fake);
    // Starting value: the daemon's confirmed ON.
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(control.getAttribute("aria-disabled")).toBe("false");
    expect(status()).toBe("On");
    // Every control is a switch: no numeric input exists (DEC-020).
    expect(panel.queryAllByRole("spinbutton")).toHaveLength(0);
    expect(panel.queryAllByRole("textbox")).toHaveLength(0);

    await act(async () => {
      control.click();
    });
    await settle();
    // Pending: only this switch is applying, and it still shows ON.
    expect(status()).toBe("Applying…");
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(control.getAttribute("aria-disabled")).toBe("true");
    expect(
      panel
        .getByRole("switch", { name: "Delete Abandoned Worktrees" })
        .getAttribute("aria-disabled"),
    ).toBe("false");
    expect(fake.sets()).toHaveLength(1);
    const sent = firstSet(fake);
    expect(sent.key).toBe("sweeper.docker");
    expect(sent.enabled).toBe(false);
    expect(sent.expected_revision).toBe(MAX_REVISION);

    await act(async () => {
      answer.resolve(
        refusal(
          sent,
          "REJECTED",
          "REVISION_EXHAUSTED",
          fake.state("sweeper.docker"),
        ),
      );
    });
    await settle();
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(status()).toBe(
      "Not changed: ARC can no longer record changes to this switch. Nothing was changed.",
    );
    // A retry cannot succeed, so none is offered and nothing is re-sent.
    expect(control.getAttribute("aria-disabled")).toBe("true");
    await act(async () => {
      control.click();
    });
    await settle();
    await settle();
    expect(fake.sets()).toHaveLength(1);
    expect(control.getAttribute("aria-checked")).toBe("true");
  });

  test("REVISION_CONFLICT shows the setting changed elsewhere and keeps the switch usable", async () => {
    const answer = deferred<unknown>();
    const fake = daemon({ enabled: false, revision: 3 }, () => answer.promise);
    const { control, status } = await mount(fake);
    expect(control.getAttribute("aria-checked")).toBe("false");
    await act(async () => {
      control.click();
    });
    await settle();
    expect(status()).toBe("Applying…");
    expect(control.getAttribute("aria-checked")).toBe("false");
    const sent = firstSet(fake);
    expect(sent.enabled).toBe(true);
    expect(sent.expected_revision).toBe(3);
    // arcctl turned it ON and then OFF in between: revision 5, OFF.
    fake.settings.set("sweeper.docker", { enabled: false, revision: 5 });
    await act(async () => {
      answer.resolve(
        refusal(
          sent,
          "CONFLICT",
          "REVISION_CONFLICT",
          fake.state("sweeper.docker"),
        ),
      );
    });
    await settle();
    expect(control.getAttribute("aria-checked")).toBe("false");
    expect(status()).toBe(
      "Not changed: this switch was changed elsewhere (for example arcctl). Showing the current setting.",
    );
    expect(control.getAttribute("aria-disabled")).toBe("false");
    await settle();
    expect(fake.sets()).toHaveLength(1);
  });

  test("a lost acknowledgement is shown as an unknown outcome and the switch is read again", async () => {
    const answer = deferred<unknown>();
    const fake = daemon({ enabled: true, revision: 7 }, () => answer.promise);
    const { control, status } = await mount(fake);
    expect(fake.gets("sweeper.docker")).toBe(1);
    await act(async () => {
      control.click();
    });
    await settle();
    expect(status()).toBe("Applying…");
    // The daemon committed OFF, but the reply was lost on the way back.
    fake.settings.set("sweeper.docker", { enabled: false, revision: 8 });
    await act(async () => {
      answer.reject({ code: "uncertain", retryable: false });
    });
    await settle();
    expect(fake.gets("sweeper.docker")).toBe(2);
    expect(control.getAttribute("aria-checked")).toBe("false");
    expect(status()).toBe(
      "Outcome unknown: ARC could not confirm the change. Showing the setting read again from ARC.",
    );
    expect(fake.sets()).toHaveLength(1);
  });

  test("the first ON of a destructive switch shows the first-run notice once before writing", async () => {
    const fake = daemon({ enabled: false, revision: 2 }, async (request) => ({
      data: {
        status: "COMMITTED",
        mutation_id: request.mutation_id,
        switch: {
          key: request.key,
          enabled: request.enabled,
          revision: request.expected_revision + 1,
          updated_at_ms: T,
        },
        changed: true,
        replayed: false,
      },
      received_at_ms: T,
    }));
    const values = new Map<string, string>();
    const storage = {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => void values.set(key, value),
    };
    const view = render(
      createElement(SweeperSwitchesPanel, {
        sweep: createSweepClient(fake.invoke),
        open: true,
        firstRunStorage: storage,
      }),
    );
    await settle();
    const panel = within(
      view.getByRole("region", { name: "Sweeper Switches" }),
    );
    const control = panel.getByRole("switch", { name: DOCKER });
    await act(async () => {
      control.click();
    });
    await settle();
    const notice = panel.getByRole("group", {
      name: "Before you turn on automatic deletion",
    });
    expect(notice.textContent).toContain("Permanent removal, no Trash.");
    expect(fake.sets()).toHaveLength(0);
    const confirm = within(notice).getByRole("button", { name: "Turn on" });
    const cancel = within(notice).getByRole("button", { name: "Keep off" });
    expect(confirm.className).toBe(cancel.className);
    await act(async () => {
      confirm.click();
    });
    await settle();
    expect(fake.sets()).toHaveLength(1);
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(values.get("arc.firstRun.v1")).toBe("acknowledged");
    expect(
      panel.queryByRole("group", {
        name: "Before you turn on automatic deletion",
      }),
    ).toBeNull();
  });

  test("a closed panel reads nothing", async () => {
    let calls = 0;
    render(
      createElement(SweeperSwitchesPanel, {
        sweep: createSweepClient(async () => {
          calls++;
          throw new Error("closed");
        }),
        open: false,
      }),
    );
    await settle();
    expect(calls).toBe(0);
  });
});

// Phase 5 Lane A (R-019, SRS L3400): the least-privilege warning is a
// role=status banner (not a modal) naming why ARC is reduced, each reduced
// capability and the recovery command, in English and Korean, read from the
// daemon's setup.status reply; full mode and a failed read show nothing.
describe("least-privilege banner (R-019)", () => {
  const RECOVERY = "arcctl setup install --yes";
  const reply = (data: unknown) => ({ data, received_at_ms: T });
  const reduced = (reason: "flag" | "launchctl_refused") => ({
    schema_version: 1,
    mode: "least_privilege",
    reduced: ["login_service"],
    reason,
    recovery_command: RECOVERY,
  });
  const client = (data: unknown) => {
    const calls: string[] = [];
    return {
      calls,
      setupStatus: async () => {
        calls.push("setup_status");
        return reply(data) as never;
      },
    };
  };
  async function banner(data: unknown, open = true) {
    const fake = client(data);
    const view = render(
      createElement(LeastPrivilegeNotice, { client: fake, open }),
    );
    await settle();
    return { view, fake };
  }

  const CASES = {
    en: {
      title: "ARC is running with reduced privileges",
      flag: "ARC was installed without the login service (--no-login-service).",
      launchctl_refused: "macOS refused to register ARC's login service.",
      reduced:
        "No login service: ARC starts only when you open it, not when you log in.",
      recovery: "To restore full mode, run:",
    },
    ko: {
      title: "ARC가 축소된 권한으로 실행 중입니다",
      flag: "로그인 서비스 없이(--no-login-service) ARC를 설치했습니다.",
      launchctl_refused: "macOS가 ARC 로그인 서비스 등록을 거부했습니다.",
      reduced:
        "로그인 서비스 없음: 로그인할 때가 아니라 ARC를 열 때만 시작됩니다.",
      recovery: "전체 모드로 되돌리려면 다음을 실행하세요:",
    },
  } as const;

  for (const locale of ["en", "ko"] as const) {
    for (const reason of ["flag", "launchctl_refused"] as const) {
      test(`${locale}: ${reason} names the cause, the reduced login service and the recovery command`, async () => {
        initializeLocale({ language: locale === "ko" ? "ko-KR" : "en-US" });
        try {
          const text = CASES[locale];
          const { view, fake } = await banner(reduced(reason));
          const status = view.getByRole("status");
          expect(status.tagName).toBe("SECTION");
          expect(view.queryByRole("dialog")).toBeNull();
          expect(within(status).getByRole("heading").textContent).toBe(
            text.title,
          );
          expect(status.textContent).toContain(text[reason]);
          const other = reason === "flag" ? "launchctl_refused" : "flag";
          expect(status.textContent).not.toContain(text[other]);
          const items = within(status).getAllByRole("listitem");
          expect(items.map((item) => item.textContent)).toEqual([text.reduced]);
          expect(status.textContent).toContain(`${text.recovery} ${RECOVERY}`);
          expect(status.querySelector("code")?.textContent).toBe(RECOVERY);
          expect(view.queryByRole("button")).toBeNull();
          expect(fake.calls).toEqual(["setup_status"]);
        } finally {
          initializeLocale({ language: "en-US" });
        }
      });
    }
  }

  test("full mode, not installed, a failed read and a closed view show no banner", async () => {
    for (const mode of ["full", "not_installed"]) {
      const { view } = await banner({
        schema_version: 1,
        mode,
        reduced: [],
        reason: null,
        recovery_command: null,
      });
      expect(view.queryByRole("status")).toBeNull();
      expect(view.container.textContent).toBe("");
      cleanup();
    }
    const failing = render(
      createElement(LeastPrivilegeNotice, {
        client: {
          setupStatus: async () => {
            throw { code: "unsupported", retryable: false };
          },
        },
        open: true,
      }),
    );
    await settle();
    expect(failing.queryByRole("status")).toBeNull();
    cleanup();
    const { view, fake } = await banner(reduced("flag"), false);
    expect(view.queryByRole("status")).toBeNull();
    expect(fake.calls).toEqual([]);
  });
});
