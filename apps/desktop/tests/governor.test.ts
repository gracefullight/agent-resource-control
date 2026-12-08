import { afterEach, describe, expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import type {
  GovernorMutationResult,
  GovernorSwitchState,
  SetGovernorSwitchRequest,
} from "@/bridge/governor.generated";
import type { JobDetail } from "@/bridge/types";
import { governorMessages as m } from "@/dashboard/governor-messages";
import { GovernorSwitchStateOwner } from "@/dashboard/governor-switch-state";
import {
  A,
  act,
  advance,
  cleanup,
  clone,
  createElement,
  deferred,
  fireEvent,
  found,
  golden,
  mountDesktop,
  NativeFixture,
  render,
  settle,
  T,
  within,
} from "./fixtures/desktop-test-harness";
import { memoryJob, policyReply } from "./fixtures/memory-policy-fixture";
import { meterFixture, meterReply } from "./fixtures/meter-fixture";
import { SweepSwitchFixture } from "./fixtures/settings-learning-fixture";

// After the harness install: the panel's Base UI modules load with the DOM.
const { SweeperSwitchesPanel } = await import(
  "@/sweeper/sweeper-switches-panel"
);

// Deterministic DOM/socket DTO fixtures. These are not production-daemon child proof.
afterEach(cleanup);
const state = (enabled = true, revision = 4): GovernorSwitchState => ({
  key: "governor.enabled",
  enabled,
  revision,
  updated_at_ms: T,
});
const reply = (s = state(), result?: GovernorMutationResult) => ({
  data: { switch: s, ...(result ? { mutation_result: result } : {}) },
  received_at_ms: T,
});
const committed = (
  request: SetGovernorSwitchRequest,
  enabled = request.enabled,
  revision = request.expected_revision + 1,
): GovernorMutationResult => ({
  status: "COMMITTED",
  mutation_id: request.mutation_id,
  switch: state(enabled, revision),
  changed: true,
  replayed: false,
});
const region = (view: ReturnType<typeof mountDesktop>) =>
  within(view.getByRole("region", { name: m.label }));
const toggle = (view: ReturnType<typeof mountDesktop>) =>
  region(view).getByRole("switch", { name: m.label });
function nativeOn() {
  const native = new NativeFixture();
  native.governor = reply();
  return native;
}
function intent(native: NativeFixture): SetGovernorSwitchRequest {
  const args = [...native.calls]
    .reverse()
    .find((call) => call.command === "governor_set_switch")?.args;
  // `request` is shared with plugins_switch_set; only a Governor request
  // carries a switch key.
  if (!args || !("request" in args) || !("key" in args.request))
    throw new Error("Expected typed Governor intent");
  return args.request;
}

describe("Governor master switch", () => {
  test("G01 initial loading has no unchecked actionable switch; saved OFF is authoritative", async () => {
    const native = nativeOn();
    const pending = deferred<unknown>();
    native.enqueue("governor_get_switch", () => pending.promise);
    const view = mountDesktop(native);
    expect(region(view).getByText(m.checking)).toBeDefined();
    expect(region(view).queryByRole("switch")).toBeNull();
    expect(region(view).queryByText(m.active)).toBeNull();
    await act(async () => pending.resolve(reply(state(false, 7))));
    await settle();
    expect(toggle(view).getAttribute("aria-checked")).toBe("false");
    expect(region(view).getByText(m.paused)).toBeDefined();
    expect(native.count("governor_set_switch")).toBe(0);
  });

  test("G02/G03/G04 keyboard, focus, one applying mutation and commit confirmation", async () => {
    const native = nativeOn();
    const write = deferred<unknown>();
    native.enqueue("governor_set_switch", () => write.promise);
    const view = mountDesktop(native);
    await settle();
    const control = toggle(view);
    control.focus();
    expect(control.className).toContain("focus-visible:ring-2");
    expect(control.getAttribute("aria-describedby")).toBeTruthy();
    await view.user.keyboard(" ");
    await settle();
    expect(region(view).getByText(m.applyingPause)).toBeDefined();
    expect(control.getAttribute("aria-checked")).toBe("true");
    expect(control.getAttribute("aria-disabled")).toBe("true");
    expect(document.activeElement).toBe(control);
    await view.user.keyboard("{Enter} ");
    await settle();
    expect(native.count("governor_set_switch")).toBe(1);
    const request = intent(native);
    expect(request).toMatchObject({
      key: "governor.enabled",
      enabled: false,
      expected_revision: 4,
    });
    expect(request.mutation_id).toMatch(/^4-[0-9a-f]{32}$/);
    native.governor = reply(state(false, 5));
    await act(async () =>
      write.resolve({ data: committed(request), received_at_ms: T }),
    );
    await settle();
    expect(control.getAttribute("aria-checked")).toBe("false");
    expect(control.getAttribute("aria-disabled")).toBe("false");
    expect(document.activeElement).toBe(control);
    expect(region(view).getByText(m.paused)).toBeDefined();
    expect(region(view).getByText(/without resubmitting/)).toBeDefined();
    expect(native.maxInFlight).toBe(1);
    expect(region(view).getAllByRole("status")).toHaveLength(1);
  });

  test("G05 confirmed transport and typed rejection retain prior confirmed setting", async () => {
    for (const typed of [false, true]) {
      const native = nativeOn();
      native.enqueue("governor_set_switch", () => {
        if (!typed) throw { code: "rejected", retryable: false };
        return {
          data: {
            status: "REJECTED",
            mutation_id: intent(native).mutation_id,
            switch: state(),
            reason: "RECEIPT_CAPACITY",
          },
          received_at_ms: T,
        };
      });
      const view = mountDesktop(native);
      await settle();
      await view.user.click(toggle(view));
      await settle();
      expect(toggle(view).getAttribute("aria-checked")).toBe("true");
      expect(region(view).getByText(m.pauseRejected)).toBeDefined();
      expect(region(view).queryByText(m.uncertain)).toBeNull();
      expect(toggle(view).getAttribute("aria-disabled")).toBe("false");
      cleanup();
    }
  });

  test("G06/G07/G12 DB_BUSY is uncertain; missing receipt at base cannot settle; reconnect reads identity", async () => {
    const native = nativeOn();
    native.enqueue("governor_set_switch", () => {
      throw { code: "busy", retryable: true };
    });
    const view = mountDesktop(native);
    await settle();
    await view.user.click(toggle(view));
    await settle();
    const request = intent(native);
    expect(region(view).getByText(m.uncertain)).toBeDefined();
    expect(toggle(view).getAttribute("aria-checked")).toBe("true");
    expect(toggle(view).getAttribute("aria-disabled")).toBe("true");
    expect(
      [...native.calls]
        .reverse()
        .find((call) => call.command === "governor_get_switch")?.args,
    ).toEqual({
      query: { key: "governor.enabled", mutation_id: request.mutation_id },
    });
    native.enqueue("governor_get_switch", () => {
      throw { code: "unavailable", retryable: true };
    });
    await advance(view.clock, 5_000);
    expect(region(view).getByText(m.uncertain)).toBeDefined();
    const receipt = {
      ...committed(request),
      replayed: true,
    } as GovernorMutationResult;
    native.governor = reply(state(false, 5), receipt);
    await advance(view.clock, 5_000);
    expect(region(view).queryByText(m.uncertain)).toBeNull();
    expect(toggle(view).getAttribute("aria-checked")).toBe("false");
    expect(native.count("governor_set_switch")).toBe(1);
  });

  test("G08 cross-client conflict displays current evidence without automatic rebase", async () => {
    const native = nativeOn();
    native.enqueue("governor_set_switch", () => ({
      data: {
        status: "CONFLICT",
        mutation_id: intent(native).mutation_id,
        switch: state(false, 5),
        reason: "REVISION_CONFLICT",
      },
      received_at_ms: T,
    }));
    const view = mountDesktop(native);
    await settle();
    native.governor = reply(state(false, 5));
    await view.user.click(toggle(view));
    await settle();
    expect(region(view).getByText(m.conflict)).toBeDefined();
    expect(toggle(view).getAttribute("aria-checked")).toBe("false");
    expect(native.count("governor_set_switch")).toBe(1);
  });

  test("G09 older revisions cannot regress state; equal conflicting revisions become unavailable", async () => {
    const native = nativeOn();
    const view = mountDesktop(native);
    await settle();
    native.governor = reply(state(false, 5));
    await advance(view.clock, 5_000);
    native.governor = reply(state(true, 6));
    await advance(view.clock, 5_000);
    native.governor = reply(state(false, 5));
    await advance(view.clock, 5_000);
    expect(toggle(view).getAttribute("aria-checked")).toBe("true");
    native.governor = reply(state(false, 6));
    await advance(view.clock, 5_000);
    expect(region(view).getByText(m.unavailable)).toBeDefined();
    expect(toggle(view).getAttribute("aria-checked")).toBe("true");
    expect(toggle(view).getAttribute("aria-disabled")).toBe("true");
    native.governor = reply(state(false, 7));
    await view.user.click(view.getByRole("button", { name: "Refresh status" }));
    await settle();
    expect(toggle(view).getAttribute("aria-checked")).toBe("false");
  });

  test("G10 Governor reads remain independent of daemon health and refresh activity", async () => {
    const native = nativeOn();
    native.governor = reply(state(false, 5));
    native.healthFailure = { code: "unavailable", retryable: true };
    const view = mountDesktop(native);
    await settle();
    expect(region(view).getByText(m.paused)).toBeDefined();
    expect(view.getByText("Disconnected")).toBeDefined();
    await view.user.click(view.getByRole("button", { name: "Hide Dashboard" }));
    await settle();
    expect(region(view).getByText(m.unavailable)).toBeDefined();
    expect(toggle(view).getAttribute("aria-checked")).toBe("false");
    expect(native.count("governor_set_switch")).toBe(0);
  });

  test("G11/G13 pending mutation survives About, hide, cancelled refresh and reopen", async () => {
    const native = nativeOn();
    const pending = deferred<unknown>();
    native.enqueue("governor_set_switch", () => pending.promise);
    const view = mountDesktop(native);
    await settle();
    await view.user.click(toggle(view));
    await settle();
    const request = intent(native);
    await view.user.click(
      view.getByRole("button", { name: "About / Credits" }),
    );
    await view.user.click(view.getByRole("button", { name: "Hide Dashboard" }));
    await settle();
    native.governor = reply(state(false, 5));
    await act(async () =>
      pending.resolve({ data: committed(request), received_at_ms: T }),
    );
    await settle();
    await view.user.click(view.getByRole("button", { name: "Dashboard" }));
    await settle();
    expect(toggle(view).getAttribute("aria-checked")).toBe("false");
    expect(region(view).queryByText(m.applyingPause)).toBeNull();
    expect(native.count("governor_set_switch")).toBe(1);
    expect(native.maxInFlight).toBe(1);
  });

  test("malformed post-dispatch reply remains uncertain; current evidence can supersede an evicted receipt", async () => {
    const native = nativeOn();
    native.enqueue("governor_set_switch", {
      data: { status: "COMMITTED" },
      received_at_ms: T,
    });
    const view = mountDesktop(native);
    await settle();
    await view.user.click(toggle(view));
    await settle();
    expect(region(view).getByText(m.uncertain)).toBeDefined();
    native.governor = reply(state(true, 6));
    await advance(view.clock, 5_000);
    expect(region(view).getByText(m.unknownOutcome)).toBeDefined();
    expect(toggle(view).getAttribute("aria-disabled")).toBe("false");
    expect(native.count("governor_set_switch")).toBe(1);
  });

  test("paused policy explanation keeps pressure readings and records historical holds", async () => {
    const native = nativeOn();
    native.governor = reply(state(false, 5));
    const job = clone(golden.exit_zero.data.job) as JobDetail;
    Object.assign(job, {
      phase: "REGISTERED",
      reason: "REGISTERED_NOT_CLAIMED",
      outcome: null,
      launch_claimed_at_ms: null,
      completed_at_ms: null,
    });
    Object.assign(job.observation, {
      target: "OBSERVER",
      status: "VERIFIED_MATCH",
      reason: "REGISTERED_NOT_CLAIMED",
    });
    native.jobs.set(A, found(job));
    native.policies.set(A, policyReply(memoryJob(A)));
    const meter = meterFixture();
    meter.host.memory_pressure.reading = {
      availability: "available",
      value: "critical",
    };
    native.meter = meterReply(meter);
    const view = mountDesktop(native);
    await settle();
    expect(
      region(view).getByText(/Running jobs and usage measurement continue/),
    ).toBeDefined();
    expect(
      view.getByRole("region", { name: "Resource availability" }),
    ).toBeDefined();
    expect(
      view.queryByText(
        "Starts automatically when memory permits; other queue rules still apply.",
      ),
    ).toBeNull();
    const policy = within(
      view.getByRole("region", { name: "Memory admission" }),
    );
    expect(policy.queryByText("Waiting for memory")).toBeNull();
    expect(
      policy.getByText(/Last recorded decision: waiting for memory/),
    ).toBeDefined();
    const metrics = within(
      view.getByRole("region", { name: "Resource availability" }),
    );
    expect(metrics.getByRole("status").textContent).toContain(
      "Memory pressure: Critical",
    );
    expect(metrics.getByText("Critical")).toBeDefined();
  });
});

test("a receipt for a different intent never settles an uncertain write", async () => {
  const native = nativeOn();
  const owner = new GovernorSwitchStateOwner(
    () => {},
    () => 0,
    () => "a".repeat(32),
  );
  await owner.read(native.client);
  owner.request(false);
  native.enqueue("governor_set_switch", () => {
    throw { code: "uncertain", retryable: true };
  });
  native.governor = reply(state(true, 4));
  await owner.work(native.client);
  const request = owner.section.pending;
  expect(request).not.toBeNull();
  if (!request) throw new Error("Missing intent");
  native.governor = reply(state(true, 4), {
    status: "COMMITTED",
    mutation_id: request.mutation_id,
    switch: state(true, 4),
    changed: false,
    replayed: true,
  });
  await owner.read(native.client);
  expect(owner.section.pending).toBe(request);
  expect(owner.section.error?.code).toBe("invalid_reply");
});

test("saved OFF resumes with Enter and stays Paused until a committed acknowledgment", async () => {
  const native = nativeOn();
  native.governor = reply(state(false, 5));
  const write = deferred<unknown>();
  native.enqueue("governor_set_switch", () => write.promise);
  const view = mountDesktop(native);
  await settle();
  const control = toggle(view);
  control.focus();
  await view.user.keyboard("{Enter}");
  await settle();
  expect(region(view).getByText(m.applyingResume)).toBeDefined();
  expect(control.getAttribute("aria-checked")).toBe("false");
  const request = intent(native);
  expect(request.enabled).toBe(true);
  native.governor = reply(state(true, 6));
  await act(async () =>
    write.resolve({ data: committed(request), received_at_ms: T }),
  );
  await settle();
  expect(control.getAttribute("aria-checked")).toBe("true");
  expect(document.activeElement).toBe(control);
});

test("initial unavailable or unsupported Governor never guesses ON from healthy daemon status", async () => {
  for (const code of ["unavailable", "unsupported"]) {
    const native = nativeOn();
    native.enqueue("governor_get_switch", () => {
      throw { code, retryable: code === "unavailable" };
    });
    const view = mountDesktop(native);
    await settle();
    expect(region(view).getByText(m.unavailable)).toBeDefined();
    expect(region(view).queryByRole("switch")).toBeNull();
    expect(view.getByText("Daemon connected")).toBeDefined();
    expect(native.count("governor_set_switch")).toBe(0);
    cleanup();
  }
});

test("replayed mutation receipts cannot be presented as the current switch before readback", async () => {
  const native = nativeOn();
  const current = deferred<unknown>();
  native.enqueue("governor_set_switch", () => ({
    data: { ...committed(intent(native)), replayed: true },
    received_at_ms: T,
  }));
  const view = mountDesktop(native);
  await settle();
  native.enqueue("governor_get_switch", () => current.promise);
  await view.user.click(toggle(view));
  await settle();
  expect(region(view).getByText(m.unavailable)).toBeDefined();
  expect(toggle(view).getAttribute("aria-checked")).toBe("true");
  expect(region(view).queryByText(m.paused)).toBeNull();
  await act(async () => current.resolve(reply(state(true, 6))));
  await settle();
  expect(region(view).getByText(m.active)).toBeDefined();
  expect(toggle(view).getAttribute("aria-disabled")).toBe("false");
  expect(native.count("governor_set_switch")).toBe(1);
});

const DESKTOP_DIR = resolve(import.meta.dir, "..");
const SRC_DIR = join(DESKTOP_DIR, "src");
const THEME_CSS = join(SRC_DIR, "desktop-theme.css");

// ---------------------------------------------------------------------------
// NFR-019 item 2: WCAG contrast of the theme tokens the UI actually applies.
// Everything below is derived at test time from desktop-theme.css and the
// Tailwind class strings in src/**/*.tsx. No token value is copied here.
// ---------------------------------------------------------------------------
type Rgb = readonly [number, number, number];
interface Paint {
  readonly rgb: Rgb;
  readonly alpha: number;
}
type Role =
  | "text"
  | "bg"
  | "border"
  | "ring"
  | "outline"
  | "fill"
  | "stroke"
  | "decoration";
interface Use {
  readonly role: Role;
  readonly variants: readonly string[];
  readonly paint: string;
  readonly alpha: number;
  readonly raw: string;
}
interface ParsedClasses {
  readonly uses: Use[];
  readonly unknown: string[];
  readonly darkWords: string[];
  readonly borderWidth: boolean;
}
type PairKind = "text" | "boundary" | "exempt";
interface Pair {
  readonly kind: PairKind;
  readonly fg: string;
  readonly bg: string;
  readonly ratio: number;
  readonly need: number;
  readonly state: string;
  readonly cls: string;
  readonly where: string;
  readonly reason?: string;
}
interface LiteralContext {
  readonly where: string;
  readonly tag: string | undefined;
  readonly interactive: boolean;
}
interface SourceLiteral extends LiteralContext {
  readonly text: string;
}

const TEXT_CONTRAST = 4.5; // WCAG 1.4.3 (AA)
const UI_CONTRAST = 3; // WCAG 1.4.11 (AA)

// ---- colour maths: OKLCH -> OKLab -> linear sRGB (gamut-clipped) -> luminance
const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
const encodeSrgb = (c: number) =>
  c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055;
const decodeSrgb = (c: number) =>
  c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;

function oklchToSrgb(lightness: number, chroma: number, hueDeg: number): Rgb {
  const hue = (hueDeg * Math.PI) / 180;
  const a = chroma * Math.cos(hue);
  const b = chroma * Math.sin(hue);
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    encodeSrgb(clamp01(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s)),
    encodeSrgb(
      clamp01(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    ),
    encodeSrgb(clamp01(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s)),
  ];
}

function parseOklch(name: string, value: string): Paint {
  const match =
    /^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+|none)(?:\s*\/\s*([\d.]+)(%?))?\s*\)$/i.exec(
      value.trim(),
    );
  if (!match)
    throw new Error(
      `--color-${name}: "${value}" is not an oklch() value. Extend parseOklch before adding another colour syntax to desktop-theme.css.`,
    );
  const [, lightness = "", lightnessPct = "", chroma = "", hue = "", a, aPct] =
    match;
  const alpha = a === undefined ? 1 : Number(a) / (aPct === "%" ? 100 : 1);
  return {
    rgb: oklchToSrgb(
      Number(lightness) / (lightnessPct === "%" ? 100 : 1),
      Number(chroma),
      hue === "none" ? 0 : Number(hue),
    ),
    alpha,
  };
}

