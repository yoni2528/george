import { useSyncExternalStore } from "react";
import { HE } from "./he";

/** The languages George's own words come in. English is the source and needs no table. */
export type UiLanguage = "en" | "he";

/** Every language George can be shown in, each named in itself so it can be found whatever is shown. */
export const UI_LANGUAGES: readonly [UiLanguage, string][] = [
  ["en", "English"],
  ["he", "עברית"],
];

const SETTINGS_KEY = "george.settings";
const RTL: ReadonlySet<UiLanguage> = new Set(["he"]);
const TABLES: Record<UiLanguage, Record<string, string>> = { en: {}, he: HE };

/** What the system says, for "auto": the Mac's or Windows' language, as the webview sees it. */
function systemLanguage(): UiLanguage {
  const wanted = typeof navigator === "undefined" ? [] : navigator.languages ?? [navigator.language];
  return wanted.some((l) => l?.toLowerCase().startsWith("he") || l?.toLowerCase().startsWith("iw")) ? "he" : "en";
}

/** "auto", "en" or "he", as kept in Settings, to the language shown. */
export function resolveLanguage(setting: string | undefined): UiLanguage {
  if (setting === "en" || setting === "he") return setting;
  return systemLanguage();
}

function saved(): string | undefined {
  try {
    return (JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? "{}") as { uiLanguage?: string }).uiLanguage;
  } catch {
    return undefined;
  }
}

let current: UiLanguage = resolveLanguage(saved());
const listeners = new Set<() => void>();

function apply() {
  if (typeof document === "undefined") return;
  document.documentElement.lang = current;
  document.documentElement.dir = RTL.has(current) ? "rtl" : "ltr";
}
apply();

/** Show George in this language from now on, in this window. */
export function setLanguage(setting: string | undefined) {
  const next = resolveLanguage(setting);
  if (next === current) return;
  current = next;
  apply();
  listeners.forEach((l) => l());
}

// The bar, the mark and the pages are windows of their own: when Settings changes the
// language in the app, they hear of it through storage.
if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key === SETTINGS_KEY) setLanguage(saved());
  });
}

export const language = () => current;
export const isRtl = () => RTL.has(current);

/**
 * George's words in the language shown. The English text is the key, so a string with no
 * translation yet shows in English. `{name}` in the text is filled from `vars`.
 */
export function t(english: string, vars?: Record<string, string | number>): string {
  const table = TABLES[current];
  let text = table[english];
  if (text === undefined) {
    // Rust fills some of its messages in before they get here ("Opened Calculator"):
    // find the pattern it was made from, and fill in the translation of that instead.
    const made = english && FILLED.find(([pattern]) => pattern.test(english));
    if (made && table[made[1]] !== undefined) {
      const [pattern, key, names, ours] = made;
      const found = pattern.exec(english)!;
      const filled: Record<string, string> = {};
      names.forEach((name, i) => (filled[name] = ours ? t(found[i + 1]) : found[i + 1]));
      return fill(table[key], { ...filled, ...vars });
    }
    text = english;
  }
  return vars ? fill(text, vars) : text;
}

function fill(text: string, vars: Record<string, string | number>): string {
  return text.replace(/\{(\w+)\}/g, (whole, key: string) => (key in vars ? String(vars[key]) : whole));
}

/**
 * Messages Rust builds with format!: how to read each back into its key and the parts
 * filled in. The last field says whether those parts are George's own words, to be
 * translated too, or names from the screen (an app, a button), to be kept as they are.
 */
const FILLED: [RegExp, string, string[], boolean][] = [
  [/^(.+) isn't signed in on this (Mac|PC)\. Open (Terminal|PowerShell), run `(.+)` and sign in\. Then send the message again\.$/s, "{name} isn't signed in on this {computer}. Open {terminal}, run `{command}` and sign in. Then send the message again.", ["name", "computer", "terminal", "command"], false],
  [/^This version of (.+) is too old for George\. Open (Terminal|PowerShell) and run `(.+)`, then quit George and open it again\.$/s, "This version of {name} is too old for George. Open {terminal} and run `{update}`, then quit George and open it again.", ["name", "terminal", "update"], false],
  [/^Opened the tab (.+)$/s, "Opened the tab {title}", ["title"], false],
  [/^Opened (.+)$/s, "Opened {app}", ["app"], false],
  [/^Pressed (.+)$/s, "Pressed {name}", ["name"], false],
  [/^Recording without (.+) and (.+)\. Allow it for George under Privacy & Security to include it next time\.$/s, "Recording without {first} and {second}. Allow it for George under Privacy & Security to include it next time.", ["first", "second"], true],
  [/^Recording without (.+)\. Allow it for George under Privacy & Security to include it next time\.$/s, "Recording without {first}. Allow it for George under Privacy & Security to include it next time.", ["first"], true],
];

/** Re-render a component when the language changes. Call it at the top of each root. */
export function useLanguage(): UiLanguage {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => current,
  );
}
