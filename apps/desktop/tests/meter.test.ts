import { afterEach, describe, expect, test } from "bun:test";
import type { SavingsReport } from "@/bridge/savings.types";
import type { PressureAlerts } from "@/bridge/traffic-polish.types";
import { createTrafficPolishClient } from "@/bridge/traffic-polish-client";
import { MeterReadState } from "@/dashboard/meter-read-state";
import {
  act,
  advance,
  B,
  cleanup,
  createElement,
  DesktopApplication,
  deferred,
  FakeClock,
  FakeVisibility,
  fireEvent,
  mountDesktop,
  NativeFixture,
  page,
  render,
  settle,
  T,
  within,
} from "./fixtures/desktop-test-harness";
import { registerJobMeterPresentationCases } from "./fixtures/job-meter-presentation-cases";
import {
  coreHours,
  LearningEffectFixture,
  learningEffect,
} from "./fixtures/learning-effect-fixture";
import {
  meterFixture,
  meterReply,
  nextMeter,
  sharedMeterSnapshot,
} from "./fixtures/meter-fixture";
import { registerMeterInteractionCases } from "./fixtures/meter-interaction-cases";
import {
  field,
  full,
  metrics,
  refresh,
  text,
} from "./fixtures/meter-test-harness";
import { registerPolicyReadCases } from "./fixtures/policy-read-cases";
import { registerSavingsCases } from "./fixtures/savings-cases";
import {
  LearningFixture,
  mountPhase4,
} from "./fixtures/settings-learning-fixture";
import { registerVendorResourcesCases } from "./fixtures/vendor-resources-cases";

const { DesktopMeter, formatMeterValue } = await import(
  "@/dashboard/desktop-meter"
);
const { SAMPLE_TO_RENDER_METRIC, sampleToRenderMs } = await import(
  "@/dashboard/sample-render-delay"
);
const { MeterLearningEffectPanel } = await import(
  "@/dashboard/meter-learning-effect-panel"
);
afterEach(cleanup);