const luminance = ([r, g, b]: Rgb) =>
  0.2126 * decodeSrgb(r) + 0.7152 * decodeSrgb(g) + 0.0722 * decodeSrgb(b);
function contrastRatio(a: Rgb, b: Rgb) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [
    number,
    number,
  ];
  return (hi + 0.05) / (lo + 0.05);
}
// Browsers composite in gamma-encoded sRGB.
const over = (top: Rgb, alpha: number, below: Rgb): Rgb => [
  top[0] * alpha + below[0] * (1 - alpha),
  top[1] * alpha + below[1] * (1 - alpha),
  top[2] * alpha + below[2] * (1 - alpha),
];
const hexRgb = (hex: string): Rgb => [
  Number.parseInt(hex.slice(1, 3), 16) / 255,
  Number.parseInt(hex.slice(3, 5), 16) / 255,
  Number.parseInt(hex.slice(5, 7), 16) / 255,
];

// ---- theme tokens
function loadTokens(css: string): Map<string, Paint> {
  const tokens = new Map<string, Paint>();
  for (const match of css.matchAll(/--color-([a-z0-9-]+)\s*:\s*([^;]+);/g)) {
    const [, name = "", value = ""] = match;
    tokens.set(name, parseOklch(name, value));
  }
  tokens.set("white", { rgb: [1, 1, 1], alpha: 1 });
  tokens.set("black", { rgb: [0, 0, 0], alpha: 1 });
  return tokens;
}

