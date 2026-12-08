import { afterEach, describe, expect, test } from "bun:test";
import type { RootEntry, RootsRequest } from "@/bridge/sweep.types";
import { createSweepClient, type SweepInvoke } from "@/bridge/sweep-client";
import type { PressureAlerts } from "@/bridge/traffic-polish.types";
import { createTrafficPolishClient } from "@/bridge/traffic-polish-client";
import type { JobDetail } from "@/bridge/types";
import {
  DecisionExplanation,
  decisionSentence,
} from "@/dashboard/decision-explanation";
import { STALE_AFTER_MS } from "@/dashboard/desktop-refresh-controller";
import { initializeLocale } from "@/locale/active-locale";
import { catalogLeaves } from "@/locale/localized-catalog";
import {
  SWEEPER_SWITCH_MESSAGES,
  SWEEPER_SWITCHES,
} from "@/sweeper/sweeper-switch-messages";
import infoCases from "../../../crates/arc-daemon/tests/plugins_descriptors/catalogue-info-cases.json";
import {
  A,
  act,
  advance,
  B,
  cleanup,
  clone,
  createElement,
  DesktopApplication,
  deferred,
  FakeClock,
  FakeVisibility,
  fireEvent,
  found,
  golden,
  mountDesktop,
  NativeFixture,
  page,
  render,
  settle,
  T,
  within,
} from "./fixtures/desktop-test-harness";
import { registerJobMeterInteractionCases } from "./fixtures/job-meter-interaction-cases";
import { catalogue, registerPluginsViewCases } from "./fixtures/plugins-cases";
import { registerPluginsCatalogueInfoViewCases } from "./fixtures/plugins-catalogue-info-cases";
import { registerPluginsSwitchViewCases } from "./fixtures/plugins-switch-cases";
import { registerPolicyInteractionCases } from "./fixtures/policy-interaction-cases";
import {
  evidence,
  history,
  LearningFixture,
  memoryStorage,
  mountPhase4,
  NativeSwitchPermit,
  SweepSwitchFixture,
} from "./fixtures/settings-learning-fixture";

// After the harness install: one shared DOM exists before user-event loads.
const { default: userEvent } = await import("@testing-library/user-event");
const { createSwitchCatalogueClient } = await import(
  "@/bridge/switch-catalogue-client"
);
const { CleanupSummaryStatus } = await import(
  "@/dashboard/cleanup-summary-status"
);

afterEach(cleanup);

const panel = (view: ReturnType<typeof mountDesktop>) =>
  within(view.getByRole("region", { name: "Selected job" }));
const recent = (view: ReturnType<typeof mountDesktop>) =>
  within(view.getByRole("region", { name: "Recent jobs (up to 50)" }));
const detailA = () => clone(golden.exit_zero.data.job) as JobDetail;

