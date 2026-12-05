import { expect, test } from "bun:test";
import { createDesktopClient } from "@/bridge/client";
import {
  isPluginSwitchMutation,
  isPluginSwitchState,
  isSetPluginSwitchRequest,
} from "@/bridge/plugin-switch-contract";
import {
  PLUGINS_SWITCHABLE,
  type PluginCatalogueReport,
  type PluginSwitchMutation,
} from "@/bridge/plugins.generated";
import type { DesktopCommand } from "@/bridge/types";
import { pluginsSwitchMessages as m } from "@/plugins/plugins-switch-messages";
import {
  act,
  deferred,
  mountDesktop,
  NativeFixture,
  settle,
  T,
  within,
} from "./desktop-test-harness";
import { catalogue } from "./plugins-cases";
import pluginsWire from "./plugins-wire.json";

// Lane A cases (VND-014, ADR-004). Registered once each by dashboard.test.ts
// (the Plugins switch control), contracts.test.ts (plugins.switch.v1 wire)
// and bridge-client.test.ts (the registered plugins_switch_set call).

type Vendor = (typeof PLUGINS_SWITCHABLE)[number];
// Display names come from the Rust wire sample, in VendorId::ALL order.
const NAMES = Object.fromEntries(
  pluginsWire.vendorIds.map((id, index) => [
    id,
    pluginsWire.displayNames[index],
  ]),
) as Record<Vendor, string>;

// A Rust catalogue case whose switchable vendors carry observed switches.
function withSwitches(
  values: Partial<Record<Vendor, boolean>>,
  base = catalogue("not_discovered"),
): PluginCatalogueReport {
  const report = structuredClone(base);
  for (const record of report.vendors) {
    const value = values[record.descriptor.vendor_id as Vendor];
    if (value !== undefined)
      record.enabled = { availability: "observed", value };
  }
  return report;
}
const listed = (report: PluginCatalogueReport, receivedAt = T) => ({
  data: report,
  received_at_ms: receivedAt,
});
const mutation = (
  vendor: Vendor,
  before: boolean,
  after: boolean,
  revision: number,
): PluginSwitchMutation => ({
  vendor,
  before,
  after,
  changed: before !== after,
  switch: { vendor, enabled: after, revision, updated_at_ms: T },
});
const ALL_ON = Object.fromEntries(
  PLUGINS_SWITCHABLE.map((vendor) => [vendor, true]),
) as Record<Vendor, boolean>;

type View = ReturnType<typeof mountDesktop>;
const card = (view: View, name: string) =>
  within(
    within(view.getByRole("region", { name: "Plugins" })).getByRole("article", {
      name,
    }),
  );
const control = (view: View, name: string) =>
  card(view, name).getByRole("switch", { name: `Handle ${name} with ARC` });
const status = (view: View, name: string) =>
  card(view, name).getByRole("status").textContent;

async function open(native: NativeFixture) {
  const view = mountDesktop(native);
  await settle();
  await view.user.click(view.getByRole("button", { name: "Plugins" }));
  await settle();
  return view;
}

