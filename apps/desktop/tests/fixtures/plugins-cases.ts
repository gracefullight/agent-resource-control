import { expect, test } from "bun:test";
import { createDesktopClient } from "@/bridge/client";
import {
  PLUGINS_CAPABILITY,
  PLUGINS_OPERATION_LIST,
  PLUGINS_SWITCHABLE,
  type PluginCatalogueReport,
  VENDOR_IDS,
  type VendorRecord,
} from "@/bridge/plugins.generated";
import { isPluginCatalogueReport } from "@/bridge/plugins-contract";
// The Rust-generated cases: real descriptors and downgrade::resolve over
// fabricated detections. The daemon and `arcctl plugins list` targets assert
// the served record against `not_discovered`; the CLI renders all three.
import catalogueCases from "../../../../crates/arc-daemon/tests/plugins_descriptors/catalogue-cases.json";
import {
  act,
  advance,
  deferred,
  mountDesktop,
  NativeFixture,
  settle,
  T,
  within,
} from "./desktop-test-harness";
import pluginsWire from "./plugins-wire.json";

type CaseName = keyof typeof catalogueCases.cases;
const CASES = Object.keys(catalogueCases.cases) as CaseName[];
const NOT_OBSERVED = "Unavailable · not observed by ARC";
// A vendor has an ARC adapter when its Rust descriptor says so (the catalogue
// cases are the source); it has a switch when the Rust SWITCHABLE list names it.
const hasAdapter = (record: VendorRecord) =>
  record.descriptor.adapter_version !== null;
const hasSwitch = (record: VendorRecord) =>
  (PLUGINS_SWITCHABLE as readonly string[]).includes(
    record.descriptor.vendor_id,
  );
const httpLink = { url: "http://a.invalid", source: "https://a.invalid" };

export function catalogue(name: CaseName): PluginCatalogueReport {
  const value: unknown = structuredClone(catalogueCases.cases[name]);
  if (!isPluginCatalogueReport(value)) throw new Error(`invalid ${name}`);
  return value;
}
const reply = (data: PluginCatalogueReport, receivedAt = T) => ({
  data,
  received_at_ms: receivedAt,
});

// DEC-003: the desktop decoder accepts exactly the records Rust produces,
// both the arc-ipc wire sample and every Rust catalogue case, and stays
// closed to reordered, truncated, extended or unknown-mode records.
export function registerPluginsContractCases() {
  test("plugins catalogue: generated vocabulary matches the Rust fixtures and the decoder is closed", async () => {
    // Freshness of plugins.generated.ts and plugins-wire.json is checked in Rust (arc-ipc plugins::typescript);
    // catalogue-cases.json in Rust (arc-daemon plugins::descriptors::cases).
    expect(PLUGINS_CAPABILITY).toBe(pluginsWire.capability);
    expect(PLUGINS_OPERATION_LIST).toBe(pluginsWire.operation);
    expect<string[]>([...VENDOR_IDS]).toEqual(pluginsWire.vendorIds);
    const reports: unknown[] = [
      ...pluginsWire.reports,
      ...CASES.map((name) => catalogueCases.cases[name]),
    ];
    expect(reports.length).toBe(pluginsWire.reports.length + 3);
    for (const report of reports) {
      if (!isPluginCatalogueReport(report)) throw new Error("rejected");
      const names = report.vendors.map((v) => v.descriptor.display_name);
      expect(names).toEqual(pluginsWire.displayNames);
      const atFirst = <T>(change: (v: T) => T) => ({
        ...report,
        vendors: report.vendors.map((v, i) => (i === 0 ? change(v as T) : v)),
      });
      const rejected: unknown[] = [
        { ...report, vendors: [...report.vendors].reverse() },
        { ...report, vendors: report.vendors.slice(1) },
        { ...report, source: "fixture" },
        atFirst((v: object) => ({ ...v, mode: "protected" })),
        atFirst((v: { descriptor: object }) => ({
          ...v,
          descriptor: { ...v.descriptor, marketplace_link: httpLink },
        })),
      ];
      for (const value of rejected)
        expect(isPluginCatalogueReport(value)).toBe(false);
      const calls: unknown[] = [];
      const client = createDesktopClient(async (command, args) => {
        calls.push({ command, args });
        return { data: report, received_at_ms: 1 };
      });
      expect<unknown>((await client.pluginsList()).data).toEqual(report);
      expect(calls).toEqual([{ command: "plugins_list", args: undefined }]);
    }
    await expect(
      createDesktopClient(async () => ({
        data: {},
        received_at_ms: 1,
      })).pluginsList(),
    ).rejects.toEqual({ code: "invalid_reply", retryable: false });
  });
}