// ---- Tailwind class classifier
const COLOUR_UTILITY =
  /^(text|bg|border|ring|outline|fill|stroke|decoration|divide|caret|accent|shadow)(?:-(.+))?$/;
const ROLE_OF_PREFIX: Record<string, Role | undefined> = {
  text: "text",
  bg: "bg",
  border: "border",
  ring: "ring",
  outline: "outline",
  fill: "fill",
  stroke: "stroke",
  decoration: "decoration",
};
const BORDER_WIDTH = /^([tblrxyse](-\d+|-\[[\d.]+px\])?|\d+|\[[\d.]+px\])$/;
// Utilities that share a colour prefix but set no colour.
const NON_COLOUR: Record<string, RegExp> = {
  text: /^(xs|sm|base|lg|xl|[2-9]xl|left|right|center|justify|start|end|wrap|nowrap|balance|pretty|ellipsis|clip|\[[\d.]+(px|rem|em)\])$/,
  bg: /^(none|cover|contain|center|repeat|no-repeat|fixed|local|scroll|clip-\w+)$/,
  border:
    /^([tblrxyse](-\d+|-\[[\d.]+px\])?|\d+|\[[\d.]+px\]|collapse|separate|spacing-.+|solid|dashed|dotted|double|hidden|none)$/,
  ring: /^(\d+|inset|offset-\d+|offset-\[[\d.]+px\]|\[[\d.]+px\])$/,
  outline:
    /^(none|hidden|\d+|offset-\d+|solid|dashed|dotted|double|\[[\d.]+px\])$/,
  fill: /^none$/,
  stroke: /^(none|\d+)$/,
  decoration:
    /^(solid|double|dotted|dashed|wavy|auto|from-font|\d+|\[[\d.]+px\])$/,
  divide: /^([xy](-\d+)?|reverse|solid|dashed|dotted|double|none)$/,
  caret: /^$/,
  accent: /^auto$/,
  shadow: /^(2xs|xs|sm|md|lg|xl|2xl|inner|none)$/,
};

