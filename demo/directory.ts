// 웹 체험하기(demo)용 거래처 주소록 및 데이터 디렉터리 명령 핸들러.

import type { DirectoryProvider } from "@/data/directory";
import { SOL_ADDR_RE } from "@/lib/vault";
import { network, state } from "./model";
import type { Args } from "./operations";

type DemoContactMeta = { name: string; company: string };

const contactMetaByChain = new Map<number, Map<string, DemoContactMeta>>();
let customDirectory: DirectoryProvider[] = [];

function metaMap(chainId: number): Map<string, DemoContactMeta> {
  let m = contactMetaByChain.get(chainId);
  if (!m) {
    m = new Map();
    contactMetaByChain.set(chainId, m);
  }
  return m;
}

export function demoGetContacts() {
  const chainId = state.settings.chain_id;
  const net = network();
  const meta = metaMap(chainId);
  const seen = new Set<string>();
  const entries = [];
  for (const [addr, info] of meta.entries()) {
    seen.add(addr);
    entries.push({ addr, name: info.name, company: info.company, auto: net.trusted.includes(addr) });
  }
  for (const addr of net.trusted) {
    if (!seen.has(addr)) {
      entries.push({ addr, name: "", company: "", auto: true });
    }
  }
  return { chain_id: chainId, entries, error: null };
}

export function demoSaveContact(a: Args) {
  const addr = String(a.addr ?? "").trim();
  if (!SOL_ADDR_RE.test(addr)) throw new Error("솔라나 주소가 아닙니다");
  const chainId = state.settings.chain_id;
  const net = network();
  metaMap(chainId).set(addr, { name: String(a.name ?? "").trim(), company: String(a.company ?? "").trim() });
  if (a.auto === true && !net.trusted.includes(addr)) net.trusted.push(addr);
  if (a.auto === false) net.trusted = net.trusted.filter((x) => x !== addr);
}

export function demoSetContactAuto(a: Args) {
  const addr = String(a.addr ?? "").trim();
  const on = Boolean(a.on);
  const net = network();
  if (on) {
    if (!SOL_ADDR_RE.test(addr)) throw new Error("솔라나 주소가 아닙니다");
    if (!net.trusted.includes(addr)) net.trusted.push(addr);
  } else {
    const wasOn = net.trusted.includes(addr);
    net.trusted = net.trusted.filter((x) => x !== addr);
    if (wasOn && !metaMap(state.settings.chain_id).has(addr)) {
      metaMap(state.settings.chain_id).set(addr, { name: "", company: "" });
    }
  }
}

export function demoRemoveContact(a: Args) {
  const addr = String(a.addr ?? "").trim();
  const net = network();
  net.trusted = net.trusted.filter((x) => x !== addr);
  metaMap(state.settings.chain_id).delete(addr);
}

export function demoRenameContactCompany(a: Args) {
  const from = String(a.from ?? "").trim();
  const to = String(a.to ?? "").trim();
  if (!from || from === to) return;
  for (const info of metaMap(state.settings.chain_id).values()) {
    if (info.company === from) info.company = to;
  }
}

export function demoGetCustomDirectory() {
  return { providers: customDirectory, error: null };
}

export function demoImportDirectoryPartner(rawJson: string) {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson.trim());
  } catch {
    throw new Error("파트너 디렉터리 JSON 형식을 읽지 못했습니다.");
  }
  const items: DirectoryProvider[] = Array.isArray(parsed)
    ? (parsed as DirectoryProvider[])
    : parsed && typeof parsed === "object" && Array.isArray((parsed as { providers?: unknown }).providers)
      ? ((parsed as { providers: DirectoryProvider[] }).providers)
      : parsed && typeof parsed === "object"
        ? [parsed as DirectoryProvider]
        : [];
  if (items.length === 0) throw new Error("가져올 공급사 항목이 비어 있습니다.");
  for (const item of items) {
    if (!item.id || item.id === "budu-port-krpus" || !item.name || !Array.isArray(item.endpoints) || item.endpoints.length === 0) {
      throw new Error("유효한 파트너 디렉터리 항목이 아닙니다.");
    }
    const idx = customDirectory.findIndex((p) => p.id === item.id);
    if (idx >= 0) customDirectory[idx] = { ...item, builtin: false };
    else customDirectory.push({ ...item, builtin: false });
  }
  return customDirectory;
}

export function demoRemoveDirectoryPartner(id: string) {
  customDirectory = customDirectory.filter((p) => p.id !== id);
  return customDirectory;
}

export function demoVerifyDirectoryDomain(domain: string) {
  if (domain.trim().toLowerCase() === "dinggi5.github.io/budu") {
    return { state: "ok", name: "부두 데모 운항팀 · Budu Demo" };
  }
  return { state: "missing", name: "" };
}

export function dispatchDirectoryCommand(cmd: string, a: Args): { handled: true; value: unknown } | { handled: false } {
  const str = (k: string) => String(a[k] ?? "");
  const net = network();
  switch (cmd) {
    case "get_trusted_addrs":
      return { handled: true, value: { chain_id: state.settings.chain_id, addrs: net.trusted } };
    case "add_trusted_addr":
      if (!SOL_ADDR_RE.test(str("to"))) throw new Error("주소를 확인해 주세요.");
      if (!net.trusted.includes(str("to"))) net.trusted.push(str("to"));
      return { handled: true, value: undefined };
    case "remove_trusted_addr":
      net.trusted = net.trusted.filter((to) => to !== a.to);
      return { handled: true, value: undefined };
    case "is_trusted_addr":
      return { handled: true, value: net.trusted.includes(str("to")) };
    case "get_contacts":
      return { handled: true, value: demoGetContacts() };
    case "save_contact":
      demoSaveContact(a);
      return { handled: true, value: undefined };
    case "set_contact_auto":
      demoSetContactAuto(a);
      return { handled: true, value: undefined };
    case "remove_contact":
      demoRemoveContact(a);
      return { handled: true, value: undefined };
    case "rename_contact_company":
      demoRenameContactCompany(a);
      return { handled: true, value: undefined };
    case "get_custom_directory":
      return { handled: true, value: demoGetCustomDirectory() };
    case "import_directory_partner":
      return { handled: true, value: demoImportDirectoryPartner(str("rawJson")) };
    case "remove_directory_partner":
      return { handled: true, value: demoRemoveDirectoryPartner(str("id")) };
    case "verify_directory_domain":
      return { handled: true, value: demoVerifyDirectoryDomain(str("domain")) };
    default:
      return { handled: false };
  }
}