describe("production Dashboard and typed bridge", () => {
  registerJobMeterInteractionCases();
  registerPolicyInteractionCases();
  registerPluginsViewCases();
  registerPluginsSwitchViewCases();
  registerPluginsCatalogueInfoViewCases();
  test("initial loading exposes Unknown metrics without invented totals or outcomes", async () => {
    const native = new NativeFixture();
    const pending = deferred<unknown>();
    native.enqueue("daemon_health", () => pending.promise);
    const view = mountDesktop(native);
    expect(view.getByText("Checking daemon…")).toBeDefined();
    expect(recent(view).getByText("Loading recent jobs…")).toBeDefined();
    expect(view.queryByText("No recorded jobs yet.")).toBeNull();
    expect(view.queryByText("Daemon connected")).toBeNull();
    expect(view.queryByText("Succeeded · Exit code 0")).toBeNull();
    const metrics = within(
      view.getByRole("region", { name: "Resource availability" }),
    );
    for (const label of [
      "Disk writes",
      "Storage reclaimed",
      "Active agents",
      "Global running jobs",
      "Global queued jobs",
      "Usage today",
    ])
      expect(metrics.getByText(label).nextElementSibling?.textContent).toBe(
        "Unknown",
      );
    expect(metrics.queryByText("0")).toBeNull();
    expect(native.count("recent_jobs")).toBe(0);
    await act(async () => {
      pending.resolve(golden.health);
    });
    await settle();
  });

  test("a validated empty page is distinct from unavailable tracking", async () => {
    const native = new NativeFixture();
    native.recent = page([]);
    const view = mountDesktop(native);
    await settle();
    expect(view.getByText("Daemon connected")).toBeDefined();
    expect(recent(view).getByText("No recorded jobs yet.")).toBeDefined();
    expect(
      recent(view).getByText("Showing 0 recent records · limit 50"),
    ).toBeDefined();
    expect(
      panel(view).getByText("Select a job to view recorded details."),
    ).toBeDefined();
    expect(native.count("job_by_id")).toBe(0);
    expect(view.queryByText(/no work ran/i)).toBeNull();
  });

  test("Completed summaries remain outcome unknown until matching details record exit zero", async () => {
    const native = new NativeFixture();
    const pending = deferred<unknown>();
    native.enqueue("job_by_id", () => pending.promise);
    const view = mountDesktop(native);
    await settle();
    expect(recent(view).getAllByText("Outcome unknown")).toHaveLength(2);
    expect(panel(view).getByText("Loading job details…")).toBeDefined();
    expect(view.queryByText("Succeeded · Exit code 0")).toBeNull();
    await act(async () => {
      pending.resolve(golden.exit_zero);
    });
    await settle();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(
      native.calls
        .filter((call) => call.command === "job_by_id")
        .map((call) => call.args),
    ).toEqual([{ job_id: A }]);
  });

  test("keyboard focus moves independently of selection and exit 17 remains a failed job", async () => {
    const view = mountDesktop();
    await settle();
    const options = view.getAllByRole("option");
    const first = options[0];
    const second = options[1];
    if (!first || !second) throw new Error("Expected two recent rows");
    expect(first.getAttribute("aria-selected")).toBe("true");
    expect(first.tabIndex).toBe(0);
    expect(second.tabIndex).toBe(-1);
    await act(async () => {
      first.focus();
    });
    await view.user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(second);
    expect(second.getAttribute("aria-selected")).toBe("false");
    expect(panel(view).getByText(A)).toBeDefined();
    await view.user.keyboard("{Enter}");
    await settle();
    expect(second.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(second);
    expect(panel(view).getByText(B)).toBeDefined();
    expect(panel(view).getByText("Failed · Exit code 17")).toBeDefined();
    expect(panel(view).queryByText("Succeeded · Exit code 0")).toBeNull();
    expect(view.native.count("job_by_id")).toBe(2);
    await view.user.keyboard("{Home}");
    expect(document.activeElement).toBe(first);
    await view.user.keyboard(" ");
    await settle();
    expect(first.getAttribute("aria-selected")).toBe("true");
    await view.user.keyboard("{End}");
    expect(document.activeElement).toBe(second);
  });

  test("record, identity observation and native receipt times have distinct exact-time disclosures", async () => {
    const view = mountDesktop();
    await settle();
    const selected = panel(view);
    const updated = selected.getByLabelText("Exact time for Record updated");
    const observed = selected.getByLabelText(
      "Exact time for Identity observed",
    );
    const received = selected.getByLabelText(
      "Exact time for Status received by desktop",
    );
    expect(updated.querySelector("time")?.getAttribute("datetime")).toBe(
      new Date(T - 10_000).toISOString(),
    );
    expect(observed.querySelector("time")?.getAttribute("datetime")).toBe(
      new Date(T - 20_000).toISOString(),
    );
    expect(received.querySelector("time")?.getAttribute("datetime")).toBe(
      new Date(T).toISOString(),
    );
    updated.focus();
    expect(document.activeElement).toBe(updated);
    await view.user.click(updated);
    expect(updated.parentElement?.hasAttribute("open")).toBe(true);
    expect(updated.parentElement?.textContent).toContain(
      `Unix milliseconds ${T - 10_000}`,
    );
    const health = view.getByRole("region", { name: "Dashboard" });
    expect(
      within(health)
        .getByLabelText("Exact time for Last successful check")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(T).toISOString());
    expect(
      within(health).getByText("Daemon health observation time")
        .nextElementSibling?.textContent,
    ).toBe("Unknown");
  });

  test("selection A/B races discard the late A reply and serialize the bounded native reads", async () => {
    const native = new NativeFixture();
    const oldA = deferred<unknown>();
    native.enqueue("job_by_id", () => oldA.promise);
    const view = mountDesktop(native);
    await settle();
    const rowB = view.getAllByRole("option")[1];
    if (!rowB) throw new Error("Expected B");
    await view.user.click(rowB);
    expect(panel(view).getByText(B)).toBeDefined();
    expect(panel(view).queryByText(A)).toBeNull();
    expect(panel(view).queryByText("Succeeded · Exit code 0")).toBeNull();
    expect(native.count("job_by_id")).toBe(1);
    await act(async () => {
      oldA.resolve(golden.exit_zero);
    });
    await settle();
    expect(panel(view).getByText("Failed · Exit code 17")).toBeDefined();
    expect(panel(view).queryByText("Succeeded · Exit code 0")).toBeNull();
    expect(native.maxInFlight).toBe(1);
    expect(
      native.calls
        .filter((call) => call.command === "job_by_id")
        .map((call) => call.args),
    ).toEqual([{ job_id: A }, { job_id: B }]);
  });

  test("disconnect retains the selected failure and timestamps; retry reconnects without executing work", async () => {
    const view = mountDesktop();
    await settle();
    const rowB = view.getAllByRole("option")[1];
    if (!rowB) throw new Error("Expected B");
    await view.user.click(rowB);
    await settle();
    view.native.enqueue("daemon_health", () =>
      Promise.reject({ code: "unavailable", retryable: true }),
    );
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(view.getByText("Disconnected")).toBeDefined();
    expect(
      panel(view).getByText("Stale · showing last recorded data", {
        selector: '[aria-labelledby="selected-heading"] > p',
      }),
    ).toBeDefined();
    expect(panel(view).getByText("Failed · Exit code 17")).toBeDefined();
    expect(
      panel(view)
        .getByLabelText("Exact time for Status received by desktop")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(T).toISOString());
    expect(
      view.getByRole("button", { name: "Retry connection" }),
    ).toBeDefined();
    await advance(view.clock, 999);
    expect(view.native.count("daemon_health")).toBe(2);
    await advance(view.clock, 1);
    expect(view.getByText("Daemon connected")).toBeDefined();
    expect(panel(view).getByText(B)).toBeDefined();
    expect(panel(view).getByText("Failed · Exit code 17")).toBeDefined();
    expect(
      panel(view).queryByText("Stale · showing last recorded data"),
    ).toBeNull();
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
        ].includes(call.command),
      ),
    ).toBe(true);
  });

  test("staleness uses monotonic age and does not fabricate a confirmed disconnect", async () => {
    const view = mountDesktop();
    await settle();
    const pending = deferred<unknown>();
    view.native.enqueue("daemon_health", () => pending.promise);
    await advance(view.clock, 5_000);
    await advance(view.clock, STALE_AFTER_MS - 5_000);
    expect(view.getByText("Daemon connected")).toBeDefined();
    expect(view.queryByText("Disconnected")).toBeNull();
    expect(
      panel(view).getByText("Stale · showing last recorded data", {
        selector: '[aria-labelledby="selected-heading"] > p',
      }),
    ).toBeDefined();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    await act(async () => {
      pending.resolve({ ...golden.health, received_at_ms: T - 3_600_000 });
    });
    await settle();
    expect(
      view
        .getByLabelText("Exact time for Last successful check")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(T - 3_600_000).toISOString());
    expect(
      panel(view).queryByText("Stale · showing last recorded data"),
    ).toBeNull();
  });

  test("a detail lookup failure leaves fresh health/list independent and retains the earlier recorded result", async () => {
    const view = mountDesktop();
    await settle();
    view.native.enqueue("job_by_id", () =>
      Promise.reject({ code: "uncertain", retryable: true }),
    );
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(view.getByText("Daemon connected")).toBeDefined();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(
      panel(view).getByText("Stale · showing last recorded data"),
    ).toBeDefined();
    expect(
      panel(view).getByText(/did not reply before the deadline/),
    ).toBeDefined();
    // Only the cached selected row is stale; the new recent response itself is fresh.
    expect(
      recent(view).getAllByText("Stale · showing last recorded data"),
    ).toHaveLength(1);
  });

  test("not-found without a cached match is different from errors and empty history", async () => {
    const native = new NativeFixture();
    native.jobs.set(A, clone(golden.not_found));
    const view = mountDesktop(native);
    await settle();
    expect(panel(view).getByText(A)).toBeDefined();
    expect(panel(view).getByText("No matching record.")).toBeDefined();
    expect(
      panel(view).getByText(
        "A missing record does not establish whether the command ran.",
      ),
    ).toBeDefined();
    expect(view.queryByText("No recorded jobs yet.")).toBeNull();
    expect(panel(view).queryByText("Succeeded · Exit code 0")).toBeNull();
  });

  test("not-found after a match keeps its outcome separately as last-known data", async () => {
    const view = mountDesktop();
    await settle();
    view.native.jobs.set(A, clone(golden.not_found));
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(panel(view).getByText("No matching record.")).toBeDefined();
    expect(
      panel(view).getByText(
        "Last-known detail from an earlier successful lookup",
      ),
    ).toBeDefined();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(
      panel(view).getByText("Stale · showing last recorded data"),
    ).toBeDefined();
  });

  test("malformed and mismatched replies are rejected, kept redacted and require explicit retry", async () => {
    const view = mountDesktop();
    await settle();
    view.native.enqueue("job_by_id", clone(golden.exit_seventeen));
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(panel(view).getByText(/Invalid daemon response/)).toBeDefined();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(panel(view).queryByText("Failed · Exit code 17")).toBeNull();
    const calls = view.native.count("daemon_health");
    await advance(view.clock, 60_000);
    expect(view.native.count("daemon_health")).toBe(calls);
    view.native.enqueue("daemon_health", {
      data: { secret: "PRIVATE_COMMAND_TEXT" },
      received_at_ms: T,
    });
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(
      within(view.getByRole("region", { name: "Dashboard" })).getByText(
        /Invalid daemon response/,
      ),
    ).toBeDefined();
    expect(view.container.textContent).not.toContain("PRIVATE_COMMAND_TEXT");
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
  });

  test("incompatible daemon status never appears connected and raw rejection text never appears", async () => {
    const native = new NativeFixture();
    native.enqueue("daemon_health", () =>
      Promise.reject({ code: "protocol", retryable: false }),
    );
    const view = mountDesktop(native);
    await settle();
    expect(
      within(view.getByRole("region", { name: "Dashboard" })).getByText(
        /Incompatible daemon response/,
      ),
    ).toBeDefined();
    expect(view.queryByText("Daemon connected")).toBeNull();
    expect(view.queryByText("No recorded jobs yet.")).toBeNull();
    expect(native.count("recent_jobs")).toBe(0);
    await advance(view.clock, 60_000);
    expect(native.count("daemon_health")).toBe(1);
    native.enqueue("daemon_health", () =>
      Promise.reject("SECRET /private/path token"),
    );
    await view.user.click(
      view.getByRole("button", { name: "Retry connection" }),
    );
    await settle();
    expect(view.container.textContent).not.toContain("SECRET");
    expect(
      within(view.getByRole("region", { name: "Dashboard" })).getByText(
        "Status could not be retrieved.",
      ),
    ).toBeDefined();
  });

  test("older revisions and recorded-time regressions cannot overwrite accepted detail", async () => {
    const view = mountDesktop();
    await settle();
    const older = detailA();
    older.revision--;
    view.native.jobs.set(A, found(older));
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(panel(view).getByText(/Invalid daemon response/)).toBeDefined();
    expect(
      panel(view).getByText("Record revision").nextElementSibling?.textContent,
    ).toBe("3");
    const regressed = detailA();
    regressed.revision++;
    regressed.observation.observed_at_ms--;
    view.native.jobs.set(A, found(regressed));
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(
      panel(view).getByText("Record revision").nextElementSibling?.textContent,
    ).toBe("3");
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
  });

  test("the same recorded revision remains valid when JSON field order changes", async () => {
    const view = mountDesktop();
    await settle();
    const job = detailA();
    const reordered = {
      ...Object.fromEntries(Object.entries(job).reverse()),
      outcome: { code: 0, kind: "EXITED" },
    };
    view.native.jobs.set(A, {
      data: { kind: "found", job: reordered },
      received_at_ms: T,
    });
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(panel(view).queryByText(/Invalid daemon response/)).toBeNull();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
  });

  test("the 50-record boundary discloses truncation and preserves selection outside the next page", async () => {
    const view = mountDesktop();
    await settle();
    const ids = Array.from({ length: 50 }, (_, index) =>
      (index + 100).toString(16).padStart(32, "0"),
    );
    const next = page(ids);
    next.data.truncated = true;
    view.native.recent = next;
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(view.getAllByRole("option")).toHaveLength(50);
    expect(
      recent(view).getByText("Showing 50 recent records · limit 50"),
    ).toBeDefined();
    expect(
      recent(view).getByText("Older records are omitted from this response."),
    ).toBeDefined();
    expect(
      panel(view).getByText("Selected job is outside the recent list."),
    ).toBeDefined();
    expect(panel(view).getByText(A)).toBeDefined();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(panel(view).queryByText("No matching record.")).toBeNull();
    const metrics = view.getByRole("region", { name: "Resource availability" });
    for (const label of [
      "Disk writes",
      "Storage reclaimed",
      "Active agents",
      "Global running jobs",
      "Global queued jobs",
      "Usage today",
    ])
      expect(
        within(metrics).getByText(label).nextElementSibling?.textContent,
      ).toBe("Unknown");
    expect(within(metrics).queryByText("50")).toBeNull();
  });

  test("a newer selected summary keeps an older settled detail stale until a valid revision catches up", async () => {
    const view = mountDesktop();
    await settle();
    const selectedRow = () =>
      within(recent(view).getByRole("option", { selected: true }));
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(
      selectedRow().queryByText("Stale · showing last recorded data"),
    ).toBeNull();
    const next = page();
    const rowA = next.data.jobs[0];
    if (!rowA) throw new Error("Expected summary A");
    rowA.updated_at_ms += 1_000;
    view.native.recent = next;
    const pending = deferred<unknown>();
    view.native.enqueue("job_by_id", () => pending.promise);
    await advance(view.clock, 5_000);
    expect(panel(view).getByText("Loading job details…")).toBeDefined();
    expect(
      panel(view).getByText("Stale · showing last recorded data"),
    ).toBeDefined();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(
      selectedRow().getByText("Stale · showing last recorded data"),
    ).toBeDefined();
    await act(async () => {
      pending.resolve(found(detailA(), T + 5_000));
    });
    await settle();
    expect(panel(view).queryByText("Loading job details…")).toBeNull();
    expect(panel(view).queryByText(/Invalid daemon response/)).toBeNull();
    expect(
      selectedRow().getByText("Stale · showing last recorded data"),
    ).toBeDefined();
    expect(
      panel(view).getByText("Stale · showing last recorded data"),
    ).toBeDefined();
    expect(selectedRow().getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(
      panel(view).getByText("Record revision").nextElementSibling?.textContent,
    ).toBe("3");
    for (const [label, timestamp] of [
      ["Record updated", T - 10_000],
      ["Identity observed", T - 20_000],
    ] as const) {
      expect(
        panel(view)
          .getByLabelText(`Exact time for ${label}`)
          .querySelector("time")
          ?.getAttribute("datetime"),
      ).toBe(new Date(timestamp).toISOString());
    }
    const updated = detailA();
    updated.revision++;
    updated.updated_at_ms += 1_000;
    view.native.jobs.set(A, found(updated, T + 10_000));
    await advance(view.clock, 5_000);
    expect(view.native.count("job_by_id")).toBe(3);
    expect(
      panel(view).queryByText("Stale · showing last recorded data"),
    ).toBeNull();
    expect(
      selectedRow().queryByText("Stale · showing last recorded data"),
    ).toBeNull();
    expect(
      panel(view).getByText("Record revision").nextElementSibling?.textContent,
    ).toBe("4");
    expect(
      panel(view)
        .getByLabelText("Exact time for Record updated")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(updated.updated_at_ms).toISOString());
    expect(panel(view).getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(selectedRow().getByText("Succeeded · Exit code 0")).toBeDefined();
  });

  test("unchanged polls never mutate the selected-result announcement; a new selection announces its result", async () => {
    const view = mountDesktop();
    await settle();
    const status = panel(view).getByRole("status");
    const firstAnnouncement = `Selected job ${A}: Succeeded · Exit code 0 Job measurements: Legacy measurement unavailable Memory admission details are not supported by this daemon. Scheduling details are not supported by this daemon.`;
    expect(status.getAttribute("aria-live")).toBe("polite");
    expect(status.textContent).toBe(firstAnnouncement);
    const mutations: MutationRecord[] = [];
    const observer = new MutationObserver((records) =>
      mutations.push(...records),
    );
    observer.observe(status, {
      childList: true,
      characterData: true,
      characterDataOldValue: true,
      subtree: true,
    });
    const drainMutations = () => {
      const records = [...mutations, ...observer.takeRecords()];
      mutations.length = 0;
      return records;
    };
    try {
      for (let poll = 1; poll <= 2; poll++) {
        const pending = deferred<unknown>();
        view.native.enqueue("job_by_id", () => pending.promise);
        await advance(view.clock, 5_000);
        expect(view.native.count("job_by_id")).toBe(poll + 1);
        expect(panel(view).getByText("Loading job details…")).toBeDefined();
        expect(drainMutations()).toHaveLength(0);
        expect(panel(view).getByRole("status")).toBe(status);
        expect(status.textContent).toBe(firstAnnouncement);
        await act(async () => {
          pending.resolve(found(detailA(), T + poll * 5_000));
        });
        await settle();
        expect(panel(view).queryByText("Loading job details…")).toBeNull();
        expect(drainMutations()).toHaveLength(0);
        expect(panel(view).getByRole("status")).toBe(status);
        expect(status.textContent).toBe(firstAnnouncement);
      }

      const nextSelection = deferred<unknown>();
      view.native.enqueue("job_by_id", () => nextSelection.promise);
      const rowB = view.getAllByRole("option")[1];
      if (!rowB) throw new Error("Expected B");
      await view.user.click(rowB);
      await settle();
      expect(status.textContent).toBe("");
      expect(drainMutations().length).toBeGreaterThan(0);
      await act(async () => {
        nextSelection.resolve(golden.exit_seventeen);
      });
      await settle();
      expect(panel(view).getByRole("status")).toBe(status);
      expect(status.textContent).toBe(
        `Selected job ${B}: Failed · Exit code 17 Job measurements: Legacy measurement unavailable Memory admission details are not supported by this daemon. Scheduling details are not supported by this daemon.`,
      );
      expect(drainMutations().length).toBeGreaterThan(0);
      expect(panel(view).getByText("Failed · Exit code 17")).toBeDefined();
      expect(view.native.maxInFlight).toBe(1);
    } finally {
      observer.disconnect();
    }
  });

  test("automatic page replacement restores focus when the selected row leaves recent history", async () => {
    const view = mountDesktop();
    await settle();
    const first = view.getAllByRole("option")[0];
    if (!first) throw new Error("Expected selected row");
    await view.user.click(first);
    expect(document.activeElement === first).toBe(true);
    view.native.recent = page([B]);
    await advance(view.clock, 5_000);
    expect(
      panel(view).getByText("Selected job is outside the recent list."),
    ).toBeDefined();
    expect(
      document.activeElement ===
        view.getByRole("heading", { name: "Selected job" }),
    ).toBe(true);
  });

  test("unknown, running, signal and spawn outcomes retain their actual meaning", async () => {
    const native = new NativeFixture();
    native.jobs.set(A, clone(golden.unknown));
    const view = mountDesktop(native);
    await settle();
    expect(panel(view).getAllByText("Outcome unknown").length).toBeGreaterThan(
      0,
    );
    expect(view.queryByText("Cancelled")).toBeNull();
    view.unmount();

    const variants: { job: JobDetail; label: string; extra: string }[] = [
      {
        job: {
          ...detailA(),
          phase: "RUNNING",
          reason: "CHILD_VERIFIED",
          completed_at_ms: null,
          outcome: null,
          observation: {
            target: "CHILD",
            status: "VERIFIED_MATCH",
            observed_at_ms: T - 20_000,
            reason: "CHILD_VERIFIED",
          },
        },
        label: "Outcome unknown",
        extra: "Running · last recorded",
      },
      {
        job: {
          ...detailA(),
          phase: "SIGNALED",
          reason: "OBSERVED_SIGNAL",
          outcome: { kind: "SIGNALED", signal: 15, core_dumped: false },
          observation: { ...detailA().observation, reason: "OBSERVED_SIGNAL" },
        },
        label: "Terminated by signal 15",
        extra: "Core dump recorded: No",
      },
      {
        job: {
          ...detailA(),
          phase: "SPAWN_FAILED",
          reason: "OBSERVED_SPAWN_FAILURE",
          outcome: { kind: "SPAWN_FAILED", reason: "NOT_FOUND", os_code: null },
          observation: {
            target: "NONE",
            status: "NOT_ATTACHED",
            observed_at_ms: T - 20_000,
            reason: "OBSERVED_SPAWN_FAILURE",
          },
        },
        label: "Spawn failed",
        extra: "Executable not found",
      },
    ];
    for (const variant of variants) {
      const fixture = new NativeFixture();
      fixture.jobs.set(A, found(variant.job));
      const mounted = mountDesktop(fixture);
      await settle();
      expect(panel(mounted).getByText(variant.label)).toBeDefined();
      expect(panel(mounted).getByText(variant.extra)).toBeDefined();
      expect(panel(mounted).queryByText("Succeeded · Exit code 0")).toBeNull();
      if (variant.job.phase === "SPAWN_FAILED")
        expect(
          panel(mounted).getByText("OS error code").nextElementSibling
            ?.textContent,
        ).toBe("Unknown");
      mounted.unmount();
    }
  });

  test("About navigation preserves the selected job and restores meaningful list focus", async () => {
    const view = mountDesktop();
    await settle();
    const rowB = view.getAllByRole("option")[1];
    if (!rowB) throw new Error("Expected B");
    await view.user.click(rowB);
    await settle();
    await view.user.click(
      view.getByRole("button", { name: "About / Credits" }),
    );
    expect(
      view.getByRole("heading", { name: "Agent Resource Control", level: 2 }),
    ).toBeDefined();
    await view.user.click(view.getByRole("button", { name: "Dashboard" }));
    await settle();
    expect(panel(view).getByText(B)).toBeDefined();
    expect(panel(view).getByText("Failed · Exit code 17")).toBeDefined();
    expect(document.activeElement).toBe(rowB);
  });

  test("reconnect delays are capped and one owner cleans up its timers", async () => {
    const native = new NativeFixture();
    native.healthFailure = { code: "unavailable", retryable: true };
    const view = mountDesktop(native);
    await settle();
    let expected = 1;
    for (const delay of [1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]) {
      await advance(view.clock, delay - 1);
      expect(native.count("daemon_health")).toBe(expected);
      await advance(view.clock, 1);
      expect(native.count("daemon_health")).toBe(++expected);
    }
    expect(native.maxInFlight).toBe(1);
    view.unmount();
    expect(view.clock.pending).toBe(0);
    expect(view.visibility.count).toBe(0);
    await advance(view.clock, 300_000);
    expect(native.count("daemon_health")).toBe(expected);
  });
});

