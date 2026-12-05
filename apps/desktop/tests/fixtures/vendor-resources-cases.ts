import { expect, test } from "bun:test";
import type {
  VendorMetric,
  VendorResources,
} from "@/bridge/vendor-resources.types";
import { isVendorResources } from "@/bridge/vendor-resources-contract";
import { formatCoreSeconds } from "@/dashboard/vendor-resources-panel";
import { VendorResourcesReadState } from "@/dashboard/vendor-resources-read-state";
import {
  act,
  deferred,
  mountDesktop,
  NativeFixture,
  settle,
  T,
  within,
} from "./desktop-test-harness";

const metric = (
  value: number | null,
  availability: VendorMetric["availability"],
  basis = "tree_samples",
): VendorMetric => ({
  value,
  availability,
  basis,
  reason: value === null ? "not_sampled" : null,
  measured_jobs: value === null ? 0 : 1,
  eligible_jobs: 1,
});
function resources(): VendorResources {
  return {
    from_ms: T - 86_400_000,
    to_ms: T,
    remote_jobs: 2,
    active_sessions: {
      value: null,
      availability: "unavailable",
      reason: "session_state_not_observed",
    },
    groups: [
      {
        vendor: "claude-code",
        jobs: 1,
        cpu_core_seconds: metric(2.5, "complete", "waited_rusage"),
        memory_peak_bytes: metric(1_048_576, "partial"),
        disk_write_bytes: metric(null, "unavailable"),
      },
      {
        vendor: "none",
        jobs: 2,
        cpu_core_seconds: { ...metric(0.002, "partial"), eligible_jobs: 2 },
        memory_peak_bytes: { ...metric(1024, "partial"), eligible_jobs: 2 },
        disk_write_bytes: { ...metric(40, "partial"), eligible_jobs: 2 },
      },
    ],
  };
}
const reply = (data: VendorResources) => ({ data, received_at_ms: T });
const panel = (v: ReturnType<typeof mountDesktop>) =>
  within(v.getByRole("region", { name: "Local resource use by vendor" }));