function splitTopLevel(value: string, separator: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let current = "";
  for (const char of value) {
    if (char === "[" || char === "(") depth++;
    else if (char === "]" || char === ")") depth--;
    if (char === separator && depth === 0) {
      parts.push(current);
      current = "";
    } else current += char;
  }
  parts.push(current);
  return parts;
}

function parseClasses(text: string, tokens: Map<string, Paint>): ParsedClasses {
  const uses: Use[] = [];
  const unknown: string[] = [];
  const darkWords: string[] = [];
  let borderWidth = false;
  for (const word of text.split(/\s+/)) {
    if (!word) continue;
    const variants = splitTopLevel(word, ":");
    const utility = (variants.pop() ?? "").replace(/^!|!$/g, "");
    if (variants.includes("dark")) darkWords.push(word);
    const match = COLOUR_UTILITY.exec(utility);
    if (!match) continue;
    const [, prefix = "", rest] = match;
    if (rest === undefined) {
      if (prefix === "border") borderWidth = true;
      continue; // a bare `outline`/`ring`/`shadow` word is not a colour
    }
    const alphaMatch = /^(.+)\/(\d{1,3})$/.exec(rest);
    const name = alphaMatch?.[1] ?? rest;
    const alpha = alphaMatch ? Number(alphaMatch[2]) / 100 : 1;
    const role = ROLE_OF_PREFIX[prefix];
    const isColour =
      tokens.has(name) || name === "transparent" || name === "current";
    if (isColour && role) {
      const selectorVariant = variants.some((v) =>
        /^(\[|\*|has-|group-|peer-)/.test(v),
      );
      if (selectorVariant) unknown.push(word);
      else uses.push({ role, variants, paint: name, alpha, raw: word });
      continue;
    }
    if (NON_COLOUR[prefix]?.test(rest)) {
      if (prefix === "border" && BORDER_WIDTH.test(rest)) borderWidth = true;
      continue;
    }
    unknown.push(word);
  }
  return { uses, unknown, darkWords, borderWidth };
}

const keyOf = (use: Pick<Use, "variants">) =>
  [...use.variants].sort().join("+");
function resolveState(uses: readonly Use[], key: string): Map<Role, Use> {
  const active = new Set(key ? key.split("+") : []);
  const resolved = new Map<Role, Use>();
  uses
    .map((use, order) => ({ use, order }))
    .filter(({ use }) => use.variants.every((v) => active.has(v)))
    .sort(
      (a, b) =>
        a.use.variants.length - b.use.variants.length || a.order - b.order,
    )
    .forEach(({ use }) => {
      resolved.set(use.role, use);
    });
  return resolved;
}
const ownKeys = (uses: readonly Use[], roles: readonly Role[]) => [
  ...new Set(uses.filter((u) => roles.includes(u.role)).map(keyOf)),
];

// ---- explicit policy
/** Backgrounds that host inline text (rows, selected and hover fills). */
const TEXT_SURFACES = ["background", "muted", "secondary", "accent"] as const;
/** Elements whose fills never host text; they are checked as boundaries. */
const NON_TEXT_FILL_OWNERS = ["Switch.Root", "Switch.Thumb"] as const;
/** WCAG 1.4.11 exemptions: hairlines that identify neither a component nor a state. */
const DECORATIVE_EXEMPTIONS: readonly {
  readonly role: Role;
  readonly token: string;
  readonly reason: string;
}[] = [
  {
    role: "border",
    token: "border",
    reason:
      "Divider and card/section outline on a non-interactive element: regions are identified by headings, labels and text, not by the line (1.4.11 covers only boundaries needed to identify a component or state). Never allowed on a control.",
  },
  {
    role: "stroke",
    token: "border",
    reason:
      "Chart baseline hairline: the bars carry the data and the chart has a role=img summary plus a screen-reader table.",
  },
];

// ---- derive the applied pairs of one class string
interface Derived {
  readonly pairs: Pair[];
  readonly unknown: string[];
  readonly darkWords: string[];
  readonly inlineText: Use[];
}

function derivePairs(
  text: string,
  context: LiteralContext,
  tokens: Map<string, Paint>,
): Derived {
  const { uses, unknown, darkWords, borderWidth } = parseClasses(text, tokens);
  const page = (tokens.get("background") as Paint).rgb;
  const rgbOf = (name: string): Rgb => {
    const paint = tokens.get(name);
    if (!paint) throw new Error(`Unknown colour token "${name}"`);
    return paint.rgb;
  };
  const alphaOf = (use: Use) => use.alpha * (tokens.get(use.paint)?.alpha ?? 1);
  const label = (use: Use | undefined, fallback: string) =>
    use
      ? `${use.paint}${use.alpha < 1 ? `/${Math.round(use.alpha * 100)}` : ""}`
      : fallback;
  const pairs: Pair[] = [];
  const inlineText: Use[] = [];
  const nonTextOwner = (NON_TEXT_FILL_OWNERS as readonly string[]).includes(
    context.tag ?? "",
  );
  const push = (
    pair: Omit<Pair, "ratio" | "where" | "need"> & { a: Rgb; b: Rgb },
  ) => {
    const { a, b, ...rest } = pair;
    pairs.push({
      ...rest,
      ratio: contrastRatio(a, b),
      need:
        rest.kind === "text"
          ? TEXT_CONTRAST
          : rest.kind === "boundary"
            ? UI_CONTRAST
            : 0,
      where: context.where,
    });
  };
  const stateName = (key: string) => key || "base";

  // text on its own background (defaults: inherited foreground on the page)
  if (!(nonTextOwner && !uses.some((u) => u.role === "text"))) {
    for (const key of ownKeys(uses, ["text", "bg"])) {
      const resolved = resolveState(uses, key);
      const textUse = resolved.get("text");
      const bgUse = resolved.get("bg");
      if (textUse?.paint === "transparent") continue;
      const textName =
        !textUse || textUse.paint === "current" ? "foreground" : textUse.paint;
      const bgName =
        !bgUse || bgUse.paint === "transparent" ? "background" : bgUse.paint;
      const bgRgb = over(
        rgbOf(bgName),
        bgUse && bgName === bgUse.paint ? alphaOf(bgUse) : 1,
        page,
      );
      const fgRgb = over(
        rgbOf(textName),
        textUse ? alphaOf(textUse) : 1,
        bgRgb,
      );
      if (textUse && !bgUse) inlineText.push(textUse);
      push({
        kind: "text",
        fg: label(textUse, "foreground"),
        bg: label(bgUse, "background"),
        state: stateName(key),
        cls: `${textUse?.raw ?? "(inherited text)"} on ${bgUse?.raw ?? "(page bg)"}`,
        a: fgRgb,
        b: bgRgb,
      });
    }
  }

  // non-text indicators against the page background they sit next to
  const indicator = (use: Use, key: string, rgb: Rgb) => {
    const exempt = DECORATIVE_EXEMPTIONS.find(
      (e) =>
        e.role === use.role &&
        e.token === use.paint &&
        !(use.role === "border" && context.interactive),
    );
    push({
      kind: exempt ? "exempt" : "boundary",
      fg: label(use, ""),
      bg: "background",
      state: stateName(key),
      cls: use.raw,
      ...(exempt ? { reason: exempt.reason } : {}),
      a: rgb,
      b: page,
    });
  };
  const hasBorderColour = uses.some((u) => u.role === "border");
  for (const role of [
    "border",
    "ring",
    "outline",
    "fill",
    "stroke",
    "decoration",
  ] as const) {
    for (const key of ownKeys(uses, [role])) {
      const use = resolveState(uses, key).get(role);
      if (!use || use.paint === "transparent") continue;
      if (use.paint === "current") continue; // handled as currentColor below
      indicator(use, key, over(rgbOf(use.paint), alphaOf(use), page));
    }
  }
  if (borderWidth && !hasBorderColour) {
    // Tailwind 4 preflight: an uncoloured border is `currentColor`.
    for (const key of new Set(["", ...ownKeys(uses, ["text"])])) {
      const textUse = resolveState(uses, key).get("text");
      const name =
        !textUse || textUse.paint === "current" ? "foreground" : textUse.paint;
      push({
        kind: "boundary",
        fg: `${name} (currentColor border)`,
        bg: "background",
        state: stateName(key),
        cls: `border + ${textUse?.raw ?? "(inherited text)"}`,
        a: over(rgbOf(name), textUse ? alphaOf(textUse) : 1, page),
        b: page,
      });
    }
  }
  return { pairs, unknown, darkWords, inlineText };
}

// ---- read src/**/*.tsx
function extractLiterals(source: string): { text: string; index: number }[] {
  const found: { text: string; index: number }[] = [];
  const pattern =
    /\/\*[\s\S]*?\*\/|\/\/[^\n]*|"((?:[^"\\\n]|\\.)*)"|'((?:[^'\\\n]|\\.)*)'|`((?:[^`\\]|\\.)*)`/g;
  for (const match of source.matchAll(pattern)) {
    const index = match.index ?? 0;
    const plain = match[1] ?? match[2];
    if (plain !== undefined) found.push({ text: plain, index });
    else if (match[3] !== undefined) {
      found.push({ text: match[3].replace(/\$\{[^}]*\}/g, " "), index });
      for (const expression of match[3].matchAll(/\$\{([^}]*)\}/g))
        for (const inner of extractLiterals(expression[1] ?? ""))
          found.push({ text: inner.text, index });
    }
  }
  return found;
}