describe("Sweeper & Privacy project folder settings (SWP-026 item 7)", () => {
  const registered = (
    path: string,
    state: "active" | "paused" = "active",
  ): RootEntry => ({
    path,
    state,
    registered_at_ms: T - 60_000,
  });

  class SweepFixture {
    calls: { command: string; args: unknown }[] = [];
    roots: RootEntry[] = [registered("/Users/fixture/projects")];
    dependencyDirs = false;
    failNext: { code: string; retryable: boolean } | null = null;
    // The daemon committed the add before the reply was lost.
    commitBeforeFailing = false;
    failNextList: { code: string; retryable: boolean } | null = null;
    invoke: SweepInvoke = async (command, args) => {
      this.calls.push({ command, args });
      if (command === "sweep_switch_get")
        return {
          data: {
            switch: {
              key: "sweeper.dependency_dirs",
              enabled: this.dependencyDirs,
              revision: 0,
            },
          },
          received_at_ms: T,
        };
      if (command === "sweep_history")
        return {
          data: {
            entries: [
              {
                kind: "project",
                resource_type: "project_build_output",
                catalogue_class: "build_output",
                masked_path: "~/…/app/target",
                state: "VERIFIED",
                estimated: false,
                last_activity_evidence: "tree mtime 31 days ago",
                reclaimed_bytes: 4096,
                attempt_count: 0,
                updated_at_ms: T,
              },
            ],
          },
          received_at_ms: T,
        };
      if (command !== "sweep_roots")
        throw { code: "unsupported", retryable: false };
      const { request } = args as { request: RootsRequest };
      if (this.failNext && request.action === "add") {
        const error = this.failNext;
        this.failNext = null;
        if (this.commitBeforeFailing) this.roots.push(registered(request.path));
        throw error;
      }
      if (this.failNextList && request.action === "list") {
        const error = this.failNextList;
        this.failNextList = null;
        throw error;
      }
      let changed = false;
      if (request.action === "add") {
        if (!this.roots.some((root) => root.path === request.path)) {
          this.roots.push(registered(request.path));
          changed = true;
        }
      } else if (request.action === "remove") {
        const before = this.roots.length;
        this.roots = this.roots.filter((root) => root.path !== request.path);
        changed = this.roots.length !== before;
      } else if (request.action === "pause" || request.action === "resume") {
        const state = request.action === "pause" ? "paused" : "active";
        this.roots = this.roots.map((root) => {
          if (root.path !== request.path) return root;
          changed = root.state !== state;
          return { ...root, state };
        });
      }
      return {
        data: {
          roots: clone(this.roots),
          project_roots_enabled: this.roots.length > 0,
          changed,
        },
        received_at_ms: T,
      };
    };
    count(action: string) {
      return this.calls.filter(
        (call) =>
          call.command === "sweep_roots" &&
          (call.args as { request: RootsRequest }).request.action === action,
      ).length;
    }
  }

  function mountSweeper(fixture: SweepFixture) {
    const native = new NativeFixture();
    const view = render(
      createElement(DesktopApplication, {
        client: native.client,
        sweep: createSweepClient(fixture.invoke),
        clock: new FakeClock(),
        visibility: new FakeVisibility(),
        locale: "en-US",
        timeZone: "UTC",
      }),
    );
    return {
      ...view,
      fixture,
      user: userEvent.setup({ document, delay: null }),
    };
  }

  const openSweeper = async (view: ReturnType<typeof mountSweeper>) => {
    fireEvent.click(view.getByRole("button", { name: "Sweeper & Privacy" }));
    await settle();
    return within(
      view.getByRole("region", { name: "Sweep My Project Folders" }),
    );
  };

  test("list, add, pause, resume and remove go through the registered sweep_roots command with the notice before the write", async () => {
    const fixture = new SweepFixture();
    const view = mountSweeper(fixture);
    const settings = await openSweeper(view);
    expect(settings.getByText("/Users/fixture/projects")).toBeDefined();
    expect(settings.getByText(/Active · last scan/)).toBeDefined();
    expect(settings.getByText("Sweep My Project Folders is on.")).toBeDefined();
    expect(fixture.count("list")).toBe(1);
    expect(fixture.count("add")).toBe(0);

    // The scope and permanent-deletion notice appears before any add write.
    await view.user.type(
      settings.getByLabelText("Folder path"),
      "/Users/fixture/other",
    );
    const notice = settings.getByRole("group", {
      name: "Before you register this folder",
    });
    expect(notice.textContent).toContain("/Users/fixture/other");
    expect(notice.textContent).toContain("30 days");
    expect(notice.textContent).toContain("90 days");
    expect(notice.textContent).toContain("currently OFF");
    expect(notice.textContent).toContain(".env");
    expect(notice.textContent).toContain("Permanent removal");
    expect(fixture.count("add")).toBe(0);

    fireEvent.click(settings.getByRole("button", { name: "Add folder" }));
    await settle();
    expect(fixture.calls).toContainEqual({
      command: "sweep_roots",
      args: { request: { action: "add", path: "/Users/fixture/other" } },
    });
    expect(
      settings.getByText("Registered: /Users/fixture/other"),
    ).toBeDefined();
    expect(settings.getByText("/Users/fixture/other")).toBeDefined();
    // Once: the cleared input hides the notice again.
    expect(
      settings.queryByRole("group", {
        name: "Before you register this folder",
      }),
    ).toBeNull();

    const rootRow = (path: string) => {
      const list = within(
        settings.getByRole("list", { name: "Sweep My Project Folders" }),
      );
      const row = list.getByText(path).closest("li");
      if (!row) throw new Error(`Missing project folder row for ${path}`);
      return within(row);
    };
    const projectsPath = "/Users/fixture/projects";
    const otherPath = "/Users/fixture/other";
    fireEvent.click(
      rootRow(projectsPath).getByRole("button", { name: "Pause" }),
    );
    await settle();
    expect(fixture.count("pause")).toBe(1);
    expect(settings.getByText("Paused: /Users/fixture/projects")).toBeDefined();
    expect(settings.getByText(/Paused · last scan/)).toBeDefined();
    fireEvent.click(
      rootRow(projectsPath).getByRole("button", { name: "Resume" }),
    );
    await settle();
    expect(fixture.count("resume")).toBe(1);
    expect(
      settings.getByText("Resumed: /Users/fixture/projects"),
    ).toBeDefined();

    fireEvent.click(rootRow(otherPath).getByRole("button", { name: "Remove" }));
    await settle();
    expect(fixture.count("remove")).toBe(1);
    expect(settings.queryByText("/Users/fixture/other")).toBeNull();
    fireEvent.click(
      rootRow(projectsPath).getByRole("button", { name: "Remove" }),
    );
    await settle();
    expect(
      settings.getByText(
        "No project folders registered. Sweep My Project Folders is off.",
      ),
    ).toBeDefined();
    fireEvent.click(settings.getByRole("button", { name: "Load activity" }));
    await settle();
    expect(fixture.calls).toContainEqual({
      command: "sweep_history",
      args: { request: { kind: "project" } },
    });
    const activity = within(
      settings.getByRole("list", { name: "Recent Project Sweep activity" }),
    );
    expect(activity.getByText("~/…/app/target")).toBeDefined();
    expect(activity.getByText("Build output")).toBeDefined();
    expect(activity.getByText("tree mtime 31 days ago")).toBeDefined();
    expect(activity.getByText("Reclaimed 4096 bytes")).toBeDefined();
    view.unmount();
  });

  test("each registered folder shows its state, readable scan times, candidate and protected counts with the top reason, and reclaimed size", async () => {
    const fixture = new SweepFixture();
    const lastScan = Date.UTC(2026, 0, 2, 3, 4, 5);
    const nextScan = Date.UTC(2026, 0, 3, 3, 4, 5);
    fixture.roots = [
      {
        ...registered("/Users/fixture/alpha"),
        last_scan_at_ms: lastScan,
        next_scan_at_ms: nextScan,
        candidate_count: 7,
        protected_count: 3,
        top_protection_reason: "open file",
        reclaimed_bytes: 3 * 1024 * 1024,
      },
      registered("/Users/fixture/beta", "paused"),
    ];
    const view = mountSweeper(fixture);
    const settings = await openSweeper(view);
    const row = (path: string) => {
      const item = settings.getByText(path).closest("li");
      if (!item) throw new Error(`Missing project folder row for ${path}`);
      return item;
    };
    const alpha = row("/Users/fixture/alpha");
    const beta = row("/Users/fixture/beta");
    expect(alpha).not.toBe(beta);
    const alphaText = alpha.textContent ?? "";
    expect(alphaText).toContain("Active · last scan");
    expect(alphaText).toMatch(/Jan 2, 2026.*3:04:05/);
    expect(alphaText).toMatch(/next scan.*Jan 3, 2026.*3:04:05/);
    expect(alphaText).not.toContain(String(lastScan));
    expect(alphaText).not.toContain(String(nextScan));
    expect(alphaText).toContain(
      "7 candidates · 3 protected (open file) · 3.0 MiB reclaimed",
    );
    const betaText = beta.textContent ?? "";
    expect(betaText).toContain(
      "Paused · last scan not yet · next scan not yet",
    );
    expect(betaText).toContain("0 candidates · 0 protected · 0 B reclaimed");
    expect(betaText).not.toContain("open file");
    view.unmount();
  });

  test("a refused add shows the daemon's reason and registers nothing", async () => {
    const fixture = new SweepFixture();
    fixture.failNext = { code: "rejected", retryable: false };
    const view = mountSweeper(fixture);
    const settings = await openSweeper(view);
    await view.user.type(
      settings.getByLabelText("Folder path"),
      "/Users/fixture/projects/inner",
    );
    fireEvent.click(settings.getByRole("button", { name: "Add folder" }));
    await settle();
    expect(
      settings.getByText(
        "The daemon refused the change. Check that the folder exists and is not inside, or containing, another registered folder.",
      ),
    ).toBeDefined();
    expect(
      within(
        settings.getByRole("list", { name: "Sweep My Project Folders" }),
      ).getAllByRole("listitem"),
    ).toHaveLength(1);
    expect(fixture.count("add")).toBe(1);
    view.unmount();
  });

  // The registered bridge reports a sent add whose reply is lost, or is a
  // daemon refusal, as `uncertain`. The control reads the list again and
  // shows the observed state instead of claiming the daemon is unreachable.
  test("an add with an uncertain outcome reads the folder list again and shows the daemon's observed state", async () => {
    const uncertain = { code: "uncertain", retryable: false };
    const uncertainText =
      "ARC could not confirm the change. The folder list below was read again from the daemon; if the change is missing, check that the folder exists and is not inside, or containing, another registered folder.";
    const staleText =
      "The folder list could not be read again and may be out of date.";
    const cases = [
      { label: "refused", committed: false, listFails: false, rows: 1 },
      { label: "committed", committed: true, listFails: false, rows: 2 },
      { label: "list fails", committed: true, listFails: true, rows: 1 },
    ];
    for (const { label, committed, listFails, rows } of cases) {
      const fixture = new SweepFixture();
      const view = mountSweeper(fixture);
      const settings = await openSweeper(view);
      expect(fixture.count("list"), label).toBe(1);
      fixture.failNext = uncertain;
      fixture.commitBeforeFailing = committed;
      if (listFails)
        fixture.failNextList = { code: "unavailable", retryable: true };
      const added = "/Users/fixture/elsewhere";
      await view.user.type(settings.getByLabelText("Folder path"), added);
      fireEvent.click(settings.getByRole("button", { name: "Add folder" }));
      await settle();
      expect(fixture.count("add"), label).toBe(1);
      expect(fixture.count("list"), label).toBe(2);
      expect(settings.getByText(uncertainText), label).toBeDefined();
      expect(
        settings.queryByText(
          "The daemon is not reachable. Try again once it is running.",
        ),
        label,
      ).toBeNull();
      expect(settings.queryByText(staleText) !== null, label).toBe(listFails);
      const list = within(
        settings.getByRole("list", { name: "Sweep My Project Folders" }),
      );
      expect(list.getAllByRole("listitem"), label).toHaveLength(rows);
      expect(list.queryByText(added) !== null, label).toBe(
        committed && !listFails,
      );
      view.unmount();
    }
  });
});

// The eight switch catalogue keys (SRS 15.5) with their labels; all default
// ON at revision 0.
const CATALOGUE = [
  { key: "meter.enabled", label: "Measure Agent Usage" },
  { key: "traffic.enabled", label: "Control Build & Test Traffic" },
  { key: "traffic.detect_build", label: "Detect Builds" },
  { key: "traffic.detect_test", label: "Detect Tests" },
  { key: "traffic.detect_lint", label: "Detect Lint & Typecheck" },
  { key: "notifications.cleanup", label: "Cleanup Summary Notifications" },
  { key: "startup.daemon", label: "Start Governor at Login" },
  { key: "startup.desktop", label: "Show ARC in Menu Bar / Tray" },
] as const;