export function registerPluginsSwitchViewCases() {
  test("VND-014 switch: ON and OFF come from the daemon, with one switch per switchable vendor", async () => {
    const native = new NativeFixture();
    native.enqueue(
      "plugins_list",
      listed(withSwitches({ ...ALL_ON, cursor: false })),
    );
    const view = await open(native);
    for (const vendor of PLUGINS_SWITCHABLE.filter((v) => v !== "cursor")) {
      expect(control(view, NAMES[vendor]).getAttribute("aria-checked")).toBe(
        "true",
      );
      expect(status(view, NAMES[vendor])).toBe(m.on);
    }
    expect(control(view, "Cursor").getAttribute("aria-checked")).toBe("false");
    expect(status(view, "Cursor")).toBe(m.off);
    // The read-only Enabled field is replaced for every switchable vendor
    // and kept for any vendor without a switch.
    for (const record of catalogue("not_discovered").vendors) {
      const vendor = record.descriptor.vendor_id;
      const name = NAMES[vendor as Vendor];
      if ((PLUGINS_SWITCHABLE as readonly string[]).includes(vendor)) {
        expect(card(view, name).queryByText("Enabled")).toBeNull();
        expect(control(view, name)).toBeDefined();
      } else {
        expect(card(view, name).queryByRole("switch")).toBeNull();
        expect(card(view, name).getByText("Enabled")).toBeDefined();
      }
    }
    expect(native.count("plugins_switch_set")).toBe(0);
    // No confirmation dialog or other extra control.
    expect(view.queryByRole("dialog")).toBeNull();
  });

  test("VND-014 switch: one Applying… request at a time, then the committed value", async () => {
    const native = new NativeFixture();
    const write = deferred<unknown>();
    native.enqueue("plugins_list", listed(withSwitches(ALL_ON)));
    native.enqueue("plugins_switch_set", () => write.promise);
    const view = await open(native);
    const cursor = control(view, "Cursor");
    await view.user.click(cursor);
    await settle();
    expect(status(view, "Cursor")).toBe(`${m.applying} · ${m.on}`);
    expect(cursor.getAttribute("aria-checked")).toBe("true");
    expect(cursor.getAttribute("aria-busy")).toBe("true");
    await view.user.click(cursor);
    await settle();
    expect(native.count("plugins_switch_set")).toBe(1);
    const call = native.calls.find((c) => c.command === "plugins_switch_set");
    expect(call?.args).toEqual({
      request: { vendor: "cursor", enabled: false },
    });
    await act(async () =>
      write.resolve({
        data: mutation("cursor", true, false, 1),
        received_at_ms: T + 1,
      }),
    );
    await settle();
    expect(cursor.getAttribute("aria-checked")).toBe("false");
    expect(cursor.getAttribute("aria-busy")).toBe("false");
    expect(status(view, "Cursor")).toBe(m.off);
    // Only Cursor changed; no catalogue re-read was needed.
    expect(control(view, "Codex").getAttribute("aria-checked")).toBe("true");
    expect(native.count("plugins_list")).toBe(1);
  });

  test("VND-014 switch: a refused request keeps the confirmed value", async () => {
    const native = new NativeFixture();
    native.enqueue("plugins_list", listed(withSwitches(ALL_ON)));
    native.enqueue("plugins_switch_set", () => {
      throw { code: "rejected", retryable: false };
    });
    const view = await open(native);
    await view.user.click(control(view, "Codex"));
    await settle();
    expect(control(view, "Codex").getAttribute("aria-checked")).toBe("true");
    expect(status(view, "Codex")).toBe(`${m.rejected} · ${m.on}`);
    expect(native.count("plugins_list")).toBe(1);
  });

  test("VND-014 switch: a lost acknowledgement is Unavailable until the daemon is read again", async () => {
    const native = new NativeFixture();
    const reread = deferred<unknown>();
    native.enqueue(
      "plugins_list",
      listed(withSwitches(ALL_ON)),
      () => reread.promise,
    );
    native.enqueue("plugins_switch_set", () => {
      throw { code: "uncertain", retryable: false };
    });
    const view = await open(native);
    await view.user.click(control(view, "Cursor"));
    await settle();
    // Never the last value: no switch, Unavailable, and one catalogue read.
    expect(card(view, "Cursor").queryByRole("switch")).toBeNull();
    expect(status(view, "Cursor")).toBe(`${m.uncertain} · ${m.unavailable}`);
    expect(native.count("plugins_list")).toBe(2);
    await act(async () =>
      reread.resolve(listed(withSwitches({ ...ALL_ON, cursor: false }), T + 5)),
    );
    await settle();
    expect(control(view, "Cursor").getAttribute("aria-checked")).toBe("false");
    expect(status(view, "Cursor")).toBe(m.off);
  });

  test("VND-014 switch: Unavailable when the daemon cannot be read or does not observe the switch", async () => {
    const native = new NativeFixture();
    native.enqueue(
      "plugins_list",
      listed(withSwitches({ "claude-code": false })),
      () => {
        throw { code: "busy", retryable: true };
      },
    );
    const view = await open(native);
    // An unobserved switch is Unavailable, never ON or OFF.
    expect(card(view, "Codex").queryByRole("switch")).toBeNull();
    expect(status(view, "Codex")).toBe(m.unavailable);
    expect(control(view, "Claude Code").getAttribute("aria-checked")).toBe(
      "false",
    );
    // A failed refresh hides even the last confirmed value.
    await view.user.click(
      view.getByRole("button", { name: "Refresh vendors" }),
    );
    await settle();
    expect(card(view, "Claude Code").queryByRole("switch")).toBeNull();
    expect(status(view, "Claude Code")).toBe(m.unavailable);
    expect(native.count("plugins_switch_set")).toBe(0);
  });
}