function openingTagEnd(source: string, start: number): number {
  let depth = 0;
  for (let i = start; i < source.length; i++) {
    const char = source[i];
    if (char === '"' || char === "'" || char === "`") {
      const close = source.indexOf(char, i + 1);
      if (close < 0) break;
      i = close;
    } else if (char === "{") depth++;
    else if (char === "}") depth--;
    else if (char === ">" && depth === 0) return i;
  }
  return Math.min(source.length, start + 600);
}

const CONTROL_TAG =
  /^(a|button|input|select|summary|textarea|Button|Switch\.Root|[A-Za-z]+\.Trigger)$/;
const CONTROL_ATTRIBUTES =
  /\brole="(option|button|switch|checkbox|radio|tab|menuitem|combobox|textbox|link)"|\bon(Click|KeyDown)=/;

function sourceFiles(dir: string): string[] {
  return (readdirSync(dir, { recursive: true }) as string[])
    .filter((entry) => entry.endsWith(".tsx"))
    .map((entry) => join(dir, entry))
    .sort();
}

function readSourceLiterals(dir: string): {
  literals: SourceLiteral[];
  tags: { where: string; tag: string; text: string }[];
} {
  const literals: SourceLiteral[] = [];
  const tags: { where: string; tag: string; text: string }[] = [];
  for (const file of sourceFiles(dir)) {
    const source = readFileSync(file, "utf8");
    const where = file.slice(dir.length + 1);
    const openings = [...source.matchAll(/<([A-Za-z][\w.]*)/g)].map((m) => {
      const start = m.index ?? 0;
      return {
        tag: m[1] ?? "",
        start,
        end: openingTagEnd(source, start),
      };
    });
    for (const opening of openings)
      tags.push({
        where,
        tag: opening.tag,
        text: source.slice(opening.start, opening.end + 1),
      });
    for (const { text, index } of extractLiterals(source)) {
      const owner = [...openings]
        .reverse()
        .find((o) => o.start < index && o.end >= index);
      const tagText = owner ? source.slice(owner.start, owner.end + 1) : "";
      literals.push({
        text,
        where,
        tag: owner?.tag,
        interactive:
          where.startsWith("components/ui/") ||
          (owner !== undefined &&
            (CONTROL_TAG.test(owner.tag) || CONTROL_ATTRIBUTES.test(tagText))),
      });
    }
  }
  return { literals, tags };
}