describe("Dashboard host Meter", () => {
  registerPolicyReadCases();
  registerVendorResourcesCases();
  registerSavingsCases();
  test("vendor freshness expires while a later refresh is blocked", async () => {
    const native = new NativeFixture();
    native.enqueue("meter_vendor_resources", {
      data: {
        from_ms: T - 86_400_000,
        to_ms: T,
        remote_jobs: 0,
        active_sessions: {
          value: null,
          availability: "unavailable",
          reason: "session_state_not_observed",
        },
        groups: [],
      },
      received_at_ms: T,
    });
    const v = mountDesktop(native);
    await settle();
    const vendor = within(
      v.getByRole("region", { name: "Local resource use by vendor" }),
    );
    expect(vendor.queryByText("Stale")).toBeNull();
    const pending = deferred<unknown>();
    native.enqueue("daemon_health", () => pending.promise);
    await advance(v.clock, 5_000);
    await advance(v.clock, 4_999);
    expect(vendor.queryByText("Stale")).toBeNull();
    await advance(v.clock, 1);
    expect(vendor.getByText("Stale")).toBeDefined();
    await act(async () => pending.resolve(native.health));
  });
  test("pending then normalized readings preserve focused failed-job selection and unknown attribution", async () => {
    const native = new NativeFixture(),
      pending = deferred<unknown>();
    native.recent = page([B]);
    native.enqueue("meter_snapshot", () => pending.promise);
    const v = mountDesktop(native);
    await settle();
    expect(field(v, "Host CPU").getByText("Unknown")).toBeDefined();
    expect(v.getAllByText("Failed · Exit code 17").length).toBeGreaterThan(0);
    const row = v.getByRole("option");
    await act(async () => {
      row.focus();
      pending.resolve(meterReply());
    });
    await settle();
    expect(document.activeElement).toBe(row);
    expect(row.getAttribute("aria-selected")).toBe("true");
    expect(field(v, "Host CPU").getByText("25.0%")).toBeDefined();
    expect(
      metrics(v).getByText("Host capacity · 2.000 s interval · 8 logical CPUs"),
    ).toBeDefined();
    expect(field(v, "Cumulative CPU").getByText("12.50 core·s")).toBeDefined();
    expect(field(v, "Current RSS").getByText("40.00 MiB")).toBeDefined();
    expect(field(v, "Available RAM").getByText("8.00 GiB")).toBeDefined();
    for (const label of [
      "Disk writes",
      "Storage reclaimed",
      "Active agents",
      "Global running jobs",
      "Global queued jobs",
      "Usage today",
    ])
      expect(metrics(v).getByText(label).nextElementSibling?.textContent).toBe(
        "Unknown",
      );
    expect(native.maxInFlight).toBe(1);
  });

  test("first interval and per-field unknown reasons remain distinct from a legitimate zero", async () => {
    const v = await full(sharedMeterSnapshot());
    expect(
      field(v, "Host CPU").getByText("Waiting for next sample"),
    ).toBeDefined();
    expect(field(v, "Host CPU").queryByText("0.0%")).toBeNull();
    expect(field(v, "Available RAM").getByText("0.00 GiB")).toBeDefined();
    expect(
      field(v, "Memory pressure (native)").getByText("Not supported"),
    ).toBeDefined();
    expect(field(v, "Swap used").getByText("Permission denied")).toBeDefined();
    expect(
      field(v, "Free space").getByText("Measurement failed"),
    ).toBeDefined();
    expect(metrics(v).queryByText(/Host capacity ·/)).toBeNull();
    expect(v.container.textContent).not.toContain("statfs_failed");
    await refresh(v, meterFixture());
    expect(field(v, "Host CPU").getByText("25.0%")).toBeDefined();
    expect(
      field(v, "Host CPU").queryByText("Waiting for next sample"),
    ).toBeNull();
  });

  test("healthy idle sampling stays fresh past job freshness; cached rereads never rejuvenate it", async () => {
    const v = await full();
    await advance(v.clock, 11_000);
    expect(metrics(v).getByRole("status").textContent).toContain(
      "Current sample",
    );
    expect(text(v, "Host CPU")).not.toContain("Stale");
    await advance(v.clock, 20_000);
    expect(text(v, "Host CPU")).not.toContain("Stale");
    await advance(v.clock, 1);
    expect(text(v, "Host CPU")).toContain("Stale");
    expect(v.getByText("Daemon connected")).toBeDefined();
    expect(v.queryByText("Disconnected")).toBeNull();
    await refresh(v, meterFixture(), T + 100_000);
    expect(text(v, "Host CPU")).toContain("Stale");
    expect(
      field(v, "Host CPU")
        .getByLabelText("Exact time for Host CPU observed")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(T).toISOString());
  });

  test("same sequence already aged by the daemon has a strict 31000/31001 boundary", async () => {
    const s = meterFixture();
    s.age_ms = 30_000;
    const v = await full(s);
    await advance(v.clock, 1000);
    expect(text(v, "Host CPU")).not.toContain("Stale");
    await advance(v.clock, 1);
    expect(text(v, "Host CPU")).toContain("Stale");
  });

  test("active, pressure and adjusted cadences use their own exact thresholds", async () => {
    for (const [mode, interval] of [
      ["active", 2000],
      ["pressure", 1000],
      ["active", 3000],
      ["idle", 10_000],
    ] as const) {
      const s = meterFixture();
      s.cadence = {
        mode,
        interval_ms: interval,
        stale_after_ms: 2 * interval + 1000,
      };
      const v = await full(s);
      await advance(v.clock, s.cadence.stale_after_ms);
      expect(text(v, "Host CPU")).not.toContain("Stale");
      await advance(v.clock, 1);
      expect(text(v, "Host CPU")).toContain("Stale");
      v.unmount();
    }
  });

  test("the existing refresh timer follows active cadence without another polling owner", async () => {
    const s = meterFixture();
    s.cadence = { mode: "active", interval_ms: 2000, stale_after_ms: 5000 };
    const v = await full(s);
    await advance(v.clock, 1999);
    expect(v.native.count("meter_snapshot")).toBe(1);
    await advance(v.clock, 1);
    expect(v.native.count("meter_snapshot")).toBe(2);
    expect(v.native.count("daemon_health")).toBe(2);
    expect(v.native.maxInFlight).toBe(1);
  });

  test("fresh health and jobs do not hide stale Meter; fresh Meter does not erase detail failure", async () => {
    const s = meterFixture();
    s.age_ms = 31_001;
    const v = await full(s);
    expect(text(v, "Host CPU")).toContain("Stale");
    const selected = within(v.getByRole("region", { name: "Selected job" }));
    expect(selected.queryByText(/Stale ·/)).toBeNull();
    v.native.enqueue("job_by_id", () =>
      Promise.reject({ code: "uncertain", retryable: true }),
    );
    await refresh(v, nextMeter(s));
    expect(text(v, "Host CPU")).not.toContain("Stale");
    expect(
      selected.getByText("Stale · showing last recorded data"),
    ).toBeDefined();
    expect(selected.getByText("Succeeded · Exit code 0")).toBeDefined();
    expect(v.getByText("Daemon connected")).toBeDefined();
  });

  test("a failed RSS keeps other fields and an honestly old sampled peak; recovery confirms the same maximum", async () => {
    const s = meterFixture(),
      v = await full(s),
      next = nextMeter(s, 40_000);
    next.daemon.rss_bytes.reading = {
      availability: "failed",
      diagnostic: "private-native-label",
    };
    next.daemon.observed_peak_rss_bytes = structuredClone(
      s.daemon.observed_peak_rss_bytes,
    );
    await refresh(v, next);
    expect(
      field(v, "Current RSS").getByText("Measurement failed"),
    ).toBeDefined();
    expect(field(v, "Observed peak RSS").getByText("44.00 MiB")).toBeDefined();
    expect(text(v, "Observed peak RSS")).toContain("Stale");
    expect(text(v, "Available RAM")).not.toContain("Stale");
    expect(v.container.textContent).not.toContain("private-native-label");
    const recovered = nextMeter(next);
    recovered.daemon.rss_bytes.reading = {
      availability: "available",
      value: 39 * 2 ** 20,
    };
    recovered.daemon.observed_peak_rss_bytes.observed_monotonic_ms =
      recovered.sampled_monotonic_ms;
    recovered.daemon.observed_peak_rss_bytes.observed_at_ms = T + 42_000;
    await refresh(v, recovered);
    expect(text(v, "Observed peak RSS")).not.toContain("Stale");
    expect(field(v, "Observed peak RSS").getByText("44.00 MiB")).toBeDefined();
    expect(
      metrics(v)
        .getByLabelText("Exact time for Peak observation started")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(T - 30_000).toISOString());
    expect(
      field(v, "Observed peak RSS")
        .getByLabelText("Exact time for Peak last observed")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(T + 42_000).toISOString());
  });

  test("native filesystem bytes, full local identity and derived pressure remain separately labeled", async () => {
    const s = meterFixture(),
      v = await full(s);
    for (const [label, value] of [
      ["Capacity", "512.00 GiB"],
      ["Free space", "128.00 GiB"],
      ["Available to ARC user", "120.00 GiB"],
    ])
      expect(field(v, label ?? "").getByText(value ?? "")).toBeDefined();
    const identity = metrics(v).getByText("Local filesystem details");
    await v.user.click(identity);
    expect(identity.parentElement?.textContent).toContain(
      "synthetic-local-volume",
    );
    expect(identity.parentElement?.textContent).toContain(
      "Local filesystem: Yes",
    );
    for (const [ratio, level] of [
      [0.05, "critical"],
      [0.1, "warning"],
      [0.11, "normal"],
    ] as const) {
      const next = nextMeter(s);
      s.sequence = next.sequence;
      next.host.filesystem.available_bytes.reading = {
        availability: "available",
        value: Math.floor(512 * 2 ** 30 * ratio),
      };
      next.host.filesystem.pressure.reading = {
        availability: "available",
        value: level,
      };
      await refresh(v, next);
      expect(
        field(v, "Disk pressure (derived)").getByText(
          level[0]?.toUpperCase() + level.slice(1),
        ),
      ).toBeDefined();
      expect(
        field(v, "Disk pressure (derived)").getByText("Derived · level"),
      ).toBeDefined();
      expect(field(v, "Capacity").getByText("Native · bytes")).toBeDefined();
    }
  });

  test("positive values below precision retain exact bytes; legitimate zero and unknown never merge", async () => {
    expect(formatMeterValue(1, "GiB")).toBe("<0.01 GiB");
    expect(formatMeterValue(1, "MiB")).toBe("<0.01 MiB");
    expect(formatMeterValue(0.001, "core_seconds")).toBe("<0.01 core·s");
    expect(formatMeterValue(0.01, "percent")).toBe("<0.1%");
    const s = meterFixture(),
      v = await full(s);
    expect(field(v, "Swap used").getByText("0.00 GiB")).toBeDefined();
    s.host.swap_used_bytes.reading = { availability: "available", value: 1 };
    s.sequence++;
    await refresh(v, s);
    const exact = field(v, "Swap used").getByText("Exact value for Swap used");
    await v.user.click(exact);
    expect(exact.parentElement?.textContent).toContain("1 bytes");
    for (const availability of ["unsupported", "denied", "failed"] as const) {
      s.sequence++;
      s.host.swap_used_bytes.reading =
        availability === "failed"
          ? { availability, diagnostic: "swap_failed" }
          : { availability };
      await refresh(v, s);
      expect(field(v, "Swap used").getByText("Unknown")).toBeDefined();
      expect(field(v, "Swap used").queryByText("0.00 GiB")).toBeNull();
    }
  });

  test("field, sample, receipt and health times are distinct; null and out-of-Date-range values are safe", async () => {
    const s = meterFixture();
    s.host.swap_used_bytes.observed_at_ms = T - 500;
    const v = await full(s);
    const check = (label: string, ms: number) =>
      expect(
        metrics(v)
          .getByLabelText(`Exact time for ${label}`)
          .querySelector("time")
          ?.getAttribute("datetime"),
      ).toBe(new Date(ms).toISOString());
    check("Meter sampled", T);
    check("Swap used observed", T - 500);
    const next = nextMeter(s);
    const interval = next.host.cpu_interval;
    if (!interval) throw new Error("Expected synthetic CPU interval");
    next.host.cpu_interval = {
      ...interval,
      started_at_ms: null,
      ended_at_ms: null,
    };
    next.host.swap_used_bytes.observed_at_ms = null;
    next.sampled_at_ms = Number.MAX_SAFE_INTEGER;
    await refresh(v, next, T + 3_600_000);
    check("Meter received by desktop", T + 3_600_000);
    expect(field(v, "Swap used").getByText("Unknown")).toBeDefined();
    const sampled = metrics(v).getByLabelText("Exact time for Meter sampled");
    expect(sampled.textContent).toBe(String(Number.MAX_SAFE_INTEGER));
    expect(sampled.querySelector("time")?.hasAttribute("datetime")).toBe(false);
    expect(
      v.getByText("Daemon health observation time").nextElementSibling
        ?.textContent,
    ).toBe("Unknown");
  });

  test("wall-clock receipts can jump while monotonic freshness and CPU interval remain intact", async () => {
    const v = await full();
    await advance(v.clock, 1000);
    await refresh(v, meterFixture(), T - 3_600_000);
    await advance(v.clock, 1000);
    await refresh(v, meterFixture(), T + 3_600_000);
    expect(text(v, "Host CPU")).not.toContain("Stale");
    expect(metrics(v).getByText("Elapsed: 2000 ms (monotonic)")).toBeDefined();
    await advance(v.clock, 29_001);
    expect(text(v, "Host CPU")).toContain("Stale");
    const state = new MeterReadState();
    state.accept(meterReply(), 1000);
    state.expire(999);
    expect(state.section.stale).toBe(true);
    state.accept(meterReply(), 1001);
    expect(state.section.stale).toBe(false);
  });

  test("unsupported old daemons are probed once per epoch; scheduled health/jobs keep working", async () => {
    const native = new NativeFixture();
    native.enqueue("meter_snapshot", () =>
      Promise.reject({ code: "unsupported", retryable: false }),
    );
    const v = mountDesktop(native);
    await settle();
    expect(metrics(v).getByRole("status").textContent).toContain(
      "Meter not supported by this daemon",
    );
    await advance(v.clock, 5000);
    expect(native.count("meter_snapshot")).toBe(1);
    expect(native.count("daemon_health")).toBe(2);
    expect(native.count("job_by_id")).toBe(2);
    await refresh(v, meterFixture());
    expect(native.count("meter_snapshot")).toBe(2);
    expect(field(v, "Host CPU").getByText("25.0%")).toBeDefined();
  });

  test("Meter failures and invalid replies retain stale readings without disabling automatic job inspection", async () => {
    const v = await full();
    for (const failure of [
      { code: "unavailable", retryable: true },
      { code: "uncertain", retryable: true },
    ] as const) {
      v.native.enqueue("meter_snapshot", () => Promise.reject(failure));
      await refresh(v);
      expect(v.getByText("Daemon connected")).toBeDefined();
      expect(metrics(v).getByRole("status").textContent).toContain(
        "Meter unavailable",
      );
      expect(text(v, "Current RSS")).toContain("Stale");
    }
    v.native.meter = {
      data: { ...meterFixture(), private: "SECRET" },
      received_at_ms: T,
    };
    await refresh(v);
    expect(metrics(v).getByText(/Invalid daemon response/)).toBeDefined();
    const count = v.native.count("job_by_id");
    await advance(v.clock, 5000);
    expect(v.native.count("job_by_id")).toBe(count + 1);
    expect(v.container.textContent).not.toContain("SECRET");
  });

  test("disconnect and coalesced retries retain selection/outcome; health recovery alone cannot freshen Meter", async () => {
    const v = await full();
    const selected = v.getAllByRole("option")[1];
    if (!selected) throw new Error("Expected synthetic job B");
    await v.user.click(selected);
    await settle();
    v.native.healthFailure = { code: "unavailable", retryable: true };
    await refresh(v);
    expect(v.getByText("Disconnected")).toBeDefined();
    expect(text(v, "Current RSS")).toContain("Stale");
    await advance(v.clock, 999);
    const pending = deferred<unknown>();
    v.native.healthFailure = null;
    v.native.enqueue("meter_snapshot", () => pending.promise);
    await advance(v.clock, 1);
    expect(v.getByText("Daemon connected")).toBeDefined();
    expect(text(v, "Current RSS")).toContain("Stale");
    expect(v.getAllByText("Failed · Exit code 17").length).toBeGreaterThan(0);
    await act(async () => {
      pending.resolve(meterReply(nextMeter(meterFixture())));
    });
    await settle();
    expect(text(v, "Current RSS")).not.toContain("Stale");
    expect(v.native.maxInFlight).toBe(1);
  });

  test("same PID with a new start token resets daemon accounting and rejects lower or retired samples", async () => {
    const v = await full();
    const restarted = sharedMeterSnapshot();
    restarted.daemon_instance.start_token = "123457";
    await refresh(v, restarted);
    expect(metrics(v).getByRole("status").textContent).toContain(
      "Daemon restarted · new accounting window",
    );
    expect(
      field(v, "Host CPU").getByText("Waiting for next sample"),
    ).toBeDefined();
    expect(field(v, "Observed peak RSS").queryByText("44.00 MiB")).toBeNull();
    expect(field(v, "Cumulative CPU").getByText("0.00 core·s")).toBeDefined();
    const next = nextMeter(restarted);
    await refresh(v, next);
    expect(metrics(v).getByRole("status").textContent).not.toContain(
      "Daemon restarted",
    );
    await refresh(v, restarted);
    expect(metrics(v).getByText(/Invalid daemon response/)).toBeDefined();
    const old = meterFixture();
    old.sequence = 999;
    await refresh(v, old);
    expect(field(v, "Cumulative CPU").queryByText("12.50 core·s")).toBeNull();
  });

  registerMeterInteractionCases();
  registerJobMeterPresentationCases();
});