type View = ReturnType<typeof mountDesktop>;
const plugins = (view: View) =>
  within(view.getByRole("region", { name: "Plugins" }));
const vendor = (view: View, record: VendorRecord) =>
  plugins(view).getByRole("article", { name: record.descriptor.display_name });
async function openPlugins(view: View) {
  await view.user.click(view.getByRole("button", { name: "Plugins" }));
  await settle();
}
async function show(name: CaseName) {
  const native = new NativeFixture();
  native.enqueue("plugins_list", reply(catalogue(name)));
  const view = mountDesktop(native);
  await settle();
  await openPlugins(view);
  return view;
}
function expectDowngraded(view: View, record: VendorRecord) {
  const text = vendor(view, record).textContent ?? "";
  expect(text).toContain(`Coverage: Observe · ${record.mode_reason}`);
  expect(text).not.toMatch(/rewrite|managed/i);
}

export function registerPluginsViewCases() {
  test("Plugins reads the catalogue only when opened and on explicit Refresh, never on Dashboard polling", async () => {
    const native = new NativeFixture();
    const pending = deferred<unknown>();
    native.enqueue(
      "plugins_list",
      () => pending.promise,
      reply(catalogue("discovered"), T + 1),
      reply(catalogue("in_range"), T + 2),
    );
    const view = mountDesktop(native);
    await settle();
    await advance(view.clock, 120_000);
    expect(native.count("plugins_list")).toBe(0);
    const nav = view.getByRole("button", { name: "Plugins" });
    await openPlugins(view);
    expect(nav.getAttribute("aria-current")).toBe("page");
    expect(native.count("plugins_list")).toBe(1);
    expect(plugins(view).getByText("Checking vendors…")).toBeDefined();
    expect(plugins(view).getByText("Not checked yet.")).toBeDefined();
    expect(
      plugins(view).getByText(
        "Refresh reads install locations; it never changes vendor settings. A vendor's switch only pauses ARC's handling; its hook stays installed.",
      ),
    ).toBeDefined();
    await act(async () => {
      pending.resolve(reply(catalogue("not_discovered")));
    });
    await settle();
    expect(plugins(view).queryByText("Checking vendors…")).toBeNull();
    expect(plugins(view).queryByText("Not checked yet.")).toBeNull();
    expect(plugins(view).getByText(/Last checked/)).toBeDefined();
    await advance(view.clock, 120_000);
    expect(native.count("plugins_list")).toBe(1);
    await view.user.click(
      plugins(view).getByRole("button", { name: "Refresh vendors" }),
    );
    await settle();
    expect(native.count("plugins_list")).toBe(2);
    expect(
      plugins(view).getByRole("region", { name: "Discovered (9)" }),
    ).toBeDefined();
    await view.user.click(
      view.getByRole("button", { name: "About / Credits" }),
    );
    await openPlugins(view);
    expect(native.count("plugins_list")).toBe(3);
    expect(plugins(view).getAllByText(/^Coverage: Rewrite/)).toHaveLength(2);
    // Plugins offers Refresh and, for a vendor whose switch the daemon
    // confirms, a switch: no install or Managed action. These cases carry
    // no observed switch, so no switch is offered.
    expect(plugins(view).getAllByRole("button")).toHaveLength(1);
    expect(plugins(view).queryAllByRole("switch")).toHaveLength(0);
  });

  test("Discovered and Not discovered vendors are separate, with scope, version and each detection-unavailable reason", async () => {
    const view = await show("discovered");
    const found = within(
      plugins(view).getByRole("region", { name: "Discovered (9)" }),
    );
    const missing = within(
      plugins(view).getByRole("region", { name: "Not discovered (2)" }),
    );
    for (const name of ["DeepSeek Harness", "OpenCode"])
      expect(missing.getByRole("article", { name })).toBeDefined();
    expect(found.queryByRole("article", { name: "OpenCode" })).toBeNull();
    for (const line of [
      "User: Installed · version 3.0.0 (Claude Code) · /fixture/home/.local/bin/claude",
      "Global: Installed · version 2025.1.1 · /fixture/bin/agent",
      "Project: Installed · version 0.9.0 · /fixture/project/.pi/settings.json",
      "User: Detection unavailable · version query timed out",
      "Global: Detection unavailable · version query failed",
      "User: Detection unavailable · manifest unreadable",
      "Global: Not installed",
    ])
      expect(found.getByText(line)).toBeDefined();
    expect(
      missing.getAllByText(
        "Project: Detection unavailable · project scope not requested",
      ),
    ).toHaveLength(1);
    expect(missing.getByText("No documented location checked")).toBeDefined();
  });

  test("AT-PLG-04: every downgraded vendor shows Observe with its Rust reason and never Rewrite or Managed", async () => {
    for (const name of CASES) {
      const report = catalogue(name);
      const view = await show(name);
      for (const record of report.vendors) {
        const tested =
          name === "in_range" &&
          ["claude-code", "cursor"].includes(record.descriptor.vendor_id);
        expect(record.mode === "rewrite").toBe(tested);
        if (tested)
          expect(vendor(view, record).textContent).toContain(
            `Coverage: Rewrite · ${record.mode_reason}`,
          );
        else expectDowngraded(view, record);
        if (!hasAdapter(record))
          expect(record.mode_reason).toBe("ARC has no adapter for this vendor");
      }
      view.unmount();
    }
    const out = catalogue("discovered").vendors.slice(0, 3);
    expect(out.map((v) => v.mode_reason)).toEqual([
      "version 3.0.0 is outside tested range 2.1.327",
      "version 0.5.0 is outside tested range (none tested)",
      "version 2025.1.1 is outside tested range 2026.11.13",
    ]);
  });

  test("Section 15.8 fields read Unavailable · not observed by ARC, with plain labels and the raw status secondary", async () => {
    const report = catalogue("discovered");
    const view = await show("discovered");
    for (const record of report.vendors) {
      const card = within(vendor(view, record));
      const field = (label: string) =>
        card.getByText(label).nextElementSibling?.textContent;
      const adapter = hasAdapter(record);
      const switchable = hasSwitch(record);
      // A switchable vendor's Enabled field is its switch control,
      // Unavailable without an observed switch; the others keep the
      // read-only field.
      for (const label of [
        ...(switchable ? [] : ["Enabled"]),
        "Connected",
        "Local hook supported",
        "Marketplace link",
        "Policy coverage",
      ])
        expect(field(label)).toBe(NOT_OBSERVED);
      if (switchable) {
        expect(card.queryByText("Enabled")).toBeNull();
        expect(card.queryByRole("switch")).toBeNull();
        expect(card.getByRole("status").textContent).toBe("Unavailable");
      }
      expect(record.descriptor.marketplace_link).toBeNull();
      expect(field("Adapter version")).toBe(adapter ? "1" : NOT_OBSERVED);
      expect(card.queryByText(/^(No|Disabled)$/)).toBeNull();
    }
    const claude = within(vendor(view, report.vendors[0] as VendorRecord));
    expect(
      claude.getByText(/^Before a tool runs · Tested by ARC \(contract\)/),
    ).toBeDefined();
    expect(claude.getAllByText("(contract-test)").length).toBeGreaterThan(0);
    expect(claude.getByText("PreToolUse: Observe")).toBeDefined();
    expect(claude.getByText("PostToolUse: Unsupported")).toBeDefined();
    // Kiro's phase-2 Guard adapter: its tested block is contract-test, its
    // Guard path shows no higher than the resolved Observe, and the hooks it
    // does not handle stay Unsupported.
    const kiro = within(vendor(view, report.vendors[5] as VendorRecord));
    expect(
      kiro.getByText(/^Command blocking · Tested by ARC \(contract\)/),
    ).toBeDefined();
    expect(kiro.getByText("PreToolUse: Observe")).toBeDefined();
    expect(kiro.getByText("PostToolUse: Unsupported")).toBeDefined();
    expect(kiro.queryByText(/^Command rewrite/)).toBeNull();
  });

  test("an unsupported daemon shows the catalogue as unavailable, never as empty", async () => {
    const native = new NativeFixture();
    native.enqueue("plugins_list", () => {
      throw { code: "unsupported", retryable: false };
    });
    const view = mountDesktop(native);
    await settle();
    await openPlugins(view);
    expect(plugins(view).getByText("Unavailable on this daemon")).toBeDefined();
    expect(plugins(view).queryByText(/^Discovered/)).toBeNull();
    expect(plugins(view).queryByText("None")).toBeNull();
  });
}
