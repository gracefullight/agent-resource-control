import { expect, test } from "bun:test";
import { createDesktopClient } from "@/bridge/client";
import type {
  CatalogueInfo,
  PluginCatalogueReport,
} from "@/bridge/plugins.generated";
import { isPluginCatalogueReport } from "@/bridge/plugins-contract";
import catalogueCases from "../../../../crates/arc-daemon/tests/plugins_descriptors/catalogue-cases.json";
// The Rust-generated info case: `not_discovered` with every descriptor's
// CatalogueInfo (arc-daemon plugins::descriptors::info).
import infoCases from "../../../../crates/arc-daemon/tests/plugins_descriptors/catalogue-info-cases.json";
import {
  mountDesktop,
  NativeFixture,
  settle,
  T,
  within,
} from "./desktop-test-harness";
import pluginsWire from "./plugins-wire.json";

// Lane C cases (VND-011 item 1). Registered once each by dashboard.test.ts
// (the Plugins catalogue information), contracts.test.ts (the info wire,
// tests/fixtures/plugins-wire.json `infoReports`, and
// crates/arc-daemon/tests/plugins_descriptors/catalogue-info-cases.json) and
// bridge-client.test.ts (the catalogue_info flag).

// Every vendor has an ARC adapter (the Rust descriptors), so every card's
// next step is its runnable install command, spelt `claude` for Claude Code
// and with the wire id otherwise.
const installCommand = (vendorId: string) =>
  `arcctl hooks install ${vendorId === "claude-code" ? "claude" : vendorId} --scope user`;
const NO_ADAPTER =
  "No ARC adapter; ARC writes no hook configuration for this vendor";

function infoReport(): PluginCatalogueReport {
  const value: unknown = structuredClone(infoCases.cases.not_discovered);
  if (!isPluginCatalogueReport(value)) throw new Error("invalid info case");
  return value;
}

function info(report: PluginCatalogueReport, index: number): CatalogueInfo {
  const value = report.vendors[index]?.descriptor.info;
  if (!value) throw new Error(`no info at ${index}`);
  return value;
}

export function registerPluginsCatalogueInfoViewCases() {
  test("VND-011: each Plugins card shows name, summary, vendor OS apart from ARC-tested OS, permissions and the call to action", async () => {
    const report = infoReport();
    const native = new NativeFixture();
    native.enqueue("plugins_list", { data: report, received_at_ms: T });
    const view = mountDesktop(native);
    await settle();
    await view.user.click(view.getByRole("button", { name: "Plugins" }));
    await settle();
    expect(native.calls.filter((c) => c.command === "plugins_list")).toEqual([
      { command: "plugins_list", args: { catalogue_info: true } },
    ]);
    const plugins = within(view.getByRole("region", { name: "Plugins" }));
    for (const record of report.vendors) {
      const d = record.descriptor;
      const article = plugins.getByRole("article", { name: d.display_name });
      const card = within(article);
      const about = within(
        card.getByRole("region", { name: "About this vendor" }),
      );
      const field = (label: string) =>
        about.getByText(label).nextElementSibling?.textContent;
      const i = d.info as CatalogueInfo;
      expect(field("Summary")).toBe(i.summary);
      expect(field("Permissions")).toBe(i.permission_description);
      expect(field("Next step")).toBe(i.call_to_action.text);
      expect(d.adapter_version).not.toBeNull();
      const command = installCommand(d.vendor_id);
      expect(i.call_to_action.kind).toBe("install_command");
      expect(i.call_to_action.text).toBe(command);
      expect(about.getByText(command).tagName).toBe("CODE");
      // ARC-tested macOS only where the vendor's own page names macOS.
      expect(field("ARC tested on")).toBe(
        i.vendor_os.includes("macos") ? "macOS" : "Not tested by ARC",
      );
      expect(card.queryByText(NO_ADAPTER)).toBeNull();
      // The information itself makes no support claim and names no grade.
      expect(
        card.getByRole("region", { name: "About this vendor" }).textContent ??
          "",
      ).not.toMatch(/support|rewrite|managed/i);
    }
    const claude = within(
      plugins.getByRole("article", { name: "Claude Code" }),
    );
    expect(
      claude.getByText("Vendor runs on").nextElementSibling?.textContent,
    ).toBe("macOS, Linux, Windows");
    const codex = within(plugins.getByRole("article", { name: "Codex" }));
    expect(
      codex.getByText("Vendor runs on").nextElementSibling?.textContent,
    ).toBe("macOS, Linux");
    const grok = within(plugins.getByRole("article", { name: "Grok Build" }));
    expect(
      grok.getByText("Vendor runs on").nextElementSibling?.textContent,
    ).toBe("Not documented by the vendor");
    // The view installs nothing: Refresh stays the only action.
    expect(plugins.getAllByRole("button")).toHaveLength(1);
  });

  test("VND-011: a daemon that serves no catalogue information shows no info section", async () => {
    const report: unknown = structuredClone(
      catalogueCases.cases.not_discovered,
    );
    const native = new NativeFixture();
    native.enqueue("plugins_list", { data: report, received_at_ms: T });
    const view = mountDesktop(native);
    await settle();
    await view.user.click(view.getByRole("button", { name: "Plugins" }));
    await settle();
    const plugins = within(view.getByRole("region", { name: "Plugins" }));
    expect(plugins.getAllByRole("article")).toHaveLength(11);
    expect(
      plugins.queryByRole("region", { name: "About this vendor" }),
    ).toBeNull();
  });
}