// Phase 4 Lane C (MTR-011): the Meter trend chart on the registered
// meter_trend command, for every frozen range.
describe("Meter Hour/Day/Week/Month trend (MTR-011)", () => {
  // 2026-11-30T12:34:56.789Z; the window ends at the next bucket boundary.
  const NOW = Date.UTC(2026, 10, 30, 12, 34, 56, 789);
  test("each range reads its window and draws its buckets; gaps are no data, never zero", async () => {
    const learning = new LearningFixture();
    for (const [range, filled] of [
      ["hour", [0, 59]],
      ["day", [3]],
      ["week", [0, 6]],
      ["month", [29]],
    ] as const)
      learning.trendValues.set(
        range,
        new Map(
          filled.map((i) => [i, { cpu: 2 + i, rss: 1024 ** 3, jobs: 1 }]),
        ),
      );
    const view = mountPhase4({ learning, now: NOW });
    await settle();
    const trend = within(view.getByRole("region", { name: "Usage trend" }));
    const ranges = within(trend.getByRole("group", { name: "Trend range" }));
    for (const [label, range, count, filled, first] of [
      ["Day", "day", 24, 1, "11/29/26, 1:00 PM"],
      ["Hour", "hour", 60, 2, "11:35 AM"],
      ["Week", "week", 7, 2, "Nov 24, 2026"],
      ["Month", "month", 30, 1, "Nov 1, 2026"],
    ] as const) {
      const button = ranges.getByRole("button", { name: label });
      if (button.getAttribute("aria-pressed") !== "true") {
        await view.user.click(button);
        await settle();
      }
      expect(button.getAttribute("aria-pressed")).toBe("true");
      expect(
        learning.calls.filter((c) => c.command === "meter_trend").at(-1)?.args,
      ).toEqual({ query: { range, end_ms: NOW } });
      const chart = trend.getByRole("img");
      expect(chart.tagName.toLowerCase()).toBe("svg");
      expect(chart.getAttribute("data-buckets")).toBe(String(count));
      expect(chart.querySelectorAll("[data-bar]")).toHaveLength(filled);
      expect(chart.querySelectorAll("[data-gap]")).toHaveLength(count - filled);
      expect(chart.getAttribute("aria-label")).toBe(
        `${label}: ${filled} of ${count} buckets have data; highest CPU ${
          range === "hour"
            ? "61.0"
            : range === "day"
              ? "5.0"
              : range === "week"
                ? "8.0"
                : "31.0"
        } core-seconds.`,
      );
      // The visually hidden table alternative: one row per bucket, oldest
      // first in local time, "No data" for every gap.
      const table = trend.getByRole("table", { hidden: true });
      const rows = within(table).getAllByRole("row", { hidden: true }).slice(1);
      expect(rows).toHaveLength(count);
      expect(
        within(table).getAllByText("No data", { exact: true }),
      ).toHaveLength(count - filled);
      expect(rows[0]?.querySelector("th")?.textContent).toBe(first);
      for (const row of rows)
        expect(row.textContent).not.toMatch(/(^|\D)0(\.0)? ?(core|B)/);
    }
  });

  test("a failed trend read is announced and never drawn as zero", async () => {
    const learning = new LearningFixture();
    learning.trend = () => {
      throw { code: "unavailable", retryable: true };
    };
    const view = mountPhase4({ learning, now: NOW });
    await settle();
    const trend = within(view.getByRole("region", { name: "Usage trend" }));
    expect(trend.getByRole("status").textContent).toBe(
      "The trend could not be read.",
    );
    expect(trend.queryByRole("img")).toBeNull();
  });

  test("a busy native read retries only the current trend range", async () => {
    const learning = new LearningFixture();
    const trendReply = learning.trend.bind(learning);
    let busy = true;
    learning.trend = (query) => {
      if (busy) throw { code: "busy", retryable: true };
      return trendReply(query);
    };
    const view = mountPhase4({ learning, now: NOW });
    await settle();
    const region = view.getByRole("region", { name: "Usage trend" });
    const trend = within(region);
    expect(region.getAttribute("aria-busy")).toBe("true");
    fireEvent.click(trend.getByRole("button", { name: "Hour" }));
    await settle();
    expect(trend.queryByRole("status")).toBeNull();
    busy = false;
    await advance(view.clock, 100);
    await settle();
    const ranges = learning.calls
      .filter((call) => call.command === "meter_trend")
      .map((call) => call.args);
    expect(ranges).toEqual([
      { query: { range: "day", end_ms: NOW } },
      { query: { range: "hour", end_ms: NOW } },
      { query: { range: "hour", end_ms: NOW } },
    ]);
    expect(region.getAttribute("aria-busy")).toBe("false");
    expect(trend.getByRole("img").getAttribute("data-buckets")).toBe("60");
  });
});