// Phase 4 Lane C (AT-GUI-02, ADR-004, DEC-020, G-09): the switch-only
// Settings destination on the registered bridge commands.
describe("Settings switch-only catalogue (AT-GUI-02)", () => {
  const POLICY_LABELS = [
    "Adaptive Execution Windows",
    "Prioritize Foreground Work",
    "Smooth Job Bursts",
    "Learn Local Workloads",
  ];
  async function openSettings(options: Parameters<typeof mountPhase4>[0] = {}) {
    const view = mountPhase4(options);
    await settle();
    fireEvent.click(
      within(view.getByRole("navigation")).getByRole("button", {
        name: "Settings",
      }),
    );
    await settle();
    const nav = within(view.getByRole("navigation")).getByRole("button", {
      name: "Settings",
    });
    expect(nav.getAttribute("aria-current")).toBe("page");
    const settings = within(view.getByRole("region", { name: "Settings" }));
    return { view, settings };
  }
  const status = (control: HTMLElement) =>
    document.getElementById(
      (control.getAttribute("aria-describedby") ?? "").split(" ")[0] ?? "",
    );

  test("groups every implemented key as a switch in Build/Test/Traffic, Learning, GC order and nothing numeric exists in the UI", async () => {
    const { view, settings } = await openSettings();
    const groups = settings
      .getAllByRole("heading", { level: 3 })
      .map((h) => h.textContent);
    expect(groups).toEqual([
      "Build, Test and Traffic",
      "Learning",
      "GC (Sweeper)",
      "Privacy and System",
      "Always on (locked)",
    ]);
    const switches = settings.getAllByRole("switch");
    // governor.enabled + 4 policy keys + the writable sweeper keys + telemetry
    // + the resource pressure alert switch + the local diagnostics switch
    // + the eight switch catalogue keys.
    expect(switches).toHaveLength(
      1 + 4 + SWEEPER_SWITCHES.length + 1 + 1 + 1 + CATALOGUE.length,
    );
    const names = switches.map((s) => s.getAttribute("aria-labelledby"));
    expect(new Set(names).size).toBe(switches.length);
    for (const label of [
      "Agent Resource Control",
      ...POLICY_LABELS,
      ...SWEEPER_SWITCHES.map((s) => s.label),
      "Share Anonymous Usage Statistics",
      "Resource Pressure Alerts",
      "Keep Local Diagnostics",
      ...CATALOGUE.map((c) => c.label),
    ])
      expect(settings.getByRole("switch", { name: label })).toBeDefined();
    // Every policy key was read through policy_switch_get, never sweep.
    expect(
      view.learning.calls
        .filter((c) => c.command === "policy_switch_get")
        .map((c) => (c.args as { key: string }).key)
        .sort(),
    ).toEqual(
      [
        "diagnostics.local",
        "learning.enabled",
        "notifications.critical_pressure",
        "traffic.adaptive",
        "traffic.foreground_priority",
        "traffic.start_rate_control",
        ...CATALOGUE.map((c) => c.key),
      ].sort(),
    );
    // ADR-004 / DEC-020: no CPU%, TTL, window or GB input anywhere, hidden
    // destinations included.
    for (const role of ["spinbutton", "slider"] as const)
      expect(view.queryAllByRole(role, { hidden: true })).toHaveLength(0);
    expect(
      document.querySelectorAll(
        'input[type="number"], input[type="range"], [role="spinbutton"], [role="slider"]',
      ),
    ).toHaveLength(0);
    expect(settings.queryAllByRole("textbox")).toHaveLength(0);
    expect(settings.queryAllByRole("combobox")).toHaveLength(0);
    // The locked safety policies are text, never controls.
    const locked = within(
      settings.getByRole("list", { name: "Always on (locked)" }),
    );
    const rules = locked.getAllByRole("listitem");
    expect(rules).toHaveLength(5);
    for (const rule of rules) {
      expect(rule.textContent).toEndWith("Always on (locked)");
      expect(within(rule).queryAllByRole("switch")).toHaveLength(0);
    }
  });

  // The eight switch catalogue keys are confirmed switches on
  // policy_switch_get/set: acknowledgement, rollback, dependent help lines
  // and no input other than a switch.
  describe("switch catalogue keys", () => {
    const LOGIN_ITEM_CAUSES: [string, string][] = [
      [
        "LOGIN_ITEM_REFUSED",
        "Not changed: macOS (launchctl) refused to change this login item. Nothing was changed.",
      ],
      [
        "LOGIN_ITEM_UNAVAILABLE",
        "Not changed: ARC could not reach launchctl or the login item is not installed. Run arcctl setup status. Nothing was changed.",
      ],
    ];
    const reply = (
      learning: LearningFixture,
      status: "COMMITTED" | "CONFLICT" | "REJECTED",
      reason: string | null,
      daemon?: { enabled: boolean; revision: number },
    ) =>
      learning.setReplies.push((request) => {
        if (daemon) learning.switches.set(request.key, daemon);
        else if (status === "COMMITTED")
          learning.switches.set(request.key, {
            enabled: request.enabled,
            revision: learning.state(request.key).revision + 1,
          });
        return {
          data:
            status === "COMMITTED"
              ? {
                  status,
                  mutation_id: request.mutation_id,
                  switch: learning.state(request.key),
                  changed: true,
                  replayed: false,
                }
              : {
                  status,
                  mutation_id: request.mutation_id,
                  switch: learning.state(request.key),
                  reason,
                },
          received_at_ms: T,
        };
      });

    test.each(CATALOGUE)(
      "$key is a switch with its label, changes only after the daemon acknowledges it, rolls back with its cause, and never opens the Sweeper notice",
      async ({ key, label }) => {
        const learning = new LearningFixture();
        const { settings, view } = await openSettings({
          learning,
          acknowledged: false,
        });
        const causes = SWEEPER_SWITCH_MESSAGES.causes;
        const control = settings.getByRole("switch", { name: label });
        expect(control.getAttribute("aria-checked")).toBe("true");
        expect(status(control)?.textContent).toBe("On");
        expect(status(control)?.getAttribute("role")).toBe("status");

        // Ack-then-commit: busy with the confirmed value until COMMITTED.
        const answer = deferred<unknown>();
        learning.setReplies.push((request) =>
          answer.promise.then(() => {
            learning.switches.set(request.key, { enabled: false, revision: 1 });
            return {
              data: {
                status: "COMMITTED",
                mutation_id: request.mutation_id,
                switch: learning.state(request.key),
                changed: true,
                replayed: false,
              },
              received_at_ms: T,
            };
          }),
        );
        await view.user.click(control);
        await settle();
        expect(control.getAttribute("aria-busy")).toBe("true");
        expect(control.getAttribute("aria-checked")).toBe("true");
        expect(status(control)?.textContent).toBe("Applying…");
        expect(learning.sets()).toEqual([
          expect.objectContaining({
            key,
            enabled: false,
            expected_revision: 0,
          }),
        ]);
        await act(async () => answer.resolve(undefined));
        await settle();
        expect(control.getAttribute("aria-busy")).toBe("false");
        expect(control.getAttribute("aria-checked")).toBe("false");
        expect(status(control)?.textContent).toBe("Off");

        // Rollback: a REJECTED reply carries the unchanged stored switch
        // (still OFF at revision 1) and its cause.
        const refusals: [string, string][] = [
          ["RECEIPT_CAPACITY", causes.RECEIPT_CAPACITY],
          ...(key.startsWith("startup.") ? LOGIN_ITEM_CAUSES : []),
        ];
        for (const [reason, cause] of refusals) {
          reply(learning, "REJECTED", reason);
          await view.user.click(control);
          await settle();
          expect(control.getAttribute("aria-busy")).toBe("false");
          expect(control.getAttribute("aria-checked")).toBe("false");
          expect(status(control)?.getAttribute("role")).toBe("status");
          expect(status(control)?.textContent).toBe(cause);
          expect(learning.sets().at(-1)).toEqual(
            expect.objectContaining({
              key,
              enabled: true,
              expected_revision: 1,
            }),
          );
        }

        // A CONFLICT restores the daemon's committed switch from the reply.
        reply(learning, "CONFLICT", "REVISION_CONFLICT", {
          enabled: true,
          revision: 4,
        });
        await view.user.click(control);
        await settle();
        expect(control.getAttribute("aria-checked")).toBe("true");
        expect(status(control)?.textContent).toBe(causes.REVISION_CONFLICT);
        // The next write carries the daemon's revision.
        reply(learning, "COMMITTED", null);
        await view.user.click(control);
        await settle();
        expect(learning.sets().at(-1)).toEqual(
          expect.objectContaining({
            key,
            enabled: false,
            expected_revision: 4,
          }),
        );
        expect(control.getAttribute("aria-checked")).toBe("false");

        // Not a Sweeper key: no first-run notice and no sweep write.
        expect(
          settings.queryByText(SWEEPER_SWITCH_MESSAGES.noticeTitle),
        ).toBeNull();
        expect(view.sweep.sets()).toHaveLength(0);
      },
    );

    test("Settings has only switches: no textbox, spinbutton, combobox or slider, no unavailable text, and the locked policies stay text", async () => {
      const { settings, view } = await openSettings();
      for (const role of [
        "textbox",
        "spinbutton",
        "combobox",
        "slider",
      ] as const)
        expect(settings.queryAllByRole(role, { hidden: true })).toHaveLength(0);
      for (const role of ["spinbutton", "slider"] as const)
        expect(view.queryAllByRole(role, { hidden: true })).toHaveLength(0);
      expect(settings.queryByText(/Not available in this version/)).toBeNull();
      const locked = within(
        settings.getByRole("list", { name: "Always on (locked)" }),
      );
      for (const rule of SWEEPER_SWITCH_MESSAGES.locked) {
        const item = locked.getByText(`${rule} — Always on (locked)`);
        expect(item.closest("[role=switch]")).toBeNull();
        expect(within(item).queryAllByRole("switch")).toHaveLength(0);
      }
      expect(locked.queryAllByRole("switch")).toHaveLength(0);
      expect(settings.queryByRole("switch", { name: /Always on/ })).toBeNull();
    });

    test("with every catalogue key committed OFF the locked policies stay locked text and no numeric input appears", async () => {
      const learning = new LearningFixture();
      for (const { key } of CATALOGUE)
        learning.switches.set(key, { enabled: false, revision: 1 });
      const { settings, view } = await openSettings({ learning });
      for (const { label } of CATALOGUE)
        expect(
          settings
            .getByRole("switch", { name: label })
            .getAttribute("aria-checked"),
        ).toBe("false");
      for (const role of [
        "textbox",
        "spinbutton",
        "combobox",
        "slider",
      ] as const)
        expect(settings.queryAllByRole(role, { hidden: true })).toHaveLength(0);
      for (const role of ["spinbutton", "slider"] as const)
        expect(view.queryAllByRole(role, { hidden: true })).toHaveLength(0);
      const locked = within(
        settings.getByRole("list", { name: "Always on (locked)" }),
      );
      for (const rule of SWEEPER_SWITCH_MESSAGES.locked) {
        const item = locked.getByText(`${rule} — Always on (locked)`);
        expect(item.closest("[role=switch]")).toBeNull();
      }
      expect(locked.queryAllByRole("switch")).toHaveLength(0);
    });

    test("the dependent help lines show only while their parent switch is committed OFF, and the always-on help lines always show", async () => {
      const learning = new LearningFixture();
      const { settings, view } = await openSettings({ learning });
      const detectHelp = "No effect while Build & Test Traffic control is off";
      const trafficHelp =
        "Commands run unchanged without queueing. Cleanup keeps running. To pause everything, use Agent Resource Control.";
      const learningHelp = "Paused while usage measurement is off";
      const always = [
        "Off: ARC's window and menu bar icon will not open at login. The app that is open now stays open.",
        "Off: the Governor will not start at login. It keeps running until you log out.",
        "Off: ARC records no cleanup summary; cleanup counters still update. On: a summary of each cleanup that deleted something is shown in ARC.",
        "Off: ARC stops recording usage; data already recorded is kept. Resource protection keeps running.",
      ];
      const expectHelp = (shown: {
        detect: boolean;
        traffic: boolean;
        learning: boolean;
      }) => {
        expect(settings.queryAllByText(detectHelp)).toHaveLength(
          shown.detect ? 3 : 0,
        );
        expect(settings.queryAllByText(trafficHelp)).toHaveLength(
          shown.traffic ? 1 : 0,
        );
        expect(settings.queryAllByText(learningHelp)).toHaveLength(
          shown.learning ? 1 : 0,
        );
        for (const line of always)
          expect(settings.getAllByText(line)).toHaveLength(1);
      };
      const toggle = async (label: string) => {
        await view.user.click(settings.getByRole("switch", { name: label }));
        await settle();
      };
      expectHelp({ detect: false, traffic: false, learning: false });

      // A detector OFF is not its parent: nothing appears.
      await toggle("Detect Builds");
      expectHelp({ detect: false, traffic: false, learning: false });
      await toggle("Detect Builds");

      // Build & Test Traffic control OFF shows the three detector lines and
      // its own explanation; ON hides them again.
      await toggle("Control Build & Test Traffic");
      expect(
        settings
          .getByRole("switch", { name: "Control Build & Test Traffic" })
          .getAttribute("aria-checked"),
      ).toBe("false");
      expectHelp({ detect: true, traffic: true, learning: false });
      for (const label of [
        "Detect Builds",
        "Detect Tests",
        "Detect Lint & Typecheck",
      ])
        expect(
          settings
            .getByRole("switch", { name: label })
            .getAttribute("aria-describedby"),
        ).toContain(" ");
      await toggle("Control Build & Test Traffic");
      expectHelp({ detect: false, traffic: false, learning: false });

      // Usage measurement OFF pauses learning and says so.
      await toggle("Measure Agent Usage");
      expectHelp({ detect: false, traffic: false, learning: true });
      expect(
        settings
          .getByRole("switch", { name: "Learn Local Workloads" })
          .getAttribute("aria-describedby"),
      ).toContain(" ");
      await toggle("Measure Agent Usage");
      expectHelp({ detect: false, traffic: false, learning: false });
    });
  });

  test("Learning OFF is shown only after the acknowledgement, is busy while pending and pauses adaptive windows", async () => {
    const learning = new LearningFixture();
    const answer = deferred<unknown>();
    learning.setReplies.push((request) =>
      answer.promise.then(() => {
        learning.switches.set(request.key, { enabled: false, revision: 1 });
        return {
          data: {
            status: "COMMITTED",
            mutation_id: request.mutation_id,
            switch: learning.state(request.key),
            changed: true,
            replayed: false,
          },
          received_at_ms: T,
        };
      }),
    );
    const { settings, view } = await openSettings({ learning });
    const control = settings.getByRole("switch", {
      name: "Learn Local Workloads",
    });
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(
      settings.queryByText("Adaptive windows paused while learning is off"),
    ).toBeNull();
    await view.user.click(control);
    await settle();
    expect(control.getAttribute("aria-busy")).toBe("true");
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(status(control)?.textContent).toBe("Applying…");
    expect(learning.sets()).toEqual([
      expect.objectContaining({
        key: "learning.enabled",
        enabled: false,
        expected_revision: 0,
      }),
    ]);
    await act(async () => answer.resolve(undefined));
    await settle();
    expect(control.getAttribute("aria-busy")).toBe("false");
    expect(control.getAttribute("aria-checked")).toBe("false");
    expect(status(control)?.getAttribute("role")).toBe("status");
    expect(status(control)?.textContent).toBe("Off");
    const adaptive = settings.getByRole("switch", {
      name: "Adaptive Execution Windows",
    });
    expect(adaptive.getAttribute("aria-describedby")).toContain(" ");
    expect(
      settings.getByText("Adaptive windows paused while learning is off"),
    ).toBeDefined();
  });

  test("Prioritize Foreground Work is a working switch: OFF and back ON are acknowledged, a refusal rolls back, and learning OFF shows its default-headroom line", async () => {
    const learning = new LearningFixture();
    const { settings, view } = await openSettings({ learning });
    const name = "Prioritize Foreground Work";
    const control = settings.getByRole("switch", { name });
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(status(control)?.textContent).toBe("On");
    // No confirmation dialog or warning: OFF is one equal action.
    expect(view.queryByRole("dialog")).toBeNull();
    expect(view.queryByRole("alertdialog")).toBeNull();
    expect(
      settings.queryByText(
        "Foreground preference uses its default headroom while learning is off",
      ),
    ).toBeNull();

    // OFF: shown only after the daemon acknowledges it (SRS 15.7).
    const answer = deferred<unknown>();
    learning.setReplies.push((request) =>
      answer.promise.then(() => {
        learning.switches.set(request.key, { enabled: false, revision: 1 });
        return {
          data: {
            status: "COMMITTED",
            mutation_id: request.mutation_id,
            switch: learning.state(request.key),
            changed: true,
            replayed: false,
          },
          received_at_ms: T,
        };
      }),
    );
    await view.user.click(control);
    await settle();
    expect(control.getAttribute("aria-busy")).toBe("true");
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(status(control)?.textContent).toBe("Applying…");
    expect(view.queryByRole("dialog")).toBeNull();
    expect(learning.sets()).toEqual([
      expect.objectContaining({
        key: "traffic.foreground_priority",
        enabled: false,
        expected_revision: 0,
      }),
    ]);
    await act(async () => answer.resolve(undefined));
    await settle();
    expect(control.getAttribute("aria-busy")).toBe("false");
    expect(control.getAttribute("aria-checked")).toBe("false");
    expect(status(control)?.textContent).toBe("Off");

    // ON again with the next expected revision.
    await view.user.click(control);
    await settle();
    expect(learning.sets()[1]).toEqual(
      expect.objectContaining({
        key: "traffic.foreground_priority",
        enabled: true,
        expected_revision: 1,
      }),
    );
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(status(control)?.textContent).toBe("On");

    // A refused change rolls back to the confirmed value with its cause.
    learning.setReplies.push((request) => ({
      data: {
        status: "REJECTED",
        mutation_id: request.mutation_id,
        switch: learning.state(request.key),
        reason: "REVISION_EXHAUSTED",
      },
      received_at_ms: T,
    }));
    await view.user.click(control);
    await settle();
    expect(learning.sets()).toHaveLength(3);
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(status(control)?.textContent).toBe(
      "Not changed: ARC can no longer record changes to this switch. Nothing was changed.",
    );

    // Learning OFF keeps the switch working and explains the headroom.
    await view.user.click(
      settings.getByRole("switch", { name: "Learn Local Workloads" }),
    );
    await settle();
    expect(
      settings.getByText(
        "Foreground preference uses its default headroom while learning is off",
      ),
    ).toBeDefined();
    expect(control.getAttribute("aria-describedby")).toContain(" ");
  });

  // notifications.critical_pressure (SRS 15.5 L2154, 15.7): a confirmed
  // switch on policy_switch_get/set, label Resource Pressure Alerts.
  describe("Resource Pressure Alerts switch", () => {
    const KEY = "notifications.critical_pressure";
    const NAME = "Resource Pressure Alerts";

    test("renders as a switch with the confirmed value and the OFF help, never as unavailable text", async () => {
      const { settings, view } = await openSettings();
      const control = settings.getByRole("switch", { name: NAME });
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.textContent).toBe("On");
      expect(
        settings.queryByText(`${NAME} — Not available in this version`),
      ).toBeNull();
      expect(
        settings.getByText(/Off: ARC records no resource pressure alert/),
      ).toBeDefined();
      expect(control.getAttribute("aria-describedby")).toContain(" ");
      expect(
        view.learning.calls.filter(
          (c) =>
            c.command === "policy_switch_get" &&
            (c.args as { key: string }).key === KEY,
        ),
      ).toHaveLength(1);
    });

    test("ON to OFF is shown only after the daemon acknowledges it", async () => {
      const learning = new LearningFixture();
      const answer = deferred<unknown>();
      learning.setReplies.push((request) =>
        answer.promise.then(() => {
          learning.switches.set(request.key, { enabled: false, revision: 1 });
          return {
            data: {
              status: "COMMITTED",
              mutation_id: request.mutation_id,
              switch: learning.state(request.key),
              changed: true,
              replayed: false,
            },
            received_at_ms: T,
          };
        }),
      );
      const { settings, view } = await openSettings({ learning });
      const control = settings.getByRole("switch", { name: NAME });
      await view.user.click(control);
      await settle();
      // Pending: the confirmed value stays, marked busy and blocked.
      expect(control.getAttribute("aria-busy")).toBe("true");
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.textContent).toBe("Applying…");
      expect(learning.sets()).toEqual([
        expect.objectContaining({
          key: KEY,
          enabled: false,
          expected_revision: 0,
        }),
      ]);
      await act(async () => answer.resolve(undefined));
      await settle();
      expect(control.getAttribute("aria-busy")).toBe("false");
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(status(control)?.getAttribute("role")).toBe("status");
      expect(status(control)?.textContent).toBe("Off");
      // Only this key changed: the other policy switches keep their value.
      for (const label of POLICY_LABELS)
        expect(
          settings
            .getByRole("switch", { name: label })
            .getAttribute("aria-checked"),
        ).toBe("true");
    });

    test("a refusal rolls back to the confirmed value with its cause and offers no retry that cannot succeed", async () => {
      const learning = new LearningFixture();
      learning.setReplies.push((request) => ({
        data: {
          status: "REJECTED",
          mutation_id: request.mutation_id,
          switch: learning.state(request.key),
          reason: "REVISION_EXHAUSTED",
        },
        received_at_ms: T,
      }));
      const { settings, view } = await openSettings({ learning });
      const control = settings.getByRole("switch", { name: NAME });
      await view.user.click(control);
      await settle();
      expect(learning.sets()).toHaveLength(1);
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.getAttribute("role")).toBe("status");
      expect(status(control)?.textContent).toBe(
        "Not changed: ARC can no longer record changes to this switch. Nothing was changed.",
      );
      expect(control.getAttribute("aria-disabled")).toBe("true");
      await view.user.click(control);
      await settle();
      expect(learning.sets()).toHaveLength(1);
    });

    test("a conflict shows the daemon's committed value and its cause", async () => {
      const learning = new LearningFixture();
      learning.setReplies.push((request) => ({
        data: {
          status: "CONFLICT",
          mutation_id: request.mutation_id,
          switch: { key: KEY, enabled: false, revision: 4, updated_at_ms: T },
          reason: "REVISION_CONFLICT",
        },
        received_at_ms: T,
      }));
      const { settings, view } = await openSettings({ learning });
      const control = settings.getByRole("switch", { name: NAME });
      await view.user.click(control);
      await settle();
      // The change made elsewhere is what the daemon confirmed.
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(status(control)?.textContent).toBe(
        "Not changed: this switch was changed elsewhere (for example arcctl). Showing the current setting.",
      );
    });

    test("a lost acknowledgement keeps the confirmed value and reports an unknown outcome after one read-back", async () => {
      const learning = new LearningFixture();
      learning.setReplies.push(() => {
        throw { code: "uncertain", retryable: false };
      });
      const { settings, view } = await openSettings({ learning });
      const control = settings.getByRole("switch", { name: NAME });
      await view.user.click(control);
      await settle();
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.textContent).toBe(
        "Outcome unknown: ARC could not confirm the change. Showing the setting read again from ARC.",
      );
      expect(learning.sets()).toHaveLength(1);
    });
  });

  // diagnostics.local (SRS 15.5 L2155, 15.7): a confirmed switch on
  // policy_switch_get/set, label Keep Local Diagnostics, with the help text
  // that says what ON and OFF do.
  describe("Keep Local Diagnostics switch", () => {
    const KEY = "diagnostics.local";
    const NAME = "Keep Local Diagnostics";

    test("renders ON from the daemon with its ON/OFF help, never as unavailable text", async () => {
      const { settings, view } = await openSettings();
      const control = settings.getByRole("switch", { name: NAME });
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.textContent).toBe("On");
      expect(
        settings.queryByText(`${NAME} — Not available in this version`),
      ).toBeNull();
      expect(
        settings.getByText(
          "Off: ARC writes no new diagnostics entry; entries already kept are not deleted. On: ARC keeps a small redacted log of errors and refused operations in the ARC data folder on this Mac. Nothing is sent.",
        ),
      ).toBeDefined();
      expect(control.getAttribute("aria-describedby")).toContain(" ");
      expect(
        view.learning.calls.filter(
          (c) =>
            c.command === "policy_switch_get" &&
            (c.args as { key: string }).key === KEY,
        ),
      ).toHaveLength(1);
    });

    test("ON to OFF is shown only after the daemon acknowledges it, with one compare-and-set write", async () => {
      const learning = new LearningFixture();
      const answer = deferred<unknown>();
      learning.setReplies.push((request) =>
        answer.promise.then(() => {
          learning.switches.set(request.key, { enabled: false, revision: 1 });
          return {
            data: {
              status: "COMMITTED",
              mutation_id: request.mutation_id,
              switch: learning.state(request.key),
              changed: true,
              replayed: false,
            },
            received_at_ms: T,
          };
        }),
      );
      const { settings, view } = await openSettings({ learning });
      const control = settings.getByRole("switch", { name: NAME });
      await view.user.click(control);
      await settle();
      expect(control.getAttribute("aria-busy")).toBe("true");
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.textContent).toBe("Applying…");
      expect(learning.sets()).toEqual([
        expect.objectContaining({
          key: KEY,
          enabled: false,
          expected_revision: 0,
        }),
      ]);
      await act(async () => answer.resolve(undefined));
      await settle();
      expect(control.getAttribute("aria-busy")).toBe("false");
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(status(control)?.textContent).toBe("Off");
      expect(learning.sets()).toHaveLength(1);
      expect(
        settings
          .getByRole("switch", { name: "Resource Pressure Alerts" })
          .getAttribute("aria-checked"),
      ).toBe("true");
    });

    test("a stale revision rolls back to the daemon's committed value with its cause", async () => {
      const learning = new LearningFixture();
      learning.setReplies.push((request) => ({
        data: {
          status: "CONFLICT",
          mutation_id: request.mutation_id,
          switch: { key: KEY, enabled: true, revision: 2, updated_at_ms: T },
          reason: "REVISION_CONFLICT",
        },
        received_at_ms: T,
      }));
      const { settings, view } = await openSettings({ learning });
      const control = settings.getByRole("switch", { name: NAME });
      await view.user.click(control);
      await settle();
      expect(learning.sets()).toEqual([
        expect.objectContaining({ key: KEY, enabled: false }),
      ]);
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.getAttribute("role")).toBe("status");
      expect(status(control)?.textContent).toBe(
        "Not changed: this switch was changed elsewhere (for example arcctl). Showing the current setting.",
      );
    });

    test("a refusal restores the confirmed value and offers no retry that cannot succeed", async () => {
      const learning = new LearningFixture();
      learning.setReplies.push((request) => ({
        data: {
          status: "REJECTED",
          mutation_id: request.mutation_id,
          switch: learning.state(request.key),
          reason: "REVISION_EXHAUSTED",
        },
        received_at_ms: T,
      }));
      const { settings, view } = await openSettings({ learning });
      const control = settings.getByRole("switch", { name: NAME });
      await view.user.click(control);
      await settle();
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(status(control)?.textContent).toBe(
        "Not changed: ARC can no longer record changes to this switch. Nothing was changed.",
      );
      expect(control.getAttribute("aria-disabled")).toBe("true");
      await view.user.click(control);
      await settle();
      expect(learning.sets()).toHaveLength(1);
    });
  });

  test("a refused acknowledgement restores the confirmed value and announces the cause", async () => {
    const learning = new LearningFixture();
    learning.setReplies.push((request) => ({
      data: {
        status: "REJECTED",
        mutation_id: request.mutation_id,
        switch: learning.state(request.key),
        reason: "REVISION_EXHAUSTED",
      },
      received_at_ms: T,
    }));
    const { settings, view } = await openSettings({ learning });
    const control = settings.getByRole("switch", {
      name: "Adaptive Execution Windows",
    });
    await view.user.click(control);
    await settle();
    expect(learning.sets()).toHaveLength(1);
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(status(control)?.getAttribute("role")).toBe("status");
    expect(status(control)?.textContent).toBe(
      "Not changed: ARC can no longer record changes to this switch. Nothing was changed.",
    );
    // No retry that cannot succeed is offered or sent.
    expect(control.getAttribute("aria-disabled")).toBe("true");
    await view.user.click(control);
    await settle();
    expect(learning.sets()).toHaveLength(1);
  });

  test.each(["success", "failure"] as const)(
    "a stale Settings refresh %s cannot replace a newer switch acknowledgement",
    async (outcome) => {
      const learning = new LearningFixture();
      const { settings, view } = await openSettings({ learning });
      const key = "learning.enabled";
      const before = learning.state(key);
      const refresh = deferred<unknown>();
      const navigation = within(view.getByRole("navigation"));
      fireEvent.click(
        navigation.getByRole("button", { name: "About / Credits" }),
      );
      learning.getReplies.set(key, () => refresh.promise);
      fireEvent.click(navigation.getByRole("button", { name: "Settings" }));
      await settle();
      expect(learning.getReplies.has(key)).toBe(false);

      const control = settings.getByRole("switch", {
        name: "Learn Local Workloads",
      });
      expect(control.getAttribute("aria-checked")).toBe("true");
      fireEvent.click(control);
      await settle();
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(status(control)?.textContent).toBe("Off");

      await act(async () => {
        if (outcome === "success")
          refresh.resolve({ data: { switch: before }, received_at_ms: T });
        else refresh.reject({ code: "unavailable", retryable: true });
      });
      await settle();
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(control.getAttribute("aria-disabled")).toBe("false");
      expect(status(control)?.textContent).toBe("Off");
      fireEvent.click(control);
      await settle();
      expect(
        learning.sets().map(({ expected_revision }) => expected_revision),
      ).toEqual([0, 1]);
    },
  );

  test.each(["success", "failure"] as const)(
    "reopening Settings discards an in-flight refresh %s from the previous visit",
    async (outcome) => {
      const learning = new LearningFixture();
      const view = mountPhase4({ learning });
      await settle();
      const key = "learning.enabled";
      const name = "Learn Local Workloads";
      const before = learning.state(key);
      const oldRead = deferred<unknown>();
      const freshRead = deferred<unknown>();
      const navigation = within(view.getByRole("navigation"));
      const open = () =>
        fireEvent.click(navigation.getByRole("button", { name: "Settings" }));
      learning.getReplies.set(key, () => oldRead.promise);
      open();
      await settle();
      expect(learning.getReplies.has(key)).toBe(false);

      fireEvent.click(
        navigation.getByRole("button", { name: "About / Credits" }),
      );
      learning.switches.set(key, { enabled: false, revision: 1 });
      learning.getReplies.set(key, () => freshRead.promise);
      open();
      await settle();
      expect(learning.getReplies.has(key)).toBe(true);

      await act(async () => {
        if (outcome === "success")
          oldRead.resolve({ data: { switch: before }, received_at_ms: T });
        else oldRead.reject({ code: "unavailable", retryable: true });
      });
      await settle();
      expect(learning.getReplies.has(key)).toBe(false);
      expect(view.queryByRole("switch", { name })).toBeNull();
      const settings = within(view.getByRole("region", { name: "Settings" }));
      const row = settings.getByText(name).closest("li");
      if (!row) throw new Error("Missing Learning switch row");
      expect(within(row).getByRole("status").textContent).toBe("Checking…");

      await act(async () => {
        freshRead.resolve({
          data: { switch: learning.state(key) },
          received_at_ms: T,
        });
      });
      const control = view.getByRole("switch", { name });
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(status(control)?.textContent).toBe("Off");
      expect(learning.sets()).toHaveLength(0);
    },
  );

  test.each(["success", "failure"] as const)(
    "reopening Settings replaces an in-flight mutation readback %s with a fresh read",
    async (outcome) => {
      const learning = new LearningFixture();
      const { settings, view } = await openSettings({ learning });
      const key = "learning.enabled";
      const control = settings.getByRole("switch", {
        name: "Learn Local Workloads",
      });
      const oldReadback = deferred<unknown>();
      learning.setReplies.push((request) => {
        learning.switches.set(key, { enabled: request.enabled, revision: 1 });
        throw { code: "uncertain", retryable: false };
      });
      learning.getReplies.set(key, () => oldReadback.promise);
      fireEvent.click(control);
      await settle();
      expect(learning.getReplies.has(key)).toBe(false);
      expect(control.getAttribute("aria-busy")).toBe("true");
      const before = learning.state(key);

      const navigation = within(view.getByRole("navigation"));
      fireEvent.click(
        navigation.getByRole("button", { name: "About / Credits" }),
      );
      learning.switches.set(key, { enabled: true, revision: 2 });
      const freshRead = deferred<unknown>();
      learning.getReplies.set(key, () => freshRead.promise);
      fireEvent.click(navigation.getByRole("button", { name: "Settings" }));
      await settle();
      expect(learning.getReplies.has(key)).toBe(true);

      await act(async () => {
        if (outcome === "success")
          oldReadback.resolve({ data: { switch: before }, received_at_ms: T });
        else oldReadback.reject({ code: "unavailable", retryable: true });
      });
      await settle();
      expect(learning.getReplies.has(key)).toBe(false);
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(control.getAttribute("aria-busy")).toBe("false");
      expect(control.getAttribute("aria-disabled")).toBe("true");
      expect(learning.sets()).toEqual([
        expect.objectContaining({ key, enabled: false, expected_revision: 0 }),
      ]);

      await act(async () => {
        freshRead.resolve({
          data: { switch: learning.state(key) },
          received_at_ms: T,
        });
      });
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(control.getAttribute("aria-disabled")).toBe("false");
      expect(status(control)?.textContent).toContain(
        "Showing the setting read again",
      );
      fireEvent.click(control);
      await settle();
      expect(
        learning.sets().map((request) => request.expected_revision),
      ).toEqual([0, 2]);
    },
  );

  test.each(["before", "after"] as const)(
    "a startup opt-out updates open Settings when its refresh completes %s the acknowledgement",
    async (order) => {
      const { settings, view } = await openSettings({ acknowledged: false });
      const key = "telemetry.enabled";
      const before = view.sweep.state(key);
      const refresh = deferred<unknown>();
      const navigation = within(view.getByRole("navigation"));
      fireEvent.click(
        navigation.getByRole("button", { name: "About / Credits" }),
      );
      view.sweep.getReplies.set(key, () => refresh.promise);
      fireEvent.click(navigation.getByRole("button", { name: "Settings" }));
      await settle();
      expect(view.sweep.getReplies.has(key)).toBe(false);

      const finishRefresh = () =>
        act(async () => {
          refresh.resolve({ data: { switch: before }, received_at_ms: T });
        });
      if (order === "before") await finishRefresh();
      const name = "Share Anonymous Usage Statistics";
      const control = settings.getByRole("switch", { name });
      const startup = within(view.getByRole("region", { name }));
      expect(control.getAttribute("aria-checked")).toBe("true");

      fireEvent.click(
        startup.getByRole("button", { name: "Turn off sharing" }),
      );
      await settle();
      expect(view.sweep.sets().map(({ args }) => args)).toEqual([
        {
          request: expect.objectContaining({
            key,
            enabled: false,
            expected_revision: 0,
          }),
        },
      ]);
      expect(view.queryByRole("region", { name })).toBeNull();
      expect(control.getAttribute("aria-checked")).toBe("false");
      if (order === "after") await finishRefresh();
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(status(control)?.textContent).toBe("Off");
    },
  );

  test("Settings recovers from a held native read permit and keeps startup opt-out usable", async () => {
    const permit = new NativeSwitchPermit();
    const view = mountPhase4({
      learning: new LearningFixture(permit),
      sweep: new SweepSwitchFixture(permit),
      acknowledged: false,
    });
    await settle();
    const name = "Share Anonymous Usage Statistics";
    const startup = within(view.getByRole("region", { name }));
    const off = startup.getByRole("button", { name: "Turn off sharing" });
    const release = permit.hold();
    try {
      fireEvent.click(view.getByRole("button", { name: "Settings" }));
      await settle();
      expect(permit.busyReads).toBe(1);
      const settings = within(view.getByRole("region", { name: "Settings" }));
      expect(
        settings.queryByRole("switch", { name: "Learn Local Workloads" }),
      ).toBeNull();
      expect(
        settings.getByRole("switch", { name }).getAttribute("aria-checked"),
      ).toBe("true");
      expect((off as HTMLButtonElement).disabled).toBe(false);
      fireEvent.click(off);
      await settle();
      expect(permit.rejectedWrites).toBe(1);
      expect(view.sweep.sets()).toHaveLength(0);
      expect((off as HTMLButtonElement).disabled).toBe(false);
      view.sweep.switches.set("telemetry.enabled", {
        enabled: true,
        revision: 1,
      });
    } finally {
      release();
    }
    await advance(view.clock, 100);
    await settle();
    const settings = within(view.getByRole("region", { name: "Settings" }));
    const switches = settings.getAllByRole("switch");
    // ... + telemetry + pressure alerts + local diagnostics + the catalogue.
    expect(switches).toHaveLength(
      1 + 4 + SWEEPER_SWITCHES.length + 1 + 1 + 1 + CATALOGUE.length,
    );
    expect(
      switches.every(
        (control) => control.getAttribute("aria-disabled") !== "true",
      ),
    ).toBe(true);
    expect(permit.busyReads).toBe(1);
    expect(view.sweep.sets()).toHaveLength(0);

    fireEvent.click(off);
    await settle();
    expect(view.sweep.sets().map(({ args }) => args)).toEqual([
      {
        request: expect.objectContaining({
          key: "telemetry.enabled",
          enabled: false,
          expected_revision: 1,
        }),
      },
    ]);
    expect(
      settings.getByRole("switch", { name }).getAttribute("aria-checked"),
    ).toBe("false");
    expect(view.queryByRole("region", { name })).toBeNull();
  });

  test.each(["obsolete", "unavailable"] as const)(
    "a Busy switch readback retires when %s and reopening reads the daemon without replaying the write",
    async (outcome) => {
      const learning = new LearningFixture();
      const { settings, view } = await openSettings({ learning });
      const key = "learning.enabled";
      const control = settings.getByRole("switch", {
        name: "Learn Local Workloads",
      });
      const navigation = within(view.getByRole("navigation"));
      const unavailable = () => {
        throw { code: "unavailable", retryable: true };
      };
      const reads = () =>
        learning.calls.filter(
          (call) =>
            call.command === "policy_switch_get" &&
            (call.args as { key: string }).key === key,
        ).length;
      const before = reads();
      learning.setReplies.push((request) => {
        learning.switches.set(key, { enabled: request.enabled, revision: 1 });
        throw { code: "uncertain", retryable: false };
      });
      learning.getReplies.set(key, () => {
        learning.getReplies.set(key, unavailable);
        throw { code: "busy", retryable: true };
      });

      fireEvent.click(control);
      await settle();
      expect(reads()).toBe(before + 1);
      expect(control.getAttribute("aria-busy")).toBe("true");
      expect(control.getAttribute("aria-checked")).toBe("true");
      const close = () =>
        fireEvent.click(
          navigation.getByRole("button", { name: "About / Credits" }),
        );
      if (outcome === "obsolete") close();
      await advance(view.clock, 100);
      await settle();
      if (outcome === "obsolete") {
        expect(reads()).toBe(before + 1);
        expect(learning.getReplies.get(key)).toBe(unavailable);
        learning.getReplies.delete(key);
      } else {
        expect(reads()).toBe(before + 2);
        expect(control.getAttribute("aria-busy")).toBe("false");
        expect(control.getAttribute("aria-disabled")).toBe("true");
        expect(status(control)?.textContent).toContain(
          "the setting could not be read again",
        );
        close();
      }
      fireEvent.click(navigation.getByRole("button", { name: "Settings" }));
      await settle();
      expect(control.getAttribute("aria-busy")).toBe("false");
      expect(control.getAttribute("aria-disabled")).toBe("false");
      expect(control.getAttribute("aria-checked")).toBe("false");
      expect(status(control)?.textContent).toContain(
        "Showing the setting read again",
      );
      expect(learning.sets()).toEqual([
        expect.objectContaining({ key, enabled: false, expected_revision: 0 }),
      ]);
    },
  );

  test("Auto Sweep ON before the first-run acknowledgement sends nothing; Settings and Sweeper share the confirmed row", async () => {
    const sweep = new SweepSwitchFixture();
    sweep.switches.set("sweeper.enabled", { enabled: false, revision: 3 });
    const { settings, view } = await openSettings({
      sweep,
      acknowledged: false,
    });
    const control = settings.getByRole("switch", {
      name: "Auto Sweep Development Junk",
    });
    expect(control.getAttribute("aria-checked")).toBe("false");
    await view.user.click(control);
    await settle();
    expect(sweep.sets()).toHaveLength(0);
    await view.user.click(settings.getByRole("button", { name: "Keep off" }));
    await settle();
    expect(sweep.sets()).toHaveLength(0);
    expect(control.getAttribute("aria-checked")).toBe("false");
    await view.user.click(control);
    await settle();
    await view.user.click(settings.getByRole("button", { name: "Turn on" }));
    await settle();
    expect(sweep.sets()).toHaveLength(1);
    expect(sweep.sets()[0]?.args).toEqual({
      request: expect.objectContaining({
        key: "sweeper.enabled",
        enabled: true,
        expected_revision: 3,
      }),
    });
    expect(control.getAttribute("aria-checked")).toBe("true");
    // The hidden Sweeper view renders the same confirmed row, unread.
    const sweeper = view
      .getAllByRole("switch", {
        name: "Auto Sweep Development Junk",
        hidden: true,
      })
      .filter((s) => s !== control);
    expect(sweeper).toHaveLength(1);
    expect(sweeper[0]?.getAttribute("aria-checked")).toBe("true");
  });
});