export function registerPluginsCatalogueInfoContractCases() {
  test("VND-011: the decoder accepts the Rust info records and rejects any call to action, OS or text outside the rules", () => {
    expect<unknown>(pluginsWire.infoCapability).toBe(
      "plugins.catalogue.info.v1",
    );
    for (const value of [
      ...pluginsWire.infoReports,
      infoCases.cases.not_discovered,
    ])
      expect(isPluginCatalogueReport(value)).toBe(true);
    // A protocol-1 reply (no info key) stays valid.
    expect(isPluginCatalogueReport(catalogueCases.cases.not_discovered)).toBe(
      true,
    );
    const report = infoReport();
    expect(report.vendors.every((v) => v.descriptor.info)).toBe(true);
    const change = (index: number, edit: (i: CatalogueInfo) => object) => ({
      ...report,
      vendors: report.vendors.map((v, n) =>
        n === index
          ? {
              ...v,
              descriptor: { ...v.descriptor, info: edit(info(report, index)) },
            }
          : v,
      ),
    });
    const grok = 4;
    const kiro = 5;
    // The info of a descriptor without an adapter must be a no-adapter
    // statement: Kiro's install command is rejected once its adapter goes.
    const withoutAdapter = {
      ...report,
      vendors: report.vendors.map((v, n) =>
        n === kiro
          ? { ...v, descriptor: { ...v.descriptor, adapter_version: null } }
          : v,
      ),
    };
    const rejected: unknown[] = [
      withoutAdapter,
      change(kiro, (i) => ({
        ...i,
        call_to_action: { kind: "no_adapter", text: "Run arcctl to set up." },
      })),
      change(kiro, (i) => ({
        ...i,
        call_to_action: { kind: "no_adapter", text: NO_ADAPTER },
      })),
      // Grok Build's page names no OS, so ARC claims no tested OS for it.
      change(grok, (i) => ({ ...i, arc_tested_os: ["macos"] })),
      change(0, (i) => ({
        ...i,
        call_to_action: { kind: "no_adapter", text: NO_ADAPTER },
      })),
      change(0, (i) => ({
        ...i,
        call_to_action: { kind: "install_command", text: "Install it." },
      })),
      // ARC-tested OS must be one the vendor documents (Codex: macOS, Linux).
      change(1, (i) => ({ ...i, arc_tested_os: ["windows"] })),
      change(1, (i) => ({ ...i, vendor_os: ["linux", "linux"] })),
      change(1, (i) => ({ ...i, vendor_os: ["beos"] })),
      change(2, (i) => ({ ...i, summary: "" })),
      change(2, (i) => ({ ...i, summary: "a\u0007b" })),
      change(2, (i) => ({ ...i, summary: "x".repeat(513) })),
      change(2, (i) => ({ ...i, source: "fixture" })),
    ];
    for (const value of rejected)
      expect(isPluginCatalogueReport(value)).toBe(false);
  });
}

export function registerPluginsCatalogueInfoClientCases() {
  test("pluginsList sends the catalogue_info flag only when asked", async () => {
    const calls: unknown[] = [];
    const client = createDesktopClient(async (command, args) => {
      calls.push({ command, args });
      throw { code: "unsupported", retryable: false };
    });
    for (const options of [
      undefined,
      { catalogueInfo: false },
      { catalogueInfo: true },
    ])
      await expect(client.pluginsList(options)).rejects.toMatchObject({
        code: "unsupported",
      });
    expect(calls).toEqual([
      { command: "plugins_list", args: undefined },
      { command: "plugins_list", args: undefined },
      { command: "plugins_list", args: { catalogue_info: true } },
    ]);
  });
}