// ---- everything the theme applies, derived once
interface Analysis {
  readonly tokens: Map<string, Paint>;
  readonly pairs: Pair[];
  readonly unknown: { where: string; word: string }[];
  readonly darkWords: { where: string; word: string }[];
  readonly css: string;
  readonly missingPlaceholder: string[];
  readonly opacityAttributes: {
    where: string;
    attribute: string;
    ratio: number;
  }[];
}

function analyse(srcDir: string, cssPath: string): Analysis {
  const css = readFileSync(cssPath, "utf8");
  const tokens = loadTokens(css);
  const page = (tokens.get("background") as Paint).rgb;
  const { literals, tags } = readSourceLiterals(srcDir);
  const pairs: Pair[] = [];
  const unknown: { where: string; word: string }[] = [];
  const darkWords: { where: string; word: string }[] = [];
  const inlineText = new Map<string, Use>();
  inlineText.set("foreground", {
    role: "text",
    variants: [],
    paint: "foreground",
    alpha: 1,
    raw: "text-foreground",
  });

  for (const literal of literals) {
    const derived = derivePairs(literal.text, literal, tokens);
    pairs.push(...derived.pairs);
    for (const word of derived.unknown)
      unknown.push({ where: literal.where, word });
    for (const word of derived.darkWords)
      darkWords.push({ where: literal.where, word });
    for (const use of derived.inlineText)
      inlineText.set(`${use.paint}/${use.alpha}`, use);
  }
  // Inline text is checked on every surface that can sit behind it.
  for (const use of inlineText.values())
    for (const surface of TEXT_SURFACES) {
      const bg = over((tokens.get(surface) as Paint).rgb, 1, page);
      const fg = over(
        (tokens.get(use.paint) as Paint).rgb,
        use.alpha * (tokens.get(use.paint)?.alpha ?? 1),
        bg,
      );
      pairs.push({
        kind: "text",
        fg:
          use.paint + (use.alpha < 1 ? `/${Math.round(use.alpha * 100)}` : ""),
        bg: surface,
        ratio: contrastRatio(fg, bg),
        need: TEXT_CONTRAST,
        state: "inline",
        cls: `${use.raw} inside a bg-${surface} surface`,
        where: "(inherited by children of text surfaces)",
      });
    }

  // Switch thumb against its own track, per state.
  const byFile = new Map<string, SourceLiteral[]>();
  for (const literal of literals)
    if (
      (literal.tag === "Switch.Root" || literal.tag === "Switch.Thumb") &&
      parseClasses(literal.text, tokens).uses.length > 0
    )
      byFile.set(literal.where, [
        ...(byFile.get(literal.where) ?? []),
        literal,
      ]);
  for (const [where, group] of byFile) {
    const roots = group.filter((l) => l.tag === "Switch.Root");
    const thumbs = group.filter((l) => l.tag === "Switch.Thumb");
    roots.forEach((root, i) => {
      const thumb = thumbs[i];
      if (!thumb)
        throw new Error(`${where}: Switch.Root without a Switch.Thumb`);
      const trackUses = parseClasses(root.text, tokens).uses;
      const thumbUses = parseClasses(thumb.text, tokens).uses;
      for (const key of new Set([
        "",
        ...ownKeys([...trackUses, ...thumbUses], ["bg"]),
      ])) {
        const track = resolveState(trackUses, key).get("bg");
        const knob = resolveState(thumbUses, key).get("bg");
        if (!track || !knob)
          throw new Error(
            `${where}: Switch track and thumb must both set a fill (bg-*) in state "${key || "base"}"`,
          );
        const trackRgb = over(
          (tokens.get(track.paint) as Paint).rgb,
          track.alpha,
          page,
        );
        const knobRgb = over(
          (tokens.get(knob.paint) as Paint).rgb,
          knob.alpha,
          trackRgb,
        );
        pairs.push({
          kind: "boundary",
          fg: `${knob.paint} (thumb)`,
          bg: `${track.paint} (track)`,
          ratio: contrastRatio(knobRgb, trackRgb),
          need: UI_CONTRAST,
          state: key || "base",
          cls: `${knob.raw} on ${track.raw}`,
          where,
        });
      }
    });
  }

  // Inputs that show a placeholder must colour it (UA default is too light).
  const missingPlaceholder = tags
    .filter(
      (t) => /^(input|textarea)$/.test(t.tag) && /\bplaceholder=/.test(t.text),
    )
    .filter(
      (t) =>
        !extractLiterals(t.text).some((l) =>
          parseClasses(l.text, tokens).uses.some(
            (u) => u.role === "text" && u.variants.includes("placeholder"),
          ),
        ),
    )
    .map((t) => t.where);

  // Opacity attributes on SVG marks colour them with `currentColor`.
  const opacityAttributes: Analysis["opacityAttributes"] = [];
  for (const file of sourceFiles(srcDir)) {
    const source = readFileSync(file, "utf8");
    const where = file.slice(srcDir.length + 1);
    for (const match of source.matchAll(
      /\b(stroke|fill)Opacity=\{([\d.]+)\}/g,
    )) {
      const at = match.index ?? 0;
      const svg = [...source.slice(0, at).matchAll(/<svg\b/g)].pop();
      const svgText = svg
        ? source.slice(
            svg.index ?? 0,
            openingTagEnd(source, svg.index ?? 0) + 1,
          )
        : "";
      const colour =
        extractLiterals(svgText)
          .flatMap((l) => parseClasses(l.text, tokens).uses)
          .find((u) => u.role === "text" && u.variants.length === 0)?.paint ??
        "foreground";
      const mark = over(
        (tokens.get(colour) as Paint).rgb,
        Number(match[2]),
        page,
      );
      opacityAttributes.push({
        where,
        attribute: `${match[1]}Opacity={${match[2]}} on currentColor=${colour}`,
        ratio: contrastRatio(mark, page),
      });
    }
  }
  return {
    tokens,
    pairs,
    unknown,
    darkWords,
    css,
    missingPlaceholder,
    opacityAttributes,
  };
}

