// NFR-020: a message catalog is an English object (the source of truth and
// the fallback) plus a Korean object typed against it. `localized` returns an
// object of the English shape whose leaves are read from the active locale at
// access time, so a component keeps reading `messages.key` and shows the
// resolved catalog. Messages stay whole strings with named {placeholders}.
import { activeLocale } from "@/locale/active-locale";

// The English shape with every string widened, so a Korean catalog fails to
// compile when it misses a key or adds one. A key that is optional in English
// (a Partial record) stays optional; the parity test covers those.
export type Widen<T> = T extends string
  ? string
  : T extends (...args: infer A) => infer R
    ? (...args: A) => R
    : T extends readonly (infer U)[]
      ? readonly Widen<U>[]
      : T extends object
        ? { [K in keyof T]: Widen<T[K]> }
        : T;

export interface RegisteredCatalog {
  name: string;
  en: object;
  ko: object;
}
const registry: RegisteredCatalog[] = [];

// Every catalog built through `localized`, for the parity tests.
export function registeredCatalogs(): readonly RegisteredCatalog[] {
  return registry;
}

export interface CatalogLeaf {
  catalog: string;
  // "" for a catalog that is itself a leaf, else ".key" and "[index]" steps.
  path: string;
  en: unknown;
  ko: unknown;
}

// Every leaf of every registered catalog with its English and Korean value,
// walking the union of both shapes so a missing or extra key shows up as an
// undefined side. Functions and strings are leaves; arrays are walked.
export function catalogLeaves(): CatalogLeaf[] {
  const leaves: CatalogLeaf[] = [];
  const walk = (catalog: string, path: string, en: unknown, ko: unknown) => {
    if (Array.isArray(en) || Array.isArray(ko)) {
      const english = Array.isArray(en) ? en : [];
      const korean = Array.isArray(ko) ? ko : [];
      for (let i = 0; i < Math.max(english.length, korean.length); i++)
        walk(catalog, `${path}[${i}]`, english[i], korean[i]);
      return;
    }
    if (typeof en === "object" && en !== null) {
      const korean = typeof ko === "object" && ko !== null ? ko : {};
      for (const key of new Set([...Object.keys(en), ...Object.keys(korean)]))
        walk(
          catalog,
          `${path}.${key}`,
          (en as Record<string, unknown>)[key],
          (korean as Record<string, unknown>)[key],
        );
      return;
    }
    leaves.push({ catalog, path, en, ko });
  };
  for (const { name, en, ko } of registry) walk(name, "", en, ko);
  return leaves;
}

const isNode = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

function build(en: Record<string, unknown>, ko: Record<string, unknown>) {
  const out: Record<string, unknown> = {};
  for (const key of Object.keys(en)) {
    const english = en[key];
    const korean = ko[key];
    if (isNode(english)) {
      out[key] = build(english, isNode(korean) ? korean : {});
      continue;
    }
    Object.defineProperty(out, key, {
      enumerable: true,
      get: () => (activeLocale() === "ko" ? (korean ?? english) : english),
    });
  }
  return out;
}

export function localized<T extends object>(
  name: string,
  en: T,
  ko: Widen<T>,
): T {
  registry.push({ name, en, ko });
  return build(
    en as Record<string, unknown>,
    ko as Record<string, unknown>,
  ) as T;
}

// A key-ordered list of `{ key, label }` whose label is read from the active
// catalog, for key lists that components iterate (switch rows).
export function labelled<K extends string>(
  keys: readonly K[],
  labels: Readonly<Record<K, string>>,
): readonly { readonly key: K; readonly label: string }[] {
  return keys.map((key) => ({
    key,
    get label() {
      return labels[key];
    },
  }));
}