export function registerVendorResourcesCases() {
  test("registered Meter presents vendor range, units, quality and excluded work", async () => {
    const native = new NativeFixture();
    native.enqueue("meter_vendor_resources", reply(resources()));
    const v = mountDesktop(native);
    await settle();
    const p = panel(v);
    expect(native.count("meter_vendor_resources")).toBe(1);
    expect(p.getByText("Claude Code · 1 job")).toBeDefined();
    expect(p.getByText("No vendor attribution · 2 jobs")).toBeDefined();
    expect(p.getByText("2.50 core·s")).toBeDefined();
    // The partial 0.002 is a lower bound: never shown as "<0.01".
    expect(p.getByText("More than 0 core·s")).toBeDefined();
    expect(p.queryByText("<0.01 core·s")).toBeNull();
    expect(p.getByText("1,048,576 bytes")).toBeDefined();
    expect(p.getByText("40 bytes")).toBeDefined();
    expect(p.getAllByText(/Partial · lower bound/).length).toBeGreaterThan(1);
    expect(
      p.getByText(/Complete · 1 of 1 eligible jobs · waited process usage/),
    ).toBeDefined();
    expect(p.getByText("Remote jobs excluded: 2")).toBeDefined();
    expect(
      p.getByText(
        "Active sessions: Unavailable · session state was not observed",
      ),
    ).toBeDefined();
    expect(
      p
        .getByLabelText("Exact time for Vendor usage range start")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(resources().from_ms).toISOString());
    expect(
      p
        .getByLabelText("Exact time for Vendor usage range end")
        .querySelector("time")
        ?.getAttribute("datetime"),
    ).toBe(new Date(resources().to_ms).toISOString());
    expect(
      p.getByText(/largest per-job peak, not a concurrent total/),
    ).toBeDefined();
    expect(p.queryByText(/\$/)).toBeNull();
    expect(native.maxInFlight).toBe(1);
  });

  test("CPU lower bounds are never rounded up and tiny totals are marked", () => {
    const cases: [number, VendorMetric["availability"], string][] = [
      [1.006, "partial", "At least 1.00 core·s"],
      [1.999, "partial", "At least 1.99 core·s"],
      [2.5, "partial", "At least 2.50 core·s"],
      [0.04 + 0.005 + 0.005, "partial", "At least 0.04 core·s"],
      [1.0099999999999998, "partial", "At least 1.00 core·s"],
      [1.01, "partial", "At least 1.01 core·s"],
      [0.01, "partial", "At least 0.01 core·s"],
      [0.009999999999999998, "partial", "More than 0 core·s"],
      [0.002, "partial", "More than 0 core·s"],
      [Number.MIN_VALUE, "partial", "More than 0 core·s"],
      [0, "partial", "At least 0.00 core·s"],
      [
        Number.MAX_SAFE_INTEGER,
        "partial",
        "At least 9007199254740991.00 core·s",
      ],
      [1.006, "complete", "1.01 core·s"],
      [0.002, "complete", "<0.01 core·s"],
      [0, "complete", "0.00 core·s"],
    ];
    for (const [value, availability, text] of cases) {
      expect(formatCoreSeconds(metric(value, availability))).toBe(text);
    }
    expect(formatCoreSeconds(metric(null, "unavailable"))).toBe("Unavailable");
  });

  test("partial CPU display does not exceed values near hundredths", () => {
    const bits = new DataView(new ArrayBuffer(8));
    for (let i = 1; i <= 1_000; i++) {
      const boundary = i / 100;
      bits.setFloat64(0, boundary);
      bits.setBigUint64(0, bits.getBigUint64(0) - 1n);
      const previous = bits.getFloat64(0);
      for (const value of [previous, boundary]) {
        const text = formatCoreSeconds(metric(value, "partial"));
        if (text === "More than 0 core·s") {
          expect(value).toBeGreaterThan(0);
        } else {
          const shown = /^At least (\d+\.\d{2}) core·s$/.exec(text);
          expect(shown).not.toBeNull();
          expect(Number(shown?.[1])).toBeLessThanOrEqual(value);
        }
      }
    }
  });

  test("a partial CPU lower bound renders without exceeding the recorded value", async () => {
    const data = resources();
    const first = data.groups[0];
    if (!first) throw new Error("Missing synthetic vendor");
    first.cpu_core_seconds = metric(1.006, "partial");
    const native = new NativeFixture();
    native.enqueue("meter_vendor_resources", reply(data));
    const v = mountDesktop(native);
    await settle();
    const claude = within(
      panel(v).getByRole("region", { name: "Claude Code" }),
    );
    expect(claude.getByText("At least 1.00 core·s")).toBeDefined();
    expect(claude.queryByText(/1\.01/)).toBeNull();
  });

  test("a fractional CPU sum below a hundredth boundary is shown as a lower bound", async () => {
    const boundary = 0.04 + 0.005 + 0.005;
    expect(boundary).toBeLessThan(0.05);
    const data = resources();
    const first = data.groups[0];
    if (!first) throw new Error("Missing synthetic vendor");
    first.cpu_core_seconds = metric(boundary, "partial");
    const native = new NativeFixture();
    native.enqueue("meter_vendor_resources", reply(data));
    const v = mountDesktop(native);
    await settle();
    const claude = within(
      panel(v).getByRole("region", { name: "Claude Code" }),
    );
    expect(claude.getByText("At least 0.04 core·s")).toBeDefined();
    expect(claude.queryByText("At least 0.05 core·s")).toBeNull();
  });

  test("unavailable vendor metrics remain unavailable, never zero", async () => {
    const data = resources();
    const first = data.groups[0];
    if (!first) throw new Error("Missing synthetic vendor");
    first.cpu_core_seconds = {
      ...metric(null, "unavailable"),
      reason: "no_recorded_report",
    };
    const native = new NativeFixture();
    native.enqueue("meter_vendor_resources", reply(data));
    const v = mountDesktop(native);
    await settle();
    const p = panel(v);
    const claude = within(p.getByRole("region", { name: "Claude Code" }));
    expect(claude.getAllByText("Unavailable").length).toBe(2);
    expect(claude.queryByText("0.00 core·s")).toBeNull();
  });

  test("an old peer is shown as unavailable without blocking other reads", async () => {
    const native = new NativeFixture();
    const v = mountDesktop(native);
    await settle();
    expect(panel(v).getByText("Unavailable on this daemon")).toBeDefined();
    expect(v.getByText("Daemon connected")).toBeDefined();
    expect(native.count("meter_vendor_resources")).toBe(1);
  });

  test("a pending refresh marks the retained range stale until a new receipt", async () => {
    const native = new NativeFixture();
    native.enqueue("meter_vendor_resources", reply(resources()));
    const v = mountDesktop(native);
    await settle();
    const pending = deferred<unknown>();
    native.enqueue("meter_vendor_resources", () => pending.promise);
    await v.user.click(v.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(panel(v).getByText("Stale")).toBeDefined();
    await act(async () => pending.resolve(reply(resources())));
    await settle();
    expect(panel(v).queryByText("Stale")).toBeNull();
  });

  test("vendor freshness expires against the controller clock", async () => {
    const native = new NativeFixture();
    native.enqueue("meter_vendor_resources", reply(resources()));
    const state = new VendorResourcesReadState();
    await state.read(
      native.client,
      () => true,
      () => {},
      () => 100,
    );
    expect(state.expire(150, 100)).toBe(50);
    expect(state.section.stale).toBe(false);
    expect(state.expire(200, 100)).toBeNull();
    expect(state.section.stale).toBe(true);
  });

  test("vendor reply validation rejects impossible quality, private and unsafe values", () => {
    expect(isVendorResources(resources())).toBe(true);
    const bad = structuredClone(resources());
    const first = bad.groups[0];
    if (!first) throw new Error("Missing synthetic vendor");
    first.cpu_core_seconds.measured_jobs = 2;
    expect(isVendorResources(bad)).toBe(false);
    expect(isVendorResources({ ...resources(), private: "secret" })).toBe(
      false,
    );
    expect(
      isVendorResources({
        ...resources(),
        remote_jobs: Number.MAX_SAFE_INTEGER + 1,
      }),
    ).toBe(false);
    expect(
      isVendorResources({
        ...resources(),
        active_sessions: { value: 3, availability: "available", reason: null },
      }),
    ).toBe(false);
  });
}
