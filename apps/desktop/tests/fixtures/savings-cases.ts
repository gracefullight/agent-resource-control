import { expect, test } from "bun:test";
import type { SavingsReport } from "@/bridge/savings.types";
import { isSavingsReport } from "@/bridge/savings-contract";
import {
  mountDesktop,
  NativeFixture,
  settle,
  T,
  within,
} from "./desktop-test-harness";

const sample: SavingsReport = {
  estimate: {
    availability: "available",
    label: "Estimated",
    baseline: {
      id: "a".repeat(32),
      mode: "off",
      workload_digest: "b".repeat(64),
      workload_revision: "f".repeat(64),
      scope_digest: "c".repeat(64),
      started_at_ms: 100,
      finished_at_ms: 101,
      elapsed_ns: 20,
      managed_job_id: null,
      outcome: { kind: "EXITED", code: 0 },
      basis: "monotonic_spawn_to_exit_wall_time",
    },
    observation: {
      id: "d".repeat(32),
      mode: "on",
      workload_digest: "b".repeat(64),
      workload_revision: "f".repeat(64),
      scope_digest: "c".repeat(64),
      started_at_ms: 102,
      finished_at_ms: 103,
      elapsed_ns: 30,
      managed_job_id: "e".repeat(32),
      outcome: { kind: "EXITED", code: 0 },
      basis: "monotonic_spawn_to_exit_wall_time",
    },
    saved_ns: -10,
    saved_percent: -50,
    model_basis: "monotonic_spawn_to_exit_wall_time",
  },
  reclaimed_bytes: 4096,
  reclaimed_label: "Measured",
  reclaimed_availability: "partial",
  reclaimed_reason: "incomplete_records",
  reclaimed_measured_operations: 1,
  reclaimed_eligible_operations: 2,
  reclaimed_from_ms: 10,
  reclaimed_to_ms: 110,
};
export function registerSavingsCases() {
  test("registered dashboard shows negative Estimated comparison and separate Measured reclaim", async () => {
    const native = new NativeFixture();
    native.enqueue("meter_savings", { data: sample, received_at_ms: T });
    const view = mountDesktop(native);
    await settle();
    expect(native.count("meter_savings")).toBe(1);
    const panel = within(view.getByRole("region", { name: "Savings" }));
    expect(
      panel.getByText(/Performance: Estimated -50.00% \(-10 ns\)/),
    ).toBeDefined();
    expect(
      panel.getByText(/Sample: one ARC-off baseline and one ARC-on/),
    ).toBeDefined();
    expect(panel.getByText(/Formula:/)).toBeDefined();
    expect(panel.getByText(/Workload revision:/).textContent).toContain(
      "f".repeat(64),
    );
    expect(panel.getByText(/Declared scope digest/).textContent).toContain(
      "c".repeat(64),
    );
    const reclaimed = panel.getByText(/Storage reclaimed: Measured/);
    expect(reclaimed.textContent).toContain(`${(4096).toLocaleString()} bytes`);
    expect(reclaimed.textContent).toContain("partial; 1 of 2");
  });
  test("registered dashboard distinguishes missing baseline and old peer", async () => {
    const unavailable: SavingsReport = {
      ...sample,
      estimate: { availability: "unavailable", reason: "missing_baseline" },
      reclaimed_bytes: null,
      reclaimed_label: null,
      reclaimed_availability: "unavailable",
      reclaimed_reason: "no_recorded_reclaim",
      reclaimed_measured_operations: 0,
      reclaimed_eligible_operations: 0,
    };
    const native = new NativeFixture();
    native.enqueue("meter_savings", { data: unavailable, received_at_ms: T });
    const view = mountDesktop(native);
    await settle();
    const panel = within(view.getByRole("region", { name: "Savings" }));
    expect(
      panel.getByText("Performance: Unavailable (missing baseline)."),
    ).toBeDefined();
    expect(panel.getByText(/Storage reclaimed: Unavailable/)).toBeDefined();
    const unverified = new NativeFixture();
    unverified.enqueue("meter_savings", {
      data: {
        ...unavailable,
        estimate: {
          availability: "unavailable",
          reason: "workload_revision_unverified",
        },
      },
      received_at_ms: T,
    });
    const changed = mountDesktop(unverified);
    await settle();
    expect(
      within(changed.container).getByText(
        "Performance: Unavailable (workload revision unverified).",
      ),
    ).toBeDefined();
    const old = mountDesktop(new NativeFixture());
    await settle();
    expect(
      within(old.container).getByText(
        "Savings unavailable on this connection.",
      ),
    ).toBeDefined();
  });
  test("savings validator rejects inconsistent comparison and quality", () => {
    expect(isSavingsReport(sample)).toBe(true);
    const wrong = structuredClone(sample);
    if (wrong.estimate.availability !== "available") throw new Error("fixture");
    wrong.estimate.saved_ns = 10;
    expect(isSavingsReport(wrong)).toBe(false);
    wrong.estimate.saved_ns = -10;
    wrong.estimate.observation.workload_digest = "e".repeat(64);
    expect(isSavingsReport(wrong)).toBe(false);
    const revised = structuredClone(sample);
    if (revised.estimate.availability !== "available")
      throw new Error("fixture");
    revised.estimate.observation.workload_revision = "0".repeat(64);
    expect(isSavingsReport(revised)).toBe(false);
    revised.estimate.observation.workload_revision = null;
    revised.estimate.baseline.workload_revision = null;
    expect(isSavingsReport(revised)).toBe(false);
    expect(isSavingsReport({ ...sample, reclaimed_bytes: -1 })).toBe(false);
  });
}