// Phase 4 Lane C (MTR-013): the recorded decision reason and its measured
// evidence through the registered traffic_decision_history command.
describe("policy decision explanation (MTR-013)", () => {
  async function selected(entries: Parameters<typeof history>[1]) {
    const learning = new LearningFixture();
    learning.histories.set(A, history(A, entries));
    const view = mountPhase4({ learning });
    await settle();
    await settle();
    const memory = within(
      view.getByRole("region", { name: "Memory admission" }),
    );
    const traffic = within(
      view.getByRole("region", { name: "Traffic admission" }),
    );
    expect(
      learning.calls
        .filter((c) => c.command === "traffic_decision_history")
        .map((c) => c.args),
    ).toContainEqual({ job_id: A });
    return { view, memory, traffic };
  }
  const value = (
    scope: ReturnType<typeof within>,
    label: string,
  ): string | null | undefined =>
    scope.getByText(label).parentElement?.querySelector("dd")?.textContent;

  test("a learned decision leads with its sentence and shows labelled evidence, unknown never 0", async () => {
    const { view, memory, traffic } = await selected([
      { decided_at_ms: T - 10, kind: "wait", reason: "class_window" },
      {
        decided_at_ms: T,
        kind: "wait",
        reason: "window_shrunk",
        evidence: evidence({ pressure: "normal" }),
      },
    ]);
    const sentence =
      "Waiting for a slot after the execution window was reduced from 2 to 1 (learned, 6 samples)";
    for (const panel of [memory, traffic]) {
      const lead = panel.getByText(sentence);
      // The sentence leads the panel, right after its heading.
      expect(lead.parentElement?.previousElementSibling?.tagName).toBe("H3");
      expect(
        panel.queryByText(/Last recorded job decision: Unknown/),
      ).toBeNull();
      const summary = panel.getByText("Measured evidence");
      await view.user.click(summary);
      expect(summary.closest("details")?.open).toBe(true);
      expect(value(panel, "Memory estimate (average)")).toBe(
        "2.0 GiB · Learned",
      );
      expect(value(panel, "Memory estimate (P95)")).toBe("3.0 GiB · Learned");
      expect(value(panel, "CPU estimate (millicores)")).toBe("Unknown");
      expect(value(panel, "Memory reservation (before → after)")).toBe(
        "1.0 GiB → 3.0 GiB · Learned",
      );
      expect(value(panel, "Execution window (before → after)")).toBe(
        "2 → 1 · Learned",
      );
      expect(value(panel, "Window reason")).toBe("The window was reduced");
      expect(value(panel, "Confidence")).toBe("90.0% · Learned");
      expect(value(panel, "Samples")).toBe("6");
      expect(value(panel, "Fallback reason")).toBe("None");
      expect(value(panel, "Memory pressure")).toBe("Normal");
    }
  });

  test("a fallback decision names the safe defaults, its reason and the pressure, never Unknown", async () => {
    const { view, memory, traffic } = await selected([
      {
        decided_at_ms: T,
        kind: "admit",
        reason: "fallback_l0",
        evidence: evidence({
          fallback_reason: "under_prediction_critical",
          pressure: "critical",
          reservation_memory_after_bytes: 1024 ** 3,
          estimate_memory_bytes: null,
          p95_memory_bytes: null,
          sample_count: 0,
          confidence_permille: 0,
        }),
      },
    ]);
    const sentence =
      "Using safe defaults: A job used more memory than predicted while memory was critical";
    for (const panel of [memory, traffic]) {
      expect(panel.getByText(sentence)).toBeDefined();
      const summary = panel.getByText("Measured evidence");
      await view.user.click(summary);
      expect(summary.closest("details")?.open).toBe(true);
      expect(value(panel, "Fallback reason")).toBe(
        "A job used more memory than predicted while memory was critical",
      );
      expect(value(panel, "Memory pressure")).toBe("Critical");
      expect(value(panel, "Memory estimate (average)")).toBe("Unknown");
      expect(value(panel, "Memory estimate (P95)")).toBe("Unknown");
      expect(value(panel, "Memory reservation (before → after)")).toBe(
        "1.0 GiB → 1.0 GiB · Default",
      );
      expect(value(panel, "Execution window (before → after)")).toBe(
        "2 → 1 · Default",
      );
      expect(value(panel, "Window reason")).toBe(
        "Using the default window. A job used more memory than predicted while memory was critical.",
      );
      expect(value(panel, "Confidence")).toBe("Unknown");
      expect(value(panel, "Samples")).toBe("0");
    }
  });

  test("a recorded class wait in fallback shows the default window and its cause", async () => {
    const { memory, traffic } = await selected([
      {
        decided_at_ms: T,
        kind: "wait",
        reason: "class_window",
        evidence: evidence({
          fallback_reason: "swap_growth_regression",
          pressure: null,
        }),
      },
    ]);
    for (const panel of [memory, traffic]) {
      expect(panel.getByText("Waiting for a class slot")).toBeDefined();
      expect(value(panel, "Execution window (before → after)")).toBe(
        "2 → 1 · Default",
      );
      expect(value(panel, "Window reason")).toBe(
        "Using the default window. Swap use grew on recent runs.",
      );
      expect(value(panel, "Memory estimate (average)")).toBe(
        "2.0 GiB · Learned",
      );
      expect(value(panel, "Memory estimate (P95)")).toBe("3.0 GiB · Learned");
      expect(value(panel, "Memory pressure")).toBe("Unknown");
    }
  });

  test("a learned estimate reports a recorded window change without inventing a cause", async () => {
    const { traffic } = await selected([
      {
        decided_at_ms: T,
        kind: "admit",
        reason: "learned_estimate",
        evidence: evidence({ window_before: 1, window_after: 2 }),
      },
    ]);
    expect(value(traffic, "Execution window (before → after)")).toBe(
      "1 → 2 · Learned",
    );
    expect(value(traffic, "Window reason")).toBe("The window was increased");
  });

  test("a fair-turn grant leads with its fairness sentence and shows its learned reservation, or says none was recorded", async () => {
    const fair = (e?: ReturnType<typeof evidence>) =>
      selected([
        {
          decided_at_ms: T,
          kind: "admit",
          reason: "project_fair_turn",
          ...(e ? { evidence: e } : {}),
        },
      ]);
    const learned = await fair(
      evidence({ window_before: 1, window_after: 1, pressure: "normal" }),
    );
    const sentence =
      "Started on a fair turn for its project (learned, 6 samples)";
    for (const panel of [learned.memory, learned.traffic]) {
      expect(panel.getByText(sentence)).toBeDefined();
      expect(
        panel.queryByText(/Last recorded job decision: Unknown/),
      ).toBeNull();
    }
    expect(value(learned.memory, "Memory estimate (P95)")).toBe(
      "3.0 GiB · Learned",
    );
    expect(value(learned.memory, "Memory reservation (before → after)")).toBe(
      "1.0 GiB → 3.0 GiB · Learned",
    );
    expect(value(learned.memory, "Memory pressure")).toBe("Normal");
    expect(value(learned.traffic, "Execution window (before → after)")).toBe(
      "1 → 1 · Learned",
    );
    expect(value(learned.traffic, "Window reason")).toBe("Unchanged");
    learned.view.unmount();
    const plain = await fair();
    for (const panel of [plain.memory, plain.traffic]) {
      expect(
        panel.getByText("Started on a fair turn for its project"),
      ).toBeDefined();
      expect(
        panel.getByText("No learned evidence was recorded for this decision."),
      ).toBeDefined();
      for (const label of [
        "Memory estimate (average)",
        "Memory estimate (P95)",
        "Execution window (before → after)",
        "Window reason",
        "Confidence",
        "Samples",
        "Fallback reason",
        "Memory pressure",
      ]) {
        expect(value(panel, label)).toBe("Unknown");
      }
    }
  });

  test("an expected-time backfill shows its expected finish and the waiting job's start as two labelled lines, distinct from size-based backfill", () => {
    const at = { index: 1, decided_at_ms: T, kind: "admit" };
    const times = {
      expected_duration_ms: 900,
      expected_completion_at_ms: T + 900,
      waiting_start_at_ms: T + 60_000,
    };
    const learned = evidence({ ...times, estimate_basis: "learned" });
    expect(
      decisionSentence({
        ...at,
        reason: "expected_time_backfill",
        evidence: learned,
      }),
    ).toStartWith(
      "Started early: expected to finish before the next waiting job could start",
    );
    expect(
      decisionSentence({ ...at, reason: "backfill", evidence: evidence() }),
    ).not.toStartWith("Started early: expected to finish");
    const shown = (entry: Parameters<typeof decisionSentence>[0]) => {
      const view = render(
        createElement(DecisionExplanation, {
          section: {
            jobId: "j",
            value: history("j", [entry]),
            failed: false,
          },
          variant: "traffic",
        }),
      );
      const rows = new Map(
        [...view.container.querySelectorAll("dl > div")].map((row) => [
          row.querySelector("dt")?.textContent ?? "",
          row.querySelector("dd")?.textContent ?? "",
        ]),
      );
      view.unmount();
      return rows;
    };
    const rows = shown({
      ...at,
      reason: "expected_time_backfill",
      evidence: learned,
    });
    const finish = rows.get("Expected to finish");
    const start = rows.get("Next waiting job could start");
    expect(finish).toBe(`${new Date(T + 900).toLocaleString()} · Learned`);
    expect(start).toBe(new Date(T + 60_000).toLocaleString());
    expect(finish).not.toBe(start);
    expect(rows.get("Duration estimate")).toBe("Learned");
    const fallback = shown({
      ...at,
      kind: "wait",
      reason: "fifo",
      evidence: evidence({ ...times, estimate_basis: "static" }),
    });
    expect(fallback.get("Duration estimate")).toBe("Default");
    expect(fallback.get("Expected to finish")).toEndWith(" · Default");
    // Without the two times, no such line is shown.
    const plain = shown({ ...at, reason: "backfill", evidence: evidence() });
    expect(plain.has("Expected to finish")).toBe(false);
    expect(plain.has("Next waiting job could start")).toBe(false);
  });

  test("every learning and fallback reason has its own sentence", () => {
    const at = { index: 1, decided_at_ms: T, kind: "admit" };
    expect(
      decisionSentence({
        ...at,
        reason: "fallback_l0",
        evidence: evidence({ pressure: "critical" }),
      }),
    ).toBe("Using safe defaults: memory reading Critical");
    expect(decisionSentence({ ...at, reason: "learning_disabled" })).toBe(
      "Learning is off; using the safe default policy",
    );
    for (const reason of [
      "learned_estimate",
      "window_shrunk",
      "window_grown",
      "reservation_raised",
      "fallback_l0",
      "learning_disabled",
      "start_rate",
      "project_fair_turn",
    ]) {
      const text = decisionSentence({ ...at, reason, evidence: evidence() });
      expect(text).not.toMatch(/unknown/i);
      expect(text).not.toStartWith("Recorded decision");
    }
    expect(
      decisionSentence({ ...at, reason: "admitted", evidence: evidence() }),
    ).toBe("Permit granted (learned, 6 samples)");
  });
});