export function registerPluginsSwitchContractCases() {
  test("plugins.switch.v1 wire: the Rust samples decode and replies are bound to their request", () => {
    expect<string[]>([...PLUGINS_SWITCHABLE]).toEqual(pluginsWire.switchable);
    const [request] = pluginsWire.switch.requests;
    if (!isSetPluginSwitchRequest(request)) throw new Error("request");
    for (const state of pluginsWire.switch.states)
      expect(isPluginSwitchState(state)).toBe(true);
    for (const sample of pluginsWire.switch.mutations)
      expect(isPluginSwitchMutation(sample, request)).toBe(true);
    const [committed] = pluginsWire.switch.mutations;
    for (const broken of [
      { ...committed, vendor: "codex" },
      { ...committed, after: true },
      { ...committed, changed: false },
      { ...committed, extra: 1 },
      { ...committed, switch: { ...committed?.switch, enabled: true } },
    ])
      expect(isPluginSwitchMutation(broken, request)).toBe(false);
    // A default-ON state carries no timestamp; an OFF state never lacks one.
    expect(
      isPluginSwitchState({ vendor: "cursor", enabled: false, revision: 0 }),
    ).toBe(false);
    expect(
      isPluginSwitchState({ vendor: "kiro", enabled: true, revision: 0 }),
    ).toBe(true);
    expect(
      isPluginSwitchState({
        vendor: "not-a-vendor",
        enabled: true,
        revision: 0,
      }),
    ).toBe(false);
  });
}

export function registerPluginsSwitchClientCases() {
  test("plugins_switch_set refuses a vendor without a switch before invoking", async () => {
    const calls: DesktopCommand[] = [];
    const client = createDesktopClient(async (command) => {
      calls.push(command);
      return {};
    });
    for (const request of [
      { vendor: "not-a-vendor", enabled: false },
      { vendor: "cursor", enabled: "no" },
      { vendor: "cursor", enabled: false, extra: 1 },
    ])
      await expect(
        client.pluginsSwitchSet(request as never),
      ).rejects.toMatchObject({ code: "invalid_request" });
    expect(calls).toEqual([]);
  });

  test("plugins_switch_set sends the one request and accepts only its own committed reply", async () => {
    const request = { vendor: "cursor", enabled: false } as const;
    const replies: unknown[] = [
      { data: mutation("cursor", true, false, 1), received_at_ms: T },
      { data: mutation("codex", true, false, 1), received_at_ms: T },
    ];
    const calls: unknown[] = [];
    const client = createDesktopClient(async (command, args) => {
      calls.push({ command, args });
      return replies.shift();
    });
    const reply = await client.pluginsSwitchSet(request);
    expect(reply.data.switch.enabled).toBe(false);
    expect(calls).toEqual([
      { command: "plugins_switch_set", args: { request } },
    ]);
    await expect(client.pluginsSwitchSet(request)).rejects.toMatchObject({
      code: "invalid_reply",
    });
  });
}