// Phase 4 learning and foreground, Lane C: the Meter view's learning effect
// on the registered meter_jobs_per_core_hour and meter_learning_effect
// commands (MTR-017 item 1, MTR-016 item 1, POL-013 item 1).
describe("Meter learning effect: jobs per core-hour, Estimated savings, before/after", () => {
  const NOW = Date.UTC(2026, 10, 30, 12, 34, 56, 789);
  // Wording that would claim or imply an improvement, or a colour/arrow cue.
  const IMPROVEMENT =
    /improv|better|worse|faster|slower|gain|saved|reduc|increas|decreas|[↑↓▲▼↗↘]/i;
  const measuredSavings: SavingsReport = {
    estimate: { availability: "unavailable", reason: "missing_baseline" },
    reclaimed_bytes: null,
    reclaimed_label: null,
    reclaimed_availability: "unavailable",
    reclaimed_reason: "no_recorded_reclaim",
    reclaimed_measured_operations: 0,
    reclaimed_eligible_operations: 0,
    reclaimed_from_ms: 10,
    reclaimed_to_ms: 110,
  };
  function mountApplication(effects: LearningEffectFixture) {
    const native = new NativeFixture();
    native.enqueue("meter_savings", {
      data: measuredSavings,
      received_at_ms: T,
    });
    return render(
      createElement(DesktopApplication, {
        client: native.client,
        learningEffect: effects.client,
        clock: new FakeClock(),
        visibility: new FakeVisibility(),
        now: () => NOW,
        locale: "en-US",
        timeZone: "UTC",
      }),
    );
  }
  function mountPanel(effects: LearningEffectFixture) {
    return render(
      createElement(MeterLearningEffectPanel, {
        client: effects.client,
        open: true,
        now: () => NOW,
        locale: "en-US",
        timeZone: "UTC",
      }),
    );
  }

  test("the Meter view shows jobs per core-hour, the Estimated subsection apart from the measured Performance line, and the before/after table", async () => {
    const effects = new LearningEffectFixture();
    const view = mountApplication(effects);
    await settle();
    expect(effects.calls).toEqual([
      {
        command: "meter_jobs_per_core_hour",
        args: { query: { range: "day", end_ms: NOW } },
      },
      { command: "meter_learning_effect", args: {} },
    ]);
    const metrics = view.getByRole("region", { name: "Resource availability" });
    const region = within(metrics).getByRole("region", {
      name: "Learning effect",
    });
    const effect = within(region);
    // MTR-017: the typed read's exact ratio and its basis.
    expect(
      effect.getByRole("region", { name: "Completed jobs per CPU core-hour" })
        .textContent,
    ).toContain(
      "1.50 jobs per core-hour3 measured of 5 completed jobs; 2.00 CPU core-hours.",
    );
    // MTR-016: labelled Estimated, never measured, with its basis.
    const estimate = effect.getByRole("region", {
      name: "Estimated from learned model",
    });
    expect(estimate.getAttribute("data-estimate")).toBe("Estimated");
    const lines = within(estimate)
      .getAllByRole("listitem")
      .map((item) => item.textContent);
    expect(lines).toEqual([
      "Reserved memory per admitted job: static L0 4.00 GiB · learned 2.50 GiB",
      "Reserved CPU per admitted job: static L0 2.00 cores · learned 1.25 cores",
      "Learned samples: 8",
      "Confidence: 75.0%",
      "Policy version: arc-l1-learning-v1",
      "Inputs: 2 recorded admission decisions, 1 learned workload signatures, compared with static policy macos-memory-l0-v1.",
      "Decision window (Unix ms): 1780000000000–1780000000500",
    ]);
    expect(within(estimate).getByText("Not a measured saving")).toBeDefined();
    // The measured Savings panel keeps its own Performance line, and the
    // estimate is never inside it or under that line.
    const savings = view.getByRole("region", { name: "Savings" });
    const performance = within(savings).getByText(/^Performance:/);
    expect(performance.textContent).toBe(
      "Performance: Unavailable (missing baseline).",
    );
    expect(savings.textContent).not.toContain("Estimated from learned model");
    expect(savings.contains(estimate)).toBe(false);
    expect(estimate.textContent).not.toContain("Performance:");
    expect(
      performance.compareDocumentPosition(estimate) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    // POL-013: a semantic table with the split caption, the two columns,
    // per-cell sample counts and "No data".
    const table = effect.getByRole("table");
    expect(table.querySelector("caption")?.textContent).toBe(
      "Split at the recorded learning activation, May 28, 2026 at 8:26:40 PM UTC. No learned policy version is active.",
    );
    expect(
      within(table)
        .getAllByRole("columnheader")
        .map((header) => header.textContent),
    ).toEqual(["Metric", "Before learning", "After learning"]);
    const rows = within(table)
      .getAllByRole("row")
      .slice(1)
      .map((row) => Array.from(row.children).map((cell) => cell.textContent));
    expect(rows).toEqual([
      [
        "Prediction error (mean absolute)",
        "20.0 % (2 samples)",
        "4.0 % (3 samples)",
      ],
      ["Jobs per CPU core-hour", "1.0 (2 samples)", "2.0 (1 samples)"],
      ["Memory pressure events", "2 (2 samples)", "No data"],
      ["Jobs with swap growth", "No data", "1 (2 samples)"],
      ["Queue wait (mean)", "2000.0 ms (2 samples)", "500.0 ms (1 samples)"],
    ]);
    // Neutral: no improvement wording, arrows or red/green styling.
    expect(region.textContent).not.toMatch(IMPROVEMENT);
    const classes = Array.from(table.querySelectorAll("*"), (e) =>
      e.getAttribute("class"),
    ).join(" ");
    expect(classes).not.toMatch(
      /(text|bg|border)-(red|green|emerald|rose|lime|destructive|success)/,
    );
  });

  test("null core-hours, an estimate without a basis and an unrecorded split are No data or Unavailable, never 0", async () => {
    const effects = new LearningEffectFixture();
    effects.coreHours = (query) =>
      coreHours(query, {
        completed_jobs: 1,
        measured_jobs: 1,
        cpu_core_hours: 0,
        jobs_per_core_hour: null,
      });
    effects.effect = () => {
      const reply = learningEffect();
      reply.before_after.split = null;
      reply.before_after.metrics = reply.before_after.metrics.map((row) => ({
        ...row,
        before: { value: null, sample_count: 0 },
        after: { value: null, sample_count: 0 },
      }));
      reply.savings_estimate = {
        ...reply.savings_estimate,
        sample_count: 0,
        confidence_permille: 0,
        policy_version: null,
        unavailable_reason: "no_recorded_decisions",
        values: [],
        inputs: {
          ...reply.savings_estimate.inputs,
          recorded_decisions: 0,
          learned_signatures: 0,
          window_start_ms: null,
          window_end_ms: null,
        },
      };
      return reply;
    };
    const view = mountPanel(effects);
    await settle();
    const ratio = view.container.querySelector("[data-jobs-per-core-hour]");
    expect(ratio?.textContent).toBe("No data");
    expect(
      view.getByText("1 measured of 1 completed jobs; 0.00 CPU core-hours."),
    ).toBeDefined();
    const estimate = view.getByRole("region", {
      name: "Estimated from learned model",
    });
    expect(
      within(estimate).getByText(
        "Unavailable (no recorded learned admission decisions)",
      ),
    ).toBeDefined();
    expect(within(estimate).getByText("Not a measured saving")).toBeDefined();
    expect(estimate.textContent).not.toMatch(/GiB|cores/);
    const table = view.getByRole("table");
    expect(table.querySelector("caption")?.textContent).toBe(
      "No learning activation or learned policy version is recorded, so no split exists. No learned policy version is active.",
    );
    expect(within(table).getAllByText("No data")).toHaveLength(10);
    expect(table.textContent).not.toMatch(/(^|\D)0(\.0)? /);
  });

  test("the caption names the policy-version split and the version a rollback left", async () => {
    const effects = new LearningEffectFixture();
    effects.effect = () => {
      const reply = learningEffect();
      reply.before_after.split = {
        kind: "policy_version",
        at_ms: Date.UTC(2026, 10, 29, 9),
        policy_version_id: 3,
      };
      reply.before_after.active_policy_version_id = 3;
      reply.before_after.rolled_back_from_id = 4;
      return reply;
    };
    const view = mountPanel(effects);
    await settle();
    expect(view.getByRole("table").querySelector("caption")?.textContent).toBe(
      "Split at the first recorded learned policy version 3, Nov 29, 2026 at 9:00:00 AM UTC. Active learned policy version: 3 (rolled back from 4).",
    );
  });

  test("a failed or invalid learning-effect read is announced and never drawn as zero", async () => {
    const effects = new LearningEffectFixture();
    effects.coreHours = () => {
      throw { code: "unsupported", retryable: false };
    };
    // A reply relabelled as measured is invalid and never shown.
    effects.effect = () => ({
      ...learningEffect(),
      savings_estimate: {
        ...learningEffect().savings_estimate,
        label: "Measured",
      },
    });
    const view = mountPanel(effects);
    await settle();
    const region = view.getByRole("region", { name: "Learning effect" });
    const failure = within(region).getByText(
      "The learning effect could not be read.",
    );
    expect(failure.getAttribute("aria-live")).toBe("polite");
    expect(region.querySelector("[data-jobs-per-core-hour]")).toBeNull();
    expect(within(region).queryByRole("table")).toBeNull();
    expect(region.textContent).not.toContain("Estimated from learned model");
    expect(region.getAttribute("aria-busy")).toBe("false");
  });
});

// notifications.critical_pressure: the in-app alert beside the Meter's
// memory pressure line, read through meter_pressure_alerts.
describe("Resource pressure alert view", () => {
  const AT = Date.UTC(2026, 10, 30, 12, 34, 56);
  const CLEARED = Date.UTC(2026, 10, 30, 12, 40, 1);
  const CONSEQUENCE = "New builds and tests wait; running jobs continue.";
  const alert = (
    id: number,
    at: number,
    cleared: number | null,
    resource: "memory" | "disk" = "memory",
  ) => ({
    id,
    resource,
    level: "critical" as const,
    transition_at_ms: at,
    cleared_at_ms: cleared,
  });
  class AlertFixture {
    calls = 0;
    reply: () => unknown = () => ({
      schema_version: 1,
      enabled: true,
      alerts: [],
    });
    client = createTrafficPolishClient(async () => {
      this.calls++;
      return { data: await this.reply(), received_at_ms: T };
    });
  }
  const replyWith = (data: PressureAlerts) => () => data;
  function mountAlerts(alerts: AlertFixture) {
    const native = new NativeFixture();
    native.meter = meterReply(meterFixture());
    const view = render(
      createElement(DesktopApplication, {
        client: native.client,
        trafficPolish: alerts.client,
        clock: new FakeClock(),
        visibility: new FakeVisibility(),
        locale: "en-US",
        timeZone: "UTC",
      }),
    );
    return { ...view, native };
  }
  const metricsOf = (view: ReturnType<typeof mountAlerts>) =>
    within(view.getByRole("region", { name: "Resource availability" }));
  const entry = (view: ReturnType<typeof mountAlerts>) =>
    metricsOf(view).getByRole("status", { name: "Resource pressure alert" });
  // The Dashboard's own refresh: a new Meter reading with a new receipt time.
  async function refreshMeter(
    view: ReturnType<typeof mountAlerts>,
    receipt: number,
  ) {
    view.native.meter = meterReply(nextMeter(meterFixture()), receipt);
    fireEvent.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
  }

  test("an active alert is one role=status entry with its time and the consequence, never role=alert", async () => {
    const alerts = new AlertFixture();
    alerts.reply = replyWith({
      schema_version: 1,
      enabled: true,
      alerts: [alert(2, AT, null)],
    });
    const view = mountAlerts(alerts);
    await settle();
    expect(alerts.calls).toBe(1);
    expect(
      metricsOf(view).getAllByRole("status", {
        name: "Resource pressure alert",
      }),
    ).toHaveLength(1);
    const text = entry(view).textContent ?? "";
    expect(text).toMatch(
      /^Memory pressure became Critical at Nov 30, 2026.*12:34:56.*\./,
    );
    expect(text).toContain(CONSEQUENCE);
    expect(text).not.toContain("Cleared");
    expect(view.queryAllByRole("alert")).toHaveLength(0);
    expect(entry(view).getAttribute("role")).toBe("status");
    // The alert is a separate entry beside the Meter status line.
    expect(metricsOf(view).getAllByRole("status")).toHaveLength(2);
  });

  test("a cleared alert states when it cleared and no longer says new work waits", async () => {
    const alerts = new AlertFixture();
    alerts.reply = replyWith({
      schema_version: 1,
      enabled: true,
      alerts: [alert(3, AT, CLEARED, "disk")],
    });
    const view = mountAlerts(alerts);
    await settle();
    const text = entry(view).textContent ?? "";
    expect(text).toMatch(/^Disk pressure became Critical at Nov 30, 2026/);
    expect(text).toMatch(/Cleared at Nov 30, 2026.*12:40:01/);
    expect(text).not.toContain(CONSEQUENCE);
  });

  test("only the newest alert is shown and an identical refresh adds no live-region change", async () => {
    const alerts = new AlertFixture();
    alerts.reply = replyWith({
      schema_version: 1,
      enabled: true,
      alerts: [alert(5, AT, null), alert(4, AT - 60_000, AT - 30_000)],
    });
    const view = mountAlerts(alerts);
    await settle();
    expect(metricsOf(view).queryByText(/Cleared at/)).toBeNull();
    const status = entry(view);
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
      // A new Meter reading re-reads the alerts; the entry is not repeated.
      await refreshMeter(view, T + 1);
      expect(alerts.calls).toBe(2);
      expect([...mutations, ...observer.takeRecords()]).toHaveLength(0);
      expect(entry(view)).toBe(status);
      // The alert clears: the same entry now says when.
      alerts.reply = replyWith({
        schema_version: 1,
        enabled: true,
        alerts: [alert(5, AT, CLEARED)],
      });
      await refreshMeter(view, T + 2);
      expect(alerts.calls).toBe(3);
      expect(entry(view).textContent).toContain("Cleared at");
    } finally {
      observer.disconnect();
    }
  });

  test("no alert renders nothing and an OFF switch renders a quiet note without a status", async () => {
    const none = new AlertFixture();
    const quiet = mountAlerts(none);
    await settle();
    expect(none.calls).toBe(1);
    expect(
      metricsOf(quiet).queryByRole("status", {
        name: "Resource pressure alert",
      }),
    ).toBeNull();
    expect(metricsOf(quiet).queryByText(/pressure alerts/i)).toBeNull();
    quiet.unmount();

    const off = new AlertFixture();
    off.reply = replyWith({
      schema_version: 1,
      enabled: false,
      alerts: [alert(9, AT, null)],
    });
    const view = mountAlerts(off);
    await settle();
    expect(
      metricsOf(view).queryByRole("status", {
        name: "Resource pressure alert",
      }),
    ).toBeNull();
    expect(
      metricsOf(view).getByText(
        "Resource pressure alerts are off. No alert is recorded.",
      ),
    ).toBeDefined();
    // An alert recorded earlier is not shown as current while OFF.
    expect(metricsOf(view).queryByText(/became Critical/)).toBeNull();
    expect(view.queryAllByRole("alert")).toHaveLength(0);
  });

  test("a failed read is a quiet note, not a status or alert, and the Meter status stays the only status", async () => {
    const alerts = new AlertFixture();
    alerts.reply = () => {
      throw { code: "unavailable", retryable: true };
    };
    const view = mountAlerts(alerts);
    await settle();
    expect(alerts.calls).toBe(1);
    const note = metricsOf(view).getByText(
      "Pressure alerts could not be read.",
    );
    expect(note.getAttribute("role")).toBeNull();
    expect(metricsOf(view).getAllByRole("status")).toHaveLength(1);
    expect(view.queryAllByRole("alert")).toHaveLength(0);
    expect(metricsOf(view).queryByText(CONSEQUENCE)).toBeNull();

    // An invalid reply is a failed read too, never a guessed alert.
    const invalid = new AlertFixture();
    invalid.reply = () => ({ schema_version: 1, enabled: true, alerts: null });
    const second = mountAlerts(invalid);
    await settle();
    expect(within(second.container).queryByText(CONSEQUENCE)).toBeNull();
  });
});

