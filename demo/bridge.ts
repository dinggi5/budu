import { version } from "../package.json";

const bus = new EventTarget();
let nextId = 0;

export async function listen<T>(name: string, handler: (event: { event: string; id: number; payload: T }) => void) {
  const id = ++nextId;
  const run = (event: Event) => handler({ event: name, id, payload: (event as CustomEvent<T>).detail });
  bus.addEventListener(name, run);
  return () => bus.removeEventListener(name, run);
}

export async function emit<T>(name: string, payload?: T) {
  bus.dispatchEvent(new CustomEvent(name, { detail: payload }));
}

export const getCurrentWindow = () => ({ label: "window" });
export const getVersion = async () => version;

export async function openUrl(value: string) {
  const url = new URL(value);
  if (url.hostname === "explorer.solana.com" && url.pathname.startsWith("/tx/demo-")) {
    await emit("demo-explorer");
    return;
  }
  if (url.protocol === "https:" || url.origin === location.origin) {
    window.open(url.href, "_blank", "noopener,noreferrer");
  }
}

// export_job_receipt starts the browser download at the user's click.
export async function revealItemInDir() {}

const DARK_QUERY_RE = /\(\s*prefers-color-scheme\s*:\s*dark\s*\)/gi;
const darkQueries = new Map<MediaList, string>();
const scannedSheets = new WeakSet<CSSStyleSheet>();
let currentTheme = "light";
let mediaListening = false;

function syncThemeColor() {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (!meta) return;
  const isDark =
    currentTheme === "dark" ||
    (currentTheme === "system" && window.matchMedia?.("(prefers-color-scheme: dark)").matches);
  meta.content = isDark ? "#304B67" : "#004B95";
}

export function applyTheme(theme: string) {
  currentTheme = theme;
  // Tauri normally changes the webview's preferred color scheme. Apply the same
  // compiled media rules (including Tailwind's nested rules) in this document.
  function collect(rules: CSSRuleList) {
    for (const rule of Array.from(rules)) {
      if (rule instanceof CSSMediaRule && DARK_QUERY_RE.test(rule.conditionText)) {
        DARK_QUERY_RE.lastIndex = 0;
        if (!darkQueries.has(rule.media)) darkQueries.set(rule.media, rule.conditionText);
      }
      DARK_QUERY_RE.lastIndex = 0;
      if ("cssRules" in rule) collect((rule as CSSGroupingRule).cssRules);
    }
  }
  for (const sheet of Array.from(document.styleSheets)) {
    if (scannedSheets.has(sheet)) continue;
    try {
      collect(sheet.cssRules);
      scannedSheets.add(sheet);
    } catch {
      /* ignore cross-origin stylesheets */
    }
  }
  for (const [media, original] of darkQueries) {
    media.mediaText =
      theme === "system"
        ? original
        : original.replace(DARK_QUERY_RE, theme === "dark" ? "(min-width: 0px)" : "(max-width: 0px)");
  }
  if (!mediaListening && typeof window !== "undefined" && window.matchMedia) {
    mediaListening = true;
    window.matchMedia("(prefers-color-scheme: dark)").addEventListener?.("change", () => {
      if (currentTheme === "system") syncThemeColor();
    });
  }
  syncThemeColor();
}