// NFR-020: UI strings are externalized; English is the default and Korean is
// supported. The locale comes only from the WebView's languages: no control
// chooses it, and every component reads the resolved catalog.
describe("NFR-020 localization of the production Dashboard", () => {
  const ALERT_AT = Date.UTC(2026, 10, 30, 12, 34, 56);
  const alertReply: PressureAlerts = {
    schema_version: 1,
    enabled: true,
    alerts: [
      {
        id: 1,
        resource: "memory",
        level: "critical",
        transition_at_ms: ALERT_AT,
        cleared_at_ms: null,
      },
    ],
  };
  const NAV = { dashboard: 0, plugins: 1, sweeper: 2, settings: 3, credits: 4 };
  // The same views under each language; the locale is never passed as a prop.
  const EXPECT = {
    "ko-KR": {
      dashboard: "대시보드",
      metrics: "리소스 가용성",
      alert: "리소스 압력 알림",
      alertText: /^메모리 압력이 .+에 위험 수준이 되었습니다\./,
      consequence: "새 Build와 Test는 대기하며, 실행 중인 작업은 계속됩니다.",
      settings: "설정",
      groups: [
        "Build, Test 및 트래픽",
        "학습",
        "GC (Sweeper)",
        "개인정보 및 시스템",
        "항상 켜짐 (잠김)",
      ],
      switchName: "리소스 압력 알림",
      switchStatus: "켜짐",
      lang: "ko",
      time: new Intl.DateTimeFormat("ko-KR", {
        dateStyle: "medium",
        timeStyle: "long",
        timeZone: "UTC",
      }).format(ALERT_AT),
    },
    "en-US": {
      dashboard: "Dashboard",
      metrics: "Resource availability",
      alert: "Resource pressure alert",
      alertText: /^Memory pressure became Critical at .+\./,
      consequence: "New builds and tests wait; running jobs continue.",
      settings: "Settings",
      groups: [
        "Build, Test and Traffic",
        "Learning",
        "GC (Sweeper)",
        "Privacy and System",
        "Always on (locked)",
      ],
      switchName: "Resource Pressure Alerts",
      switchStatus: "On",
      lang: "en",
      time: new Intl.DateTimeFormat("en-US", {
        dateStyle: "medium",
        timeStyle: "long",
        timeZone: "UTC",
      }).format(ALERT_AT),
    },
  } as const;
  afterEach(() =>
    initializeLocale({ language: "en-US", languages: ["en-US"] }),
  );

  function mountLocalized(
    options: { acknowledged?: boolean; native?: NativeFixture } = {},
  ) {
    const native = options.native ?? new NativeFixture();
    const view = render(
      createElement(DesktopApplication, {
        client: native.client,
        learning: new LearningFixture().client,
        sweep: new SweepSwitchFixture().client,
        trafficPolish: createTrafficPolishClient(async () => ({
          data: alertReply,
          received_at_ms: T,
        })),
        clock: new FakeClock(),
        visibility: new FakeVisibility(),
        firstRunStorage: memoryStorage(options.acknowledged ?? true),
        now: () => T,
        timeZone: "UTC",
      }),
    );
    return { ...view, native };
  }
  type Localized = ReturnType<typeof mountLocalized>;
  async function visit(view: Localized, name: keyof typeof NAV) {
    const buttons = within(view.getByRole("navigation")).getAllByRole("button");
    const button = buttons[NAV[name]];
    if (!button) throw new Error(`Missing navigation button ${name}`);
    fireEvent.click(button);
    await settle();
  }
  // Every rendered text node and accessible-name attribute, hidden views
  // included.
  function domStrings(root: Element): string[] {
    const found: string[] = [];
    const walk = (node: Node) => {
      if (node.nodeType === 3) {
        const text = (node.textContent ?? "").trim();
        if (text) found.push(text);
        return;
      }
      if (node.nodeType !== 1) return;
      const element = node as Element;
      if (/^(script|style)$/i.test(element.tagName)) return;
      for (const name of [
        "aria-label",
        "title",
        "placeholder",
        "alt",
        "aria-description",
      ]) {
        const value = element.getAttribute(name);
        if (value) found.push(value);
      }
      for (const child of Array.from(element.childNodes)) walk(child);
    };
    walk(root);
    return found;
  }
  const escapeRegExp = (text: string) =>
    text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  // The English text a Korean screen must not show: every English message
  // whose Korean counterpart differs, as a whole text, as a long phrase inside
  // a text, or as a template with its placeholders filled.
  function englishCatalogMatchers() {
    const exact = new Set<string>();
    const phrases: string[] = [];
    const templates: RegExp[] = [];
    for (const { en, ko } of catalogLeaves()) {
      if (typeof en !== "string" || typeof ko !== "string" || en === ko)
        continue;
      const fixed = en.replace(/\{\w+\}/g, "");
      if (!/[A-Za-z]/.test(fixed)) continue;
      if (fixed === en) {
        exact.add(en);
        if (en.length >= 12) phrases.push(en);
      } else if ((fixed.match(/[A-Za-z]/g) ?? []).length >= 8) {
        templates.push(
          new RegExp(
            `^${en
              .split(/\{\w+\}/)
              .map(escapeRegExp)
              .join("[\\s\\S]*?")}$`,
          ),
        );
      }
    }
    return { exact, phrases, templates };
  }
  // Text that is allowed to stay English: the product name, vendor names and
  // the arcctl command; job ids, units and figures never form three words.
  const ALLOWED_PHRASES = [
    "Agent Resource Control",
    "Claude Code",
    "Grok Build",
    "Qwen Code",
    "DeepSeek Harness",
    "Command Code",
    "arcctl plugins enable",
  ];
  const word = /^\(?[A-Za-z][A-Za-z'’-]+[,.:;!?)]*$/;
  function englishFindings(values: readonly string[], sentences = true) {
    const { exact, phrases, templates } = englishCatalogMatchers();
    const findings: string[] = [];
    for (const raw of values) {
      const value = raw.trim();
      if (
        exact.has(value) ||
        phrases.some((phrase) => value.includes(phrase)) ||
        templates.some((template) => template.test(value))
      )
        findings.push(`English catalog text: ${value}`);
      if (!sentences) continue;
      // A run of three English words is a literal that was never externalized.
      let rest = value;
      for (const phrase of ALLOWED_PHRASES) rest = rest.split(phrase).join(" ");
      let run = 0;
      for (const token of rest.split(/\s+/)) {
        run = word.test(token) ? run + 1 : 0;
        if (run === 3) {
          findings.push(`English sentence: ${value}`);
          break;
        }
      }
    }
    return findings;
  }

  test("English catalog text and un-externalized literals are detected in a Korean screen, and Korean text and allowed names are not", () => {
    initializeLocale({ language: "ko-KR" });
    expect(englishFindings(["Memory pressure: Normal"])).not.toEqual([]);
    expect(
      englishFindings(["Select a job to view recorded details."]),
    ).not.toEqual([]);
    expect(
      englishFindings(["Job abc123: Succeeded · Exit code 0"]),
    ).not.toEqual([]);
    // A literal that is in no catalog: caught by the sentence check.
    expect(englishFindings(["Retry this literal sentence"])).not.toEqual([]);
    expect(englishFindings(["Retry this literal sentence"], false)).toEqual([]);
    expect(
      englishFindings([
        "메모리 압력: 정상",
        "작업 0000000000000000000000000000000a",
        "Agent Resource Control",
        "arcctl plugins enable codex",
        "Claude Code · 작업 2개",
        "1.50 GiB",
        "Eunkwang Shin",
      ]),
    ).toEqual([]);
  });

  test.each(["ko-KR", "en-US"] as const)(
    "%s: Dashboard, the pressure alert and Settings render in the resolved language",
    async (tag) => {
      const expected = EXPECT[tag];
      initializeLocale({ language: tag, languages: [tag] });
      expect(document.documentElement.lang).toBe(expected.lang);
      const view = mountLocalized();
      await settle();
      const navigation = within(view.getByRole("navigation"));
      expect(
        navigation.getAllByRole("button")[NAV.dashboard]?.textContent,
      ).toBe(expected.dashboard);
      expect(navigation.getAllByRole("button")[NAV.settings]?.textContent).toBe(
        expected.settings,
      );
      const metrics = within(
        view.getByRole("region", { name: expected.metrics }),
      );
      const alert = metrics.getByRole("status", { name: expected.alert });
      expect(alert.textContent).toMatch(expected.alertText);
      expect(alert.textContent).toContain(expected.consequence);
      // The time uses the resolved locale's own format and the time zone.
      expect(alert.textContent).toContain(expected.time);
      expect(view.queryAllByRole("alert")).toHaveLength(0);

      await visit(view, "settings");
      const settings = within(
        view.getByRole("region", { name: expected.settings }),
      );
      expect(
        settings
          .getAllByRole("heading", { level: 3 })
          .map((h) => h.textContent),
      ).toEqual([...expected.groups]);
      const control = settings.getByRole("switch", {
        name: expected.switchName,
      });
      expect(control.getAttribute("aria-checked")).toBe("true");
      expect(
        document.getElementById(
          (control.getAttribute("aria-describedby") ?? "").split(" ")[0] ?? "",
        )?.textContent,
      ).toBe(expected.switchStatus);
    },
  );

  test("an unsupported locale falls back to English text and en-US formats", async () => {
    initializeLocale({ language: "fr-FR", languages: ["fr-FR", "fr"] });
    expect(document.documentElement.lang).toBe("en");
    const view = mountLocalized();
    await settle();
    const expected = EXPECT["en-US"];
    expect(
      within(view.getByRole("navigation")).getAllByRole("button")[NAV.dashboard]
        ?.textContent,
    ).toBe("Dashboard");
    const metrics = within(
      view.getByRole("region", { name: expected.metrics }),
    );
    const alert = metrics.getByRole("status", { name: expected.alert });
    expect(alert.textContent).toContain(expected.consequence);
    expect(alert.textContent).toContain(expected.time);
    expect(englishFindings(domStrings(view.container))).not.toEqual([]);
  });

  test("ko-KR: no English catalog text and no un-externalized sentence remains in any view", async () => {
    initializeLocale({ language: "ko-KR", languages: ["ko-KR"] });
    // The first-run notice is pending, so its panel text is rendered too.
    const view = mountLocalized({ acknowledged: false });
    await settle();
    const job = view.getAllByRole("option")[0];
    if (!job) throw new Error("Missing recent job");
    fireEvent.click(job);
    await settle();
    for (const name of ["sweeper", "settings", "credits", "dashboard"] as const)
      await visit(view, name);
    // The open-source notices are the build's third-party licence text,
    // reproduced verbatim and never translated; they are not UI strings.
    const notices = golden.metadata.open_source_notices;
    expect(notices.length).toBeGreaterThan(0);
    const strings = domStrings(view.container).filter(
      (value) => value.trim() !== notices,
    );
    // The views really are Korean, so an empty finding list is meaningful.
    expect(strings.filter((s) => /[가-힣]/.test(s)).length).toBeGreaterThan(80);
    expect(englishFindings(strings)).toEqual([]);
  });

  test("ko-KR: the Plugins view shows no English catalog text around the vendor records", async () => {
    initializeLocale({ language: "ko-KR", languages: ["ko-KR"] });
    const native = new NativeFixture();
    const records = catalogue("discovered");
    native.enqueue("plugins_list", { data: records, received_at_ms: T });
    const view = mountLocalized({ native });
    await settle();
    await visit(view, "plugins");
    expect(within(view.container).getByText("벤더 새로고침")).toBeDefined();
    // Vendor records carry the daemon's own English prose (for example a
    // coverage reason), shown verbatim. That prose is removed first, so only
    // the desktop's own catalog text around it is checked.
    const prose: string[] = [];
    const collect = (value: unknown): void => {
      if (typeof value === "string") {
        if (value.includes(" ")) prose.push(value);
      } else if (value && typeof value === "object")
        for (const child of Object.values(value)) collect(child);
    };
    collect(records);
    expect(prose.length).toBeGreaterThan(0);
    prose.sort((a, b) => b.length - a.length);
    const own = domStrings(view.container).map((value) =>
      prose.reduce((rest, text) => rest.split(text).join(" "), value),
    );
    expect(englishFindings(own, false)).toEqual([]);
  });

  test.each(["ko-KR", "en-US"] as const)(
    "%s: no control chooses the language",
    async (tag) => {
      initializeLocale({ language: tag, languages: [tag] });
      const view = mountLocalized({ acknowledged: false });
      await settle();
      for (const name of ["plugins", "sweeper", "settings", "credits"] as const)
        await visit(view, name);
      const root = view.container;
      expect(
        root.querySelectorAll(
          'select, [role="combobox"], [role="radiogroup"], [role="menu"], input[type="radio"]',
        ),
      ).toHaveLength(0);
      // The only list of choices is the recent-jobs list: every option is a
      // recorded job, never a language.
      for (const option of root.querySelectorAll('option, [role="option"]'))
        expect(option.hasAttribute("data-job-id")).toBe(true);
      // The only text input is the folder path; nothing names a language.
      // (Switches carry hidden checkbox inputs, checked for naming below.)
      const inputs = Array.from(root.querySelectorAll("input, textarea"));
      expect(
        inputs.filter(
          (input) =>
            !["checkbox", "hidden"].includes(input.getAttribute("type") ?? ""),
        ),
      ).toHaveLength(1);
      const naming = /language|locale|lang\b|english|korean|한국어|영어|언어/i;
      for (const input of inputs)
        expect(
          [
            input.id,
            input.getAttribute("name"),
            input.getAttribute("aria-label"),
            input.closest("label")?.textContent,
          ].join(" "),
        ).not.toMatch(naming);
      // No switch, button or heading offers a language either.
      for (const control of root.querySelectorAll(
        'button, [role="switch"], h2, h3',
      ))
        expect(control.textContent ?? "").not.toMatch(naming);
    },
  );
});

// Phase 5 Lane B (G-10, R-017): the Plugins view shows each vendor's install
// routes as the daemon serves them (the Rust-generated info case), primary
// first, with commands and URLs as copyable text and no install action. A
// vendor without a usable marketplace shows ARC's local fallback as primary,
// and its Marketplace field names that fallback instead of "not observed".
describe("G-10 install routes in the Plugins view", () => {
  afterEach(() =>
    initializeLocale({ language: "en-US", languages: ["en-US"] }),
  );
  const CLAUDE_MARKET = "https://claude.com/marketplace/plugins";
  const CLAUDE_DOCS = "https://code.claude.com/docs/en/discover-plugins";
  const EXPECT = {
    "en-US": {
      nav: "Plugins",
      heading: "Install routes",
      marketplaceField: "Marketplace link",
      claude: [
        `Marketplace (primary): ${CLAUDE_MARKET} · Docs ${CLAUDE_DOCS} · ARC listing not submitted`,
        "Local fallback: arcctl plugins install claude-code · ARC listing not submitted",
      ],
      claudeField: `ARC is not listed yet · ${CLAUDE_MARKET}`,
      commandCode: [
        "Local fallback (primary): arcctl plugins install command-code · ARC listing not submitted",
      ],
      commandCodeField: "No marketplace · arcctl plugins install command-code",
    },
    "ko-KR": {
      nav: "플러그인",
      heading: "설치 경로",
      marketplaceField: "마켓플레이스 링크",
      claude: [
        `마켓플레이스 (기본): ${CLAUDE_MARKET} · 문서 ${CLAUDE_DOCS} · ARC 등록 미제출`,
        "로컬 대체 설치: arcctl plugins install claude-code · ARC 등록 미제출",
      ],
      claudeField: `ARC가 아직 등록되지 않음 · ${CLAUDE_MARKET}`,
      commandCode: [
        "로컬 대체 설치 (기본): arcctl plugins install command-code · ARC 등록 미제출",
      ],
      commandCodeField:
        "마켓플레이스 없음 · arcctl plugins install command-code",
    },
  } as const;

  test.each(["en-US", "ko-KR"] as const)(
    "%s: marketplace-primary and fallback-primary vendors render their routes in order, copyable, with no install action",
    async (tag) => {
      const expected = EXPECT[tag];
      initializeLocale({ language: tag, languages: [tag] });
      const report: unknown = structuredClone(infoCases.cases.not_discovered);
      const native = new NativeFixture();
      native.enqueue("plugins_list", { data: report, received_at_ms: T });
      const view = mountDesktop(native);
      await settle();
      await view.user.click(view.getByRole("button", { name: expected.nav }));
      await settle();
      const plugins = within(view.getByRole("region", { name: expected.nav }));
      const routes = (vendor: string) => {
        const card = within(plugins.getByRole("article", { name: vendor }));
        const list = card.getByRole("list", { name: expected.heading });
        return {
          card,
          items: within(list)
            .getAllByRole("listitem")
            .map((item) => item.textContent),
          field: card.getByText(expected.marketplaceField).nextElementSibling
            ?.textContent,
        };
      };
      const claude = routes("Claude Code");
      expect(claude.items).toEqual([...expected.claude]);
      expect(claude.field).toBe(expected.claudeField);
      const commandCode = routes("Command Code");
      expect(commandCode.items).toEqual([...expected.commandCode]);
      expect(commandCode.field).toBe(expected.commandCodeField);
      // The commands are copyable code text, never a control.
      const command = commandCode.card.getByText(
        "arcctl plugins install command-code",
      );
      expect(command.tagName).toBe("CODE");
      expect(command.className).toContain("select-all");
      // Every one of the 11 cards lists its routes, the primary first.
      for (const article of plugins.getAllByRole("article")) {
        const items = within(
          within(article).getByRole("list", { name: expected.heading }),
        ).getAllByRole("listitem");
        expect(items.length).toBeGreaterThan(0);
        expect(items[0]?.textContent).toMatch(/\((primary|기본)\):/);
      }
      expect(plugins.getAllByRole("article")).toHaveLength(11);
      // The view installs nothing: Refresh stays the only action, and no
      // route is a link.
      expect(plugins.getAllByRole("button")).toHaveLength(1);
      expect(plugins.queryAllByRole("link")).toHaveLength(0);
    },
  );
});

// notifications.cleanup (switch-catalogue Lane C; SRS 15.4 L2120, SRS 15.5
// L2153): the newest cleanup summary through sweep_cleanup_summary, one
// role=status entry modelled on the pressure alert.
describe("Cleanup summary view (notifications.cleanup)", () => {
  const AT = Date.UTC(2026, 10, 30, 12, 34, 56);
  const LABEL = "Cleanup summary";
  type Count = { kind: string; deleted: number };
  const summary = (
    id: number,
    at: number,
    counts: Count[],
    bytes: number,
    basis: "measured" | "estimate",
  ) => ({
    id,
    recorded_at_ms: at,
    counts,
    reclaimed_bytes: bytes,
    bytes_basis: basis,
  });
  const reply = (enabled: boolean, summaries: unknown[]) => () => ({
    schema_version: 1,
    enabled,
    summaries,
  });
  class SummaryFixture {
    commands: string[] = [];
    reply: () => unknown = reply(true, []);
    client = createSwitchCatalogueClient(async (command) => {
      this.commands.push(command);
      return { data: await this.reply(), received_at_ms: T };
    });
  }
  const props = (fixture: SummaryFixture, refreshKey: number) => ({
    client: fixture.client,
    open: true,
    refreshKey,
    locale: "en-US",
    timeZone: "UTC",
  });
  async function mount(fixture: SummaryFixture) {
    const view = render(createElement(CleanupSummaryStatus, props(fixture, T)));
    await settle();
    return view;
  }
  const entry = (view: ReturnType<typeof render>) =>
    view.getByRole("status", { name: LABEL });

  test("a measured summary is one role=status entry with the count per kind and the measured size, never an alert", async () => {
    const fixture = new SummaryFixture();
    fixture.reply = reply(true, [
      summary(
        2,
        AT,
        [
          { kind: "browser", deleted: 3 },
          { kind: "cache", deleted: 2 },
        ],
        1_288_490_189,
        "measured",
      ),
      summary(
        1,
        AT - 60_000,
        [{ kind: "process", deleted: 1 }],
        10,
        "estimate",
      ),
    ]);
    const view = await mount(fixture);
    expect(fixture.commands).toEqual(["sweep_cleanup_summary"]);
    expect(view.getAllByRole("status", { name: LABEL })).toHaveLength(1);
    const text = entry(view).textContent ?? "";
    expect(text).toMatch(
      /^Cleaned up at Nov 30, 2026.*12:34:56.*: 3 browser profiles, 2 caches · 1\.2 GiB reclaimed$/,
    );
    expect(text).not.toContain("estimate");
    // Only the newest summary is shown.
    expect(text).not.toContain("process");
    expect(view.queryAllByRole("alert")).toHaveLength(0);
  });

  test("an estimated reclaim is labelled an estimate and one deletion reads singular", async () => {
    const fixture = new SummaryFixture();
    fixture.reply = reply(true, [
      summary(4, AT, [{ kind: "docker", deleted: 1 }], 4096, "estimate"),
    ]);
    const view = await mount(fixture);
    expect(entry(view).textContent).toMatch(
      /: 1 Docker item · about 4\.0 KiB reclaimed \(estimate\)$/,
    );
  });

  test("an identical refresh reads again once and changes nothing in the live region", async () => {
    const fixture = new SummaryFixture();
    fixture.reply = reply(true, [
      summary(5, AT, [{ kind: "conversation", deleted: 2 }], 2048, "measured"),
    ]);
    const view = await mount(fixture);
    const status = entry(view);
    expect(status.textContent).toContain(
      "2 chat histories · 2.0 KiB reclaimed",
    );
    const mutations: MutationRecord[] = [];
    const observer = new MutationObserver((records) =>
      mutations.push(...records),
    );
    observer.observe(status, {
      characterData: true,
      childList: true,
      subtree: true,
    });
    try {
      view.rerender(createElement(CleanupSummaryStatus, props(fixture, T + 1)));
      await settle();
      expect(fixture.commands).toHaveLength(2);
      expect([...mutations, ...observer.takeRecords()]).toHaveLength(0);
      expect(entry(view)).toBe(status);
    } finally {
      observer.disconnect();
    }
  });

  test("OFF is a quiet note that never shows an earlier summary as current; none or a failed read renders nothing", async () => {
    const off = new SummaryFixture();
    off.reply = reply(false, [
      summary(9, AT, [{ kind: "cache", deleted: 1 }], 512, "measured"),
    ]);
    const quiet = await mount(off);
    expect(quiet.queryByRole("status", { name: LABEL })).toBeNull();
    expect(
      quiet.getByText(
        "Cleanup summaries are off. Cleanup counters still update; no summary is recorded.",
      ),
    ).toBeDefined();
    expect(quiet.queryByText(/Cleaned up/)).toBeNull();
    quiet.unmount();

    const none = await mount(new SummaryFixture());
    expect(none.container.textContent).toBe("");
    none.unmount();

    const failed = new SummaryFixture();
    failed.reply = () => {
      throw { code: "unavailable", retryable: true };
    };
    const view = await mount(failed);
    expect(view.container.textContent).toBe("");
    expect(view.queryAllByRole("alert")).toHaveLength(0);
  });

  test("the Korean catalog names each kind with its count and labels an estimate", async () => {
    initializeLocale({ language: "ko-KR" });
    try {
      const fixture = new SummaryFixture();
      fixture.reply = reply(true, [
        summary(
          6,
          AT,
          [
            { kind: "browser", deleted: 3 },
            { kind: "process", deleted: 1 },
          ],
          4096,
          "estimate",
        ),
      ]);
      const view = await mount(fixture);
      const text =
        view.getByRole("status", { name: "정리 요약" }).textContent ?? "";
      expect(text).toContain("브라우저 프로필 3개, 프로세스 1개");
      expect(text).toContain("약 4.0 KiB 회수(추정치)");
    } finally {
      initializeLocale({ language: "en-US" });
    }
  });

  test("the Dashboard shows the summary read through the registered sweep_cleanup_summary command", async () => {
    const host = window as unknown as {
      __TAURI_INTERNALS__?: { invoke(command: string): Promise<unknown> };
    };
    const commands: string[] = [];
    host.__TAURI_INTERNALS__ = {
      invoke: async (command) => {
        commands.push(command);
        if (command !== "sweep_cleanup_summary")
          throw { code: "unavailable", retryable: false };
        return {
          data: reply(true, [
            summary(
              7,
              AT,
              [{ kind: "conversation", deleted: 1 }],
              900,
              "measured",
            ),
          ])(),
          received_at_ms: T,
        };
      },
    };
    try {
      const view = mountDesktop(new NativeFixture());
      await settle();
      expect(commands).toContain("sweep_cleanup_summary");
      const dashboard = within(view.getByRole("region", { name: "Dashboard" }));
      expect(
        dashboard.getByRole("status", { name: LABEL }).textContent,
      ).toMatch(/: 1 chat history · 900 B reclaimed$/);
    } finally {
      delete host.__TAURI_INTERNALS__;
    }
  });
});