// NFR-006 item 2 (MET-029 proxy; Phase 4 closeout Lane C): the delay from
// the bridge's receipt of a Meter sample (received_at_ms) to the committed
// render that shows it, read from the injected render clock once per reply
// and shown as a secondary measured line, never in the status headline.
describe("Meter display delay (ui.sample_to_render_ms)", () => {
  const RECEIVED = T + 1_000;
  const none = { value: null, loading: false, error: null, stale: false };
  const meterView = (state: MeterReadState, renderClock: () => number) =>
    createElement(DesktopMeter, {
      section: state.section,
      vendorResources: none,
      savings: none,
      renderClock,
      locale: "en-US",
      timeZone: "UTC",
    });
  const region = (view: ReturnType<typeof render>) =>
    within(view.getByRole("region", { name: "Resource availability" }));

  test("the delay is the exact receipt-to-render difference and a clock step is no measurement", () => {
    expect(SAMPLE_TO_RENDER_METRIC).toBe("ui.sample_to_render_ms");
    expect(sampleToRenderMs(1_000, 1_037)).toBe(37);
    expect(sampleToRenderMs(1_000, 1_000)).toBe(0);
    expect(sampleToRenderMs(1_000, 999)).toBeNull();
    expect(sampleToRenderMs(1_000, Number.NaN)).toBeNull();
  });

  test("each committed sample shows its exact delay from the injected clock as a secondary line", async () => {
    let now = RECEIVED + 37;
    const reads: number[] = [];
    const clock = () => {
      reads.push(now);
      return now;
    };
    const state = new MeterReadState();
    state.accept(meterReply(meterFixture(), RECEIVED), 0);
    const view = render(meterView(state, clock));
    await settle();
    expect(
      region(view).getByText("Display delay (measured): 37 ms"),
    ).toBeDefined();
    expect(reads).toEqual([RECEIVED + 37]);
    expect(
      region(view).getByRole("status", { name: "Resource availability" })
        .textContent,
    ).not.toContain("Display delay");

    now = RECEIVED + 2_000 + 12;
    state.accept(
      meterReply(nextMeter(meterFixture()), RECEIVED + 2_000),
      2_000,
    );
    view.rerender(meterView(state, clock));
    await settle();
    expect(
      region(view).getByText("Display delay (measured): 12 ms"),
    ).toBeDefined();
    expect(
      region(view).queryByText("Display delay (measured): 37 ms"),
    ).toBeNull();
    expect(reads).toEqual([RECEIVED + 37, RECEIVED + 2_012]);
  });

  test("a render clock behind the receipt shows no delay instead of a clamped value", async () => {
    const state = new MeterReadState();
    state.accept(meterReply(meterFixture(), RECEIVED), 0);
    const view = render(meterView(state, () => RECEIVED - 5));
    await settle();
    expect(region(view).queryByText(/Display delay \(measured\)/)).toBeNull();
  });
});