describe("WCAG contrast of applied theme tokens (NFR-019 item 2)", () => {
  let cached: Analysis | undefined;
  const analysis = () => {
    cached ??= analyse(SRC_DIR, THEME_CSS);
    return cached;
  };
  const synthetic = (interactive: boolean): LiteralContext => ({
    where: "synthetic",
    tag: undefined,
    interactive,
  });
  const describePair = (pair: Pair) =>
    `${pair.kind} ${pair.fg} on ${pair.bg} [${pair.state}] (${pair.cls}) = ${pair.ratio.toFixed(2)}:1, needs ${pair.need}:1 in ${pair.where}`;
  /** The applied pairs plus the body pair declared by the stylesheet. */
  const appliedPairs = (): Pair[] => {
    const { css, tokens, pairs } = analysis();
    const body = /body\s*\{[^}]*\}/.exec(css)?.[0] ?? "";
    const color = /(?:^|[\s;{])color:\s*var\(--color-([a-z0-9-]+)\)/.exec(
      body,
    )?.[1];
    const background = /background:\s*var\(--color-([a-z0-9-]+)\)/.exec(
      body,
    )?.[1];
    if (!color || !background)
      throw new Error(
        "desktop-theme.css `body` must set color and background from --color-* tokens",
      );
    const page = (tokens.get("background") as Paint).rgb;
    const bg = over((tokens.get(background) as Paint).rgb, 1, page);
    return [
      ...pairs,
      {
        kind: "text",
        fg: color,
        bg: background,
        ratio: contrastRatio((tokens.get(color) as Paint).rgb, bg),
        need: TEXT_CONTRAST,
        state: "base",
        cls: "body { color; background }",
        where: "desktop-theme.css",
      },
    ];
  };
  const has = (kind: PairKind, fg: string, bg: string, state?: string) =>
    appliedPairs().some(
      (p) =>
        p.kind === kind &&
        p.fg === fg &&
        p.bg === bg &&
        (state === undefined || p.state === state),
    );

  test("contrast maths reproduces reference values and can tell 4.5:1 apart", () => {
    expect(contrastRatio([0, 0, 0], [1, 1, 1])).toBeCloseTo(21, 6);
    expect(contrastRatio([1, 1, 1], [1, 1, 1])).toBeCloseTo(1, 6);
    // #767676 is the lightest grey that reaches 4.5:1 on white; #777777 is not.
    const white: Rgb = [1, 1, 1];
    expect(contrastRatio(hexRgb("#767676"), white)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(hexRgb("#767676"), white)).toBeLessThan(4.6);
    expect(contrastRatio(hexRgb("#777777"), white)).toBeLessThan(4.5);
    // OKLCH neutral axis: Y = L^3.
    expect(luminance(oklchToSrgb(0.5, 0, 0))).toBeCloseTo(0.125, 3);
    expect(parseOklch("white", "oklch(1 0 0)").rgb[0]).toBeCloseTo(1, 6);
    expect(parseOklch("black", "oklch(0 0 0)").rgb[2]).toBeCloseTo(0, 6);
    expect(parseOklch("pct", "oklch(50% 0 0 / 40%)").alpha).toBeCloseTo(0.4, 6);
    // Out-of-gamut colours are clipped, never rejected.
    for (const channel of oklchToSrgb(0.7, 0.4, 30)) {
      expect(channel).toBeGreaterThanOrEqual(0);
      expect(channel).toBeLessThanOrEqual(1);
    }
    // Alpha blends onto the real background before contrast is taken.
    expect(over([0, 0, 0], 0.5, white)).toEqual([0.5, 0.5, 0.5]);
    expect(() => parseOklch("bad", "#ffffff")).toThrow("--color-bad");
  });

  test("reads every --color-* token from desktop-theme.css as OKLCH", () => {
    const { css, tokens } = analysis();
    const declared = css.match(/--color-[a-z0-9-]+\s*:/g) ?? [];
    expect(declared.length).toBeGreaterThanOrEqual(10);
    // `white` and `black` are the two fixed keywords added by loadTokens.
    expect(tokens.size).toBe(declared.length + 2);
    for (const name of [
      "background",
      "foreground",
      "primary",
      "primary-foreground",
      "muted-foreground",
      "destructive",
      "border",
      "input",
      "ring",
    ])
      expect(tokens.has(name)).toBe(true);
  });

  test("the classifier recognises every colour utility in src/**/*.tsx", () => {
    expect(analysis().unknown).toEqual([]);
    // Negative controls: a new palette colour or arbitrary value is not skipped.
    for (const word of ["bg-sky-500", "text-[#fff]", "border-gray-200"])
      expect(
        derivePairs(word, synthetic(false), analysis().tokens).unknown,
      ).toEqual([word]);
    expect(
      derivePairs(
        "text-sm text-xs border-t ring-2 ring-offset-2 shadow-xs outline-none size-4",
        synthetic(false),
        analysis().tokens,
      ).unknown,
    ).toEqual([]);
  });

  test("dark state equals light: no dark: utility, no dark palette, color-scheme is light", () => {
    const { css, darkWords } = analysis();
    expect(darkWords).toEqual([]);
    expect(css).not.toMatch(/prefers-color-scheme\s*:\s*dark/);
    expect(css).not.toMatch(/@custom-variant\s+dark/);
    expect(css).toMatch(/html\s*\{[^}]*color-scheme:\s*light\s*;/);
    // A dark: utility would be detected (negative control).
    expect(
      derivePairs("dark:bg-input/30", synthetic(false), analysis().tokens)
        .darkWords,
    ).toEqual(["dark:bg-input/30"]);
  });

  test("derives the applied pairs from the stylesheet and the source", () => {
    const pairs = appliedPairs();
    expect(pairs.length).toBeGreaterThan(20);
    expect(has("text", "foreground", "background")).toBe(true); // body
    expect(has("text", "muted-foreground", "background")).toBe(true);
    expect(has("text", "muted-foreground", "background", "placeholder")).toBe(
      true,
    );
    expect(has("text", "white", "destructive")).toBe(true);
    expect(has("text", "accent-foreground", "accent", "hover")).toBe(true);
    expect(has("text", "background", "foreground")).toBe(true); // tooltip
    expect(has("boundary", "input", "background")).toBe(true); // control border
    expect(has("boundary", "ring", "background", "focus-visible")).toBe(true);
    expect(has("boundary", "input (thumb)", "muted (track)", "base")).toBe(
      true,
    );
    expect(
      has("boundary", "background (thumb)", "primary (track)", "data-checked"),
    ).toBe(true);
    expect(has("exempt", "border", "background")).toBe(true);
    // Every pair is classified: text and boundary pairs carry a threshold,
    // exemptions carry a reason.
    for (const pair of pairs)
      expect(
        pair.kind === "exempt" ? Boolean(pair.reason) : pair.need > 0,
      ).toBe(true);
  });

  test("text pairs meet 4.5:1 (WCAG 1.4.3), in the light and the identical dark state", () => {
    const text = appliedPairs().filter((p) => p.kind === "text");
    expect(text.length).toBeGreaterThan(10);
    expect(
      text.filter((p) => p.ratio < TEXT_CONTRAST).map(describePair),
    ).toEqual([]);
  });

  test("state-identifying UI boundaries meet 3:1 (WCAG 1.4.11): switch track and thumb, control borders, focus rings", () => {
    const boundaries = appliedPairs().filter((p) => p.kind === "boundary");
    expect(boundaries.length).toBeGreaterThan(5);
    expect(
      boundaries.filter((p) => p.ratio < UI_CONTRAST).map(describePair),
    ).toEqual([]);
    // Every Governor-style switch is covered in both states.
    const thumb = boundaries.filter((p) => p.fg.endsWith("(thumb)"));
    expect(new Set(thumb.map((p) => p.state))).toEqual(
      new Set(["base", "data-checked"]),
    );
  });

  test("decorative exemptions are explicit, few, justified and in use", () => {
    expect(DECORATIVE_EXEMPTIONS.length).toBeLessThanOrEqual(3);
    for (const exemption of DECORATIVE_EXEMPTIONS)
      expect(exemption.reason.length).toBeGreaterThan(40);
    const used = new Set(
      appliedPairs()
        .filter((p) => p.kind === "exempt")
        .map((p) => p.cls),
    );
    expect(used).toEqual(
      new Set(DECORATIVE_EXEMPTIONS.map((e) => `${e.role}-${e.token}`)),
    );
    // The divider exemption never covers a control, and a control that uses the
    // divider token fails 3:1 (negative control).
    const tokens = analysis().tokens;
    const divider = derivePairs(
      "border border-border",
      synthetic(false),
      tokens,
    );
    expect(divider.pairs.map((p) => p.kind)).toEqual(["exempt"]);
    const control = derivePairs(
      "border border-border",
      synthetic(true),
      tokens,
    );
    expect(control.pairs.map((p) => p.kind)).toEqual(["boundary"]);
    expect(control.pairs[0]?.ratio).toBeLessThan(UI_CONTRAST);
  });

  test("controls keep their own boundary token: no control border uses the divider token", () => {
    const interactiveDividers = readSourceLiterals(SRC_DIR).literals.filter(
      (literal) =>
        literal.interactive &&
        derivePairs(literal.text, literal, analysis().tokens).pairs.some(
          (p) => p.kind !== "exempt" && p.cls === "border-border",
        ),
    );
    expect(interactiveDividers).toEqual([]);
  });

  test("an alpha utility is blended onto the background before contrast", () => {
    const tokens = analysis().tokens;
    const [pair] = derivePairs("ring-ring/50", synthetic(true), tokens).pairs;
    const [solid] = derivePairs("ring-ring", synthetic(true), tokens).pairs;
    expect(pair?.ratio).toBeLessThan(UI_CONTRAST);
    expect(solid?.ratio).toBeGreaterThanOrEqual(UI_CONTRAST);
    expect(pair?.fg).toBe("ring/50");
  });

  test("inputs that show a placeholder colour it, and SVG marks with an opacity attribute stay visible", () => {
    const { missingPlaceholder, opacityAttributes } = analysis();
    expect(missingPlaceholder).toEqual([]);
    expect(
      opacityAttributes
        .filter((mark) => mark.ratio < UI_CONTRAST)
        .map(
          (mark) =>
            `${mark.where}: ${mark.attribute} = ${mark.ratio.toFixed(2)}:1`,
        ),
    ).toEqual([]);
  });
});

