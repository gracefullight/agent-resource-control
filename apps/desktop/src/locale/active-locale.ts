// NFR-020: the one resolved UI locale. English is the default and Korean is
// supported. The locale is chosen once from the WebView's language list
// (navigator.languages, then navigator.language); there is no locale input
// control and no setting. A catalog reads the active locale when a message is
// read, so every component shows the resolved catalog without a context.
export type Locale = "en" | "ko";

export interface LocaleSource {
  language?: string | undefined;
  languages?: readonly string[] | undefined;
}

const primarySubtag = (tag: string) =>
  tag.trim().toLowerCase().split(/[-_]/, 1)[0] ?? "";

// Lookup in the user's order of preference: the first tag that names a
// supported language wins; an unsupported language (for example fr-FR) is
// skipped and a list without a supported language resolves to English.
export function resolveLocale(source: LocaleSource | undefined): Locale {
  const tags = [
    ...(source?.languages ?? []),
    ...(source?.language ? [source.language] : []),
  ];
  for (const tag of tags) {
    const language = primarySubtag(tag);
    if (language === "ko") return "ko";
    if (language === "en") return "en";
  }
  return "en";
}

let active: Locale | null = null;

// The locale the catalogs read. The first read resolves it from the browser.
export function activeLocale(): Locale {
  active ??= resolveLocale(
    typeof navigator === "undefined" ? undefined : navigator,
  );
  return active;
}

// Startup resolution (main.tsx) and the deterministic test seam: pass a
// navigator-like object to resolve from it, or nothing to use the browser's.
export function initializeLocale(
  source: LocaleSource | undefined = typeof navigator === "undefined"
    ? undefined
    : navigator,
): Locale {
  active = resolveLocale(source);
  if (typeof document !== "undefined") document.documentElement.lang = active;
  return active;
}

// The BCP 47 tag for Intl and toLocaleString of the active catalog.
export function intlLocale(): string {
  return activeLocale() === "ko" ? "ko-KR" : "en-US";
}