const { createInstallReleaseClient } = await import(
  "@/bridge/install-release-client"
);
const { ResourceCapabilityPanel } = await import(
  "@/dashboard/resource-capability-panel"
);
const { initializeLocale } = await import("@/locale/active-locale");

// ADR-012 and NFR-028 (Phase 5 Lane C): the daemon's resource controls and
// the power hold, read through daemon_capabilities and power_state.
describe("Resource controls and power hold (ADR-012, NFR-028)", () => {
  afterEach(() => initializeLocale({ language: "en-US" }));
  const MACOS = {
    schema_version: 1,
    platform: "macos",
    resource_control: {
      hard_ram_limit: "unsupported",
      hard_process_group_limit: "unsupported",
      process_group_control: "partial",
      admission_priority_control: "supported",
    },
  };
  const power = (fields: Record<string, unknown>) => ({
    schema_version: 1,
    source: "ac",
    low_power_mode: "off",
    thermal_pressure: "nominal",
    sampled_at_ms: T,
    ...fields,
  });
  async function mountPanel(state: Record<string, unknown>) {
    const calls: string[] = [];
    const client = createInstallReleaseClient(async (command) => {
      calls.push(command);
      return {
        data: command === "daemon_capabilities" ? MACOS : state,
        received_at_ms: T,
      };
    });
    const view = render(
      createElement(ResourceCapabilityPanel, {
        client,
        open: true,
        refreshKey: T,
      }),
    );
    await settle();
    return { view, calls };
  }
  const value = (view: ReturnType<typeof render>, term: string) =>
    view.getByText(term).parentElement?.querySelector("dd")?.textContent;

  test("unsupported hard limits read Not supported, never 0% or a meter, beside the supported controls", async () => {
    const { view, calls } = await mountPanel(power({ battery_percent: 100 }));
    expect(calls.sort()).toEqual(["daemon_capabilities", "power_state"]);
    const panel = within(
      view.getByRole("region", { name: "Resource controls" }),
    );
    expect(value(view, "Hard memory limit")).toBe("Not supported");
    expect(value(view, "Hard process-group limit")).toBe("Not supported");
    expect(value(view, "Stopping a job's processes")).toBe(
      "Partial: identity check, then an OS signal",
    );
    expect(value(view, "Admission and priority control")).toBe("Supported");
    expect(panel.queryByRole("meter")).toBeNull();
    expect(panel.queryByRole("progressbar")).toBeNull();
    expect(panel.queryByText(/\b0%/)).toBeNull();
    expect(panel.getByText("On power adapter")).toBeDefined();
    expect(panel.getByText("Battery 100%")).toBeDefined();
    expect(
      panel.getByText("ARC can adjust parallel jobs as it learns."),
    ).toBeDefined();
  });

  test("a power hold names its reason in English and Korean; no battery shows no level", async () => {
    const battery = await mountPanel(
      power({ source: "battery", battery_percent: 40 }),
    );
    expect(
      battery.view.getByText(
        "On battery: ARC is holding parallel jobs steady.",
      ),
    ).toBeDefined();
    expect(battery.view.getByText("Battery 40%")).toBeDefined();
    cleanup();
    const hot = await mountPanel(power({ thermal_pressure: "serious" }));
    expect(
      hot.view.getByText(
        "Running hot: ARC is holding parallel jobs steady until the Mac cools down.",
      ),
    ).toBeDefined();
    // No battery: the level is absent, never 0%.
    expect(hot.view.queryByText(/Battery/)).toBeNull();
    expect(hot.view.queryByText(/%/)).toBeNull();
    cleanup();
    initializeLocale({ language: "ko-KR" });
    const ko = await mountPanel(
      power({ source: "battery", battery_percent: 40, low_power_mode: "on" }),
    );
    expect(
      ko.view.getByText(
        "배터리 사용 중: ARC가 병렬 작업 수를 늘리지 않고 유지합니다.",
      ),
    ).toBeDefined();
    expect(
      ko.view.getByText(
        "저전력 모드: ARC가 병렬 작업 수를 늘리지 않고 유지합니다.",
      ),
    ).toBeDefined();
    expect(value(ko.view, "하드 메모리 제한")).toBe("지원되지 않음");
    expect(value(ko.view, "승인 및 우선순위 제어")).toBe("지원됨");
    cleanup();
    initializeLocale({ language: "en-US" });
    const unknown = await mountPanel(
      power({
        source: "unsupported",
        low_power_mode: "unsupported",
        thermal_pressure: "unsupported",
      }),
    );
    expect(unknown.view.getByText("Power: Not supported")).toBeDefined();
    expect(unknown.view.queryByText(/%/)).toBeNull();
  });
});