// Switch-catalogue Lane C (SRS 7.3 L624 "global governor OFF가 우선"): the
// Sweeper switch group says it is held while Agent Resource Control is
// committed OFF (read through governor_get_switch); the switches stay
// operable and keep their own committed values.
describe("Sweeper held while Agent Resource Control is paused", () => {
  const HELD = "Held: Agent Resource Control is paused. No new cleanup starts.";
  async function panel(enabled: boolean) {
    const native = new NativeFixture();
    native.governor = reply(state(enabled, 7));
    const sweep = new SweepSwitchFixture();
    const view = render(
      createElement(SweeperSwitchesPanel, {
        sweep: sweep.client,
        open: true,
        firstRunStorage: null,
        governor: native.client,
      }),
    );
    await settle();
    return { view, sweep, native };
  }

  test("a committed OFF shows the held line while every switch stays operable", async () => {
    const { view, sweep, native } = await panel(false);
    expect(
      native.calls.filter((call) => call.command === "governor_get_switch"),
    ).toHaveLength(1);
    expect(view.getByText(HELD)).toBeDefined();
    const processes = view.getByRole("switch", {
      name: "Kill Orphan Agent Processes",
    });
    expect(processes.getAttribute("aria-checked")).toBe("true");
    for (const control of view.getAllByRole("switch"))
      expect(control.getAttribute("aria-disabled")).not.toBe("true");
    fireEvent.click(processes);
    await settle();
    expect(sweep.sets()).toHaveLength(1);
    expect(sweep.sets()[0]?.args).toEqual({
      request: expect.objectContaining({
        key: "sweeper.processes",
        enabled: false,
      }),
    });
    expect(processes.getAttribute("aria-checked")).toBe("false");
    expect(view.getByText(HELD)).toBeDefined();
  });

  test("ON shows no held line", async () => {
    const { view } = await panel(true);
    expect(
      view.getByRole("switch", { name: "Kill Orphan Agent Processes" }),
    ).toBeDefined();
    expect(view.queryByText(HELD)).toBeNull();
  });
});
