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

const darkQueries = new Map<MediaList, string>();
export function applyTheme(theme: string) {
  // Tauri normally changes the webview's preferred color scheme. Apply the same
  // compiled media rules (including Tailwind's nested rules) in this document.
  function collect(rules: CSSRuleList) {
    for (const rule of Array.from(rules)) {
      if (rule instanceof CSSMediaRule && rule.conditionText.includes("(prefers-color-scheme: dark)")) {
        darkQueries.set(rule.media, rule.conditionText);
      }
      if ("cssRules" in rule) collect((rule as CSSGroupingRule).cssRules);
    }
  }
  if (!darkQueries.size) {
    for (const sheet of Array.from(document.styleSheets)) collect(sheet.cssRules);
  }
  for (const [media, original] of darkQueries) {
    media.mediaText =
      theme === "system"
        ? original
        : original.replace("(prefers-color-scheme: dark)", theme === "dark" ? "(min-width: 0px)" : "(max-width: 0px)");
  }
}