// Switch catalogue Lane B (SRS 15.5 L2127 meter.enabled, SRS 15.8): while
// measurement is paused, one status line replaces the Meter values; no
// value cell renders (never a 0), and the next sample after ON shows the
// values again. A failed read never invents a pause.
describe("Meter measurement paused (meter.enabled)", () => {
  const RECEIVED = T + 5_000;
  const PAUSED_AT = T + 1_000;
  const none = { value: null, loading: false, error: null, stale: false };
  const PAUSED_LINE =
    "Measurement paused. Earlier data is kept. Turn on Measure Agent Usage in Settings to resume.";
  type Reply = { enabled: boolean; paused_since_ms: number | null };
  const reader = (replies: (Reply | Error)[]) => {
    const calls: number[] = [];
    return {
      calls,
      measurement: async () => {
        calls.push(calls.length);
        const reply = replies[Math.min(calls.length - 1, replies.length - 1)];
        if (reply === undefined) throw new Error("no scripted reply");
        if (reply instanceof Error) throw reply;
        return {
          data: {
            schema_version: 1 as const,
            enabled: reply.enabled,
            paused_since_ms: reply.paused_since_ms,
          },
          received_at_ms: RECEIVED,
        };
      },
    };
  };
  const view = (
    state: MeterReadState,
    measurement: ReturnType<typeof reader> | null,
  ) =>
    createElement(DesktopMeter, {
      section: state.section,
      vendorResources: none,
      savings: none,
      measurement,
      locale: "en-US",
      timeZone: "UTC",
    });
  const region = (rendered: ReturnType<typeof render>) =>
    within(rendered.getByRole("region", { name: "Resource availability" }));
  const zeroCells = (rendered: ReturnType<typeof render>) =>
    Array.from(rendered.container.querySelectorAll("dd, p")).filter((node) =>
      /^0(\.0+)?( |$)/.test((node.textContent ?? "").trim()),
    );

  test("paused replaces every value with the paused line and its time; ON on the next sample restores them", async () => {
    const state = new MeterReadState();
    state.accept(meterReply(meterFixture(), RECEIVED), 0);
    const paused = reader([
      { enabled: false, paused_since_ms: PAUSED_AT },
      { enabled: true, paused_since_ms: null },
    ]);
    const rendered = render(view(state, paused));
    await settle();
    const metrics = region(rendered);
    expect(metrics.getByText(PAUSED_LINE)).toBeDefined();
    expect(
      metrics.getByRole("status", { name: "Resource availability" })
        .textContent,
    ).toContain("Measurement paused");
    expect(metrics.getByLabelText(/Paused at/)).toBeDefined();
    expect(metrics.queryAllByRole("definition")).toHaveLength(0);
    expect(zeroCells(rendered)).toHaveLength(0);
    expect(metrics.queryByText("Host")).toBeNull();

    // ON: the next received sample re-reads and shows the values again.
    state.accept(
      meterReply(nextMeter(meterFixture()), RECEIVED + 2_000),
      2_000,
    );
    rendered.rerender(view(state, paused));
    await settle();
    expect(paused.calls).toHaveLength(2);
    expect(region(rendered).queryByText(PAUSED_LINE)).toBeNull();
    expect(
      region(rendered).queryAllByRole("definition").length,
    ).toBeGreaterThan(0);
  });

  test("measuring, a failed read and no reader all show the values, never a guessed pause", async () => {
    for (const measurement of [
      reader([{ enabled: true, paused_since_ms: null }]),
      reader([new Error("unsupported")]),
      null,
    ]) {
      const state = new MeterReadState();
      state.accept(meterReply(meterFixture(), RECEIVED), 0);
      const rendered = render(view(state, measurement));
      await settle();
      expect(region(rendered).queryByText(PAUSED_LINE)).toBeNull();
      expect(
        region(rendered).queryAllByRole("definition").length,
      ).toBeGreaterThan(0);
      cleanup();
    }
  });
});
