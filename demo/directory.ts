// 웹 체험하기(demo)용 거래처 주소록 및 데이터 디렉터리 명령 핸들러.
// 네이티브 Rust(`directory/validate.rs`, `contacts/mod.rs`, `seal_store`)와 동일한 검증·체인 대조·잠금 해제 규칙을 재현한다.

import type { BillingMode, DirectoryEndpoint, DirectoryProvider } from "@/data/directory";
import { SEAL_NEEDS_UNLOCK } from "@/lib/sealUnlock";
import { SOL_ADDR_RE } from "@/lib/vault";
import { network, OWNER, state } from "./model";
import type { Args } from "./operations";

type DemoContactMeta = { name: string; company: string };

const MAX_PROVIDERS = 100;
const MAX_ENDPOINTS = 30;
const MAX_IMPORT_BYTES = 256 * 1024;
const MAX_FILE_BYTES = 1024 * 1024;
const BUILTIN_IDS = new Set(["budu-port-krpus"]);

const DEMO_DOMAIN_FIXTURES: Record<string, { name: string; wallets: string[] }> = {
  "dinggi5.github.io/budu": {
    name: "부두 데모 운항팀 · Budu Demo",
    wallets: [OWNER],
  },
  "budu-port-eiejxxx6fa-du.a.run.app": {
    name: "부두 부산항 데이터 게이트웨이 · Budu Port",
    wallets: ["FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww"],
  },
};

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

function assertChainMatches(rawChainId: unknown) {
  if (rawChainId !== undefined && rawChainId !== null && Number(rawChainId) !== state.settings.chain_id) {
    throw new Error("네트워크가 바뀌었습니다 — 화면을 새로고침한 뒤 다시 시도해 주세요.");
  }
}

function requireUnlockedForWhitelist() {
  if (!state.unlocked) throw new Error(SEAL_NEEDS_UNLOCK);
}

const BASE58_ALPHABET = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

function isValidSolanaPubkey(addr: string): boolean {
  if (!SOL_ADDR_RE.test(addr)) return false;
  const bytes = [0];
  for (let i = 0; i < addr.length; i++) {
    let carry = BASE58_ALPHABET.indexOf(addr[i]);
    if (carry < 0) return false;
    for (let j = 0; j < bytes.length; j++) {
      carry += bytes[j] * 58;
      bytes[j] = carry & 0xff;
      carry >>= 8;
    }
    while (carry > 0) {
      bytes.push(carry & 0xff);
      carry >>= 8;
    }
  }
  let leading = 0;
  while (leading < addr.length && addr[leading] === "1") leading++;
  const body = bytes.length === 1 && bytes[0] === 0 ? 0 : bytes.length;
  return leading + body === 32;
}

function reqStr(v: unknown, field: string): string {
  if (typeof v !== "string") throw new Error(`${field} 필드는 문자열이어야 합니다.`);
  return v;
}

function optStr(v: unknown, field: string, fallback = ""): string {
  if (v === undefined) return fallback;
  if (typeof v !== "string") throw new Error(`${field} 필드는 문자열이어야 합니다.`);
  return v;
}

function optBool(v: unknown, field: string): boolean {
  if (v === undefined) return false;
  if (typeof v !== "boolean") throw new Error(`${field} 필드는 불리언(true/false)이어야 합니다.`);
  return v;
}

function optUint(v: unknown, field: string): number {
  if (v === undefined) return 0;
  if (typeof v !== "number" || !Number.isInteger(v) || v < 0) {
    throw new Error(`${field} 필드는 0 이상의 정수여야 합니다.`);
  }
  return v;
}

function cleanText(raw: string, maxChars: number): string {
  return raw
    .replace(/[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2066-\u2069\ufeff]/g, "")
    .trim()
    .slice(0, maxChars)
    .trimEnd();
}

function normalizeDomain(raw: string): string | null {
  const t = raw.trim().replace(/^https:\/\//, "").replace(/\/+$/, "");
  const parts = t.split("/");
  const host = (parts.shift() ?? "").toLowerCase();
  const labels = host.split(".");
  const last = labels[labels.length - 1] ?? "";
  const tldOk = (last.length >= 2 && /^[a-z]+$/.test(last)) || /^xn--[a-z0-9-]+$/.test(last);
  if (labels.length < 2 || host.length > 253 || !tldOk || !labels.every((l) => l.length > 0 && /^[a-z0-9-]+$/.test(l))) {
    return null;
  }
  for (const p of parts) {
    if (!p || p === "." || p === ".." || !/^[A-Za-z0-9._~-]+$/.test(p)) return null;
  }
  return parts.length > 0 ? `${host}/${parts.join("/")}` : host;
}

function normalizePrice(raw: string): string | null {
  const s = raw.trim().replace(/^\$/, "").trim();
  if (!s || s.length > 20 || !/^\d+(?:\.\d{1,6})?$/.test(s)) return null;
  return s;
}

function validateBaseUrl(raw: string, devnetOnly: boolean): string {
  const trimmed = raw.trim().replace(/\/+$/, "");
  let u: URL;
  try {
    u = new URL(trimmed);
  } catch {
    throw new Error("base_url 형식이 올바르지 않습니다.");
  }
  if (u.username || u.password || u.search || u.hash) {
    throw new Error("base_url 에 인증 정보·쿼리·프래그먼트를 넣을 수 없습니다.");
  }
  const loopback = ["127.0.0.1", "localhost", "::1", "[::1]"].includes(u.hostname);
  if (u.protocol === "https:" || (u.protocol === "http:" && devnetOnly && loopback)) {
    return trimmed;
  }
  throw new Error("base_url 은 HTTPS 여야 합니다(데브넷 전용 로컬 주소 제외).");
}

function normalizeProvider(raw: unknown): DirectoryProvider {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    throw new Error("파트너 공급사 항목은 객체여야 합니다.");
  }
  const r = raw as Record<string, unknown>;
  const id = reqStr(r.id, "id").trim().toLowerCase();
  if (!/^[a-z0-9][a-z0-9._-]{1,63}$/.test(id)) throw new Error(`공급사 ID 형식이 올바르지 않습니다: ${id}`);
  if (BUILTIN_IDS.has(id)) throw new Error("기본 내장 공급사 ID 는 덮어쓸 수 없습니다.");
  const name = cleanText(reqStr(r.name, "name"), 64);
  if (!name) throw new Error("공급사 이름이 비어 있습니다.");
  const countryCode = reqStr(r.country_code, "country_code").trim().toUpperCase();
  if (!/^[A-Z]{2}$/.test(countryCode)) throw new Error("country_code 는 2자리 영문 코드여야 합니다.");
  const portCode = reqStr(r.port_code, "port_code").trim().toUpperCase();
  if (!/^[A-Z0-9]{2,12}$/.test(portCode)) throw new Error("port_code 는 2~12자 영문·숫자 코드여야 합니다.");
  const portLabel = cleanText(reqStr(r.port_label, "port_label"), 48);
  if (!portLabel) throw new Error("항만 표시 이름(port_label)이 비어 있습니다.");

  if (r.pay_to !== undefined && (!r.pay_to || typeof r.pay_to !== "object" || Array.isArray(r.pay_to))) {
    throw new Error("pay_to 필드는 객체여야 합니다.");
  }
  const payToRaw = (r.pay_to ?? {}) as Record<string, unknown>;
  const mainnet = optStr(payToRaw.mainnet, "pay_to.mainnet").trim();
  const devnet = optStr(payToRaw.devnet, "pay_to.devnet").trim();
  if (!mainnet && !devnet) throw new Error("pay_to 에 mainnet 또는 devnet 솔라나 주소가 하나 이상 필요합니다.");
  if (mainnet && !isValidSolanaPubkey(mainnet)) throw new Error("pay_to.mainnet 이 올바른 솔라나 주소가 아닙니다.");
  if (devnet && !isValidSolanaPubkey(devnet)) throw new Error("pay_to.devnet 이 올바른 솔라나 주소가 아닙니다.");

  const baseUrl = validateBaseUrl(reqStr(r.base_url, "base_url"), !mainnet && Boolean(devnet));
  const rawDomain = optStr(r.org_domain, "org_domain").trim();
  const orgDomain = rawDomain ? normalizeDomain(rawDomain) : "";
  if (rawDomain && !orgDomain) throw new Error("org_domain 형식이 올바르지 않습니다.");
  const payOnSuccess = optBool(r.pay_on_success, "pay_on_success");

  if (!Array.isArray(r.endpoints) || r.endpoints.length === 0 || r.endpoints.length > MAX_ENDPOINTS) {
    throw new Error(`endpoints 는 1~${MAX_ENDPOINTS}개 사이여야 합니다.`);
  }
  const seenPaths = new Set<string>();
  const endpoints: DirectoryEndpoint[] = r.endpoints.map((epRaw) => {
    if (!epRaw || typeof epRaw !== "object" || Array.isArray(epRaw)) throw new Error("엔드포인트 항목이 올바르지 않습니다.");
    const ep = epRaw as Record<string, unknown>;
    const p = reqStr(ep.path, "endpoints[].path").trim();
    if (!p.startsWith("/") || p.length < 2 || p.length > 120 || p.includes("//") || p.includes("..") || /\s/.test(p)) {
      throw new Error(`엔드포인트 경로가 올바르지 않습니다: ${p}`);
    }
    const lower = p.toLowerCase();
    if (seenPaths.has(lower)) throw new Error(`중복된 엔드포인트 경로입니다: ${p}`);
    seenPaths.add(lower);
    const title = cleanText(reqStr(ep.title, "endpoints[].title"), 80);
    if (!title) throw new Error(`엔드포인트(${p}) 제목이 비어 있습니다.`);
    const price = normalizePrice(reqStr(ep.price_usdc, "endpoints[].price_usdc"));
    if (!price) throw new Error(`엔드포인트(${p}) price_usdc 형식이 올바르지 않습니다.`);
    const bm = optStr(ep.billing_mode, "endpoints[].billing_mode", "partner_api").trim();
    if (bm !== "public_raw_free" && bm !== "public_raw_paid" && bm !== "processed_brief" && bm !== "partner_api") {
      throw new Error(`엔드포인트(${p}) billing_mode 가 올바르지 않습니다.`);
    }
    return {
      path: p,
      title,
      title_en: cleanText(optStr(ep.title_en, "endpoints[].title_en"), 80),
      price_usdc: price,
      billing_mode: bm as BillingMode,
      fresh_secs: Math.min(86_400 * 30, optUint(ep.fresh_secs, "endpoints[].fresh_secs")),
      source_label: cleanText(optStr(ep.source_label, "endpoints[].source_label"), 80),
    };
  });

  return {
    id,
    name,
    name_en: cleanText(optStr(r.name_en, "name_en"), 64),
    operator: cleanText(optStr(r.operator, "operator"), 64),
    country_code: countryCode,
    port_code: portCode,
    port_label: portLabel,
    port_label_en: cleanText(optStr(r.port_label_en, "port_label_en"), 48),
    base_url: baseUrl,
    org_domain: orgDomain ?? "",
    pay_on_success: payOnSuccess,
    pay_to: { mainnet, devnet },
    endpoints,
    builtin: false,
  };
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
    if (!seen.has(addr)) entries.push({ addr, name: "", company: "", auto: true });
  }
  return { chain_id: chainId, entries, error: null };
}

export function demoSaveContact(a: Args) {
  assertChainMatches(a.chainId);
  const addr = String(a.addr ?? "").trim();
  if (!isValidSolanaPubkey(addr)) throw new Error("솔라나 주소가 아닙니다");
  const net = network();
  const curAuto = net.trusted.includes(addr);
  if ((a.auto === true && !curAuto) || (a.auto === false && curAuto)) requireUnlockedForWhitelist();
  metaMap(state.settings.chain_id).set(addr, { name: String(a.name ?? "").trim(), company: String(a.company ?? "").trim() });
  if (a.auto === true && !net.trusted.includes(addr)) net.trusted.push(addr);
  if (a.auto === false) net.trusted = net.trusted.filter((x) => x !== addr);
}

export function demoSetContactAuto(a: Args) {
  assertChainMatches(a.chainId);
  const addr = String(a.addr ?? "").trim();
  const on = Boolean(a.on);
  const net = network();
  const curAuto = net.trusted.includes(addr);
  if (on !== curAuto) requireUnlockedForWhitelist();
  if (on) {
    if (!isValidSolanaPubkey(addr)) throw new Error("솔라나 주소가 아닙니다");
    if (!net.trusted.includes(addr)) net.trusted.push(addr);
  } else {
    net.trusted = net.trusted.filter((x) => x !== addr);
    if (curAuto && !metaMap(state.settings.chain_id).has(addr)) metaMap(state.settings.chain_id).set(addr, { name: "", company: "" });
  }
}

export function demoRemoveContact(a: Args) {
  assertChainMatches(a.chainId);
  const addr = String(a.addr ?? "").trim();
  const net = network();
  if (net.trusted.includes(addr)) requireUnlockedForWhitelist();
  net.trusted = net.trusted.filter((x) => x !== addr);
  metaMap(state.settings.chain_id).delete(addr);
}

export function demoRenameContactCompany(a: Args) {
  assertChainMatches(a.chainId);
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
  if (new TextEncoder().encode(rawJson).byteLength > MAX_IMPORT_BYTES) {
    throw new Error("가져올 JSON 크기가 256 KB 를 넘습니다.");
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson.trim());
  } catch {
    throw new Error("파트너 디렉터리 JSON 형식을 읽지 못했습니다.");
  }
  let rawList: unknown[];
  if (Array.isArray(parsed)) {
    rawList = parsed;
  } else if (parsed && typeof parsed === "object" && Array.isArray((parsed as { providers?: unknown }).providers)) {
    const ver = (parsed as { v?: unknown }).v;
    if (ver !== undefined && ver !== null && ver !== 1) {
      throw new Error("지원하지 않는 디렉터리 스키마 버전입니다(v=1만 지원).");
    }
    rawList = (parsed as { providers: unknown[] }).providers;
  } else if (parsed && typeof parsed === "object") {
    rawList = [parsed];
  } else {
    rawList = [];
  }
  if (rawList.length === 0) throw new Error("가져올 공급사 항목이 비어 있습니다.");

  const seenIds = new Set<string>();
  const normalized: DirectoryProvider[] = [];
  for (const item of rawList) {
    const p = normalizeProvider(item);
    if (seenIds.has(p.id)) throw new Error(`가져온 JSON 안에 중복된 공급사 ID 가 있습니다: ${p.id}`);
    seenIds.add(p.id);
    normalized.push(p);
  }

  // 임시 배열에서 전체 병합·크기 검사까지 통과한 뒤 한 번만 교체(원자적 배치 반영).
  const next = [...customDirectory];
  for (const p of normalized) {
    const idx = next.findIndex((cur) => cur.id === p.id);
    if (idx >= 0) next[idx] = p;
    else {
      if (next.length >= MAX_PROVIDERS) throw new Error(`파트너 공급사는 최대 ${MAX_PROVIDERS}곳까지 등록할 수 있습니다.`);
      next.push(p);
    }
  }
  if (new TextEncoder().encode(JSON.stringify(next, null, 2)).byteLength > MAX_FILE_BYTES) {
    throw new Error("파트너 디렉터리 전체 크기가 상한(1 MiB)을 초과해 저장하지 않았습니다.");
  }
  customDirectory = next;
  return customDirectory;
}

export function demoRemoveDirectoryPartner(id: string) {
  const target = id.trim().toLowerCase();
  customDirectory = customDirectory.filter((p) => p.id !== target);
  return customDirectory;
}

export function demoVerifyDirectoryDomain(domain: string, wallet: string) {
  const norm = normalizeDomain(domain);
  if (!norm) return { state: "invalid_domain", name: "" };
  const cleanWallet = wallet.trim();
  if (!isValidSolanaPubkey(cleanWallet)) return { state: "invalid_wallet", name: "" };
  const entry = DEMO_DOMAIN_FIXTURES[norm];
  if (!entry) return { state: "missing", name: "" };
  if (!entry.wallets.includes(cleanWallet)) return { state: "wallet", name: entry.name };
  return { state: "ok", name: entry.name };
}

export function dispatchDirectoryCommand(cmd: string, a: Args): { handled: true; value: unknown } | { handled: false } {
  const str = (k: string) => String(a[k] ?? "");
  const ok = (value: unknown = undefined) => ({ handled: true as const, value });
  const net = network();
  switch (cmd) {
    case "get_trusted_addrs": return ok({ chain_id: state.settings.chain_id, addrs: net.trusted });
    case "add_trusted_addr":
      assertChainMatches(a.chainId);
      requireUnlockedForWhitelist();
      if (!isValidSolanaPubkey(str("to"))) throw new Error("주소를 확인해 주세요.");
      if (!net.trusted.includes(str("to"))) net.trusted.push(str("to"));
      return ok();
    case "remove_trusted_addr":
      assertChainMatches(a.chainId);
      requireUnlockedForWhitelist();
      net.trusted = net.trusted.filter((to) => to !== a.to);
      return ok();
    case "is_trusted_addr": return ok(net.trusted.includes(str("to")));
    case "get_contacts": return ok(demoGetContacts());
    case "save_contact": return ok(demoSaveContact(a));
    case "set_contact_auto": return ok(demoSetContactAuto(a));
    case "remove_contact": return ok(demoRemoveContact(a));
    case "rename_contact_company": return ok(demoRenameContactCompany(a));
    case "get_custom_directory": return ok(demoGetCustomDirectory());
    case "import_directory_partner": return ok(demoImportDirectoryPartner(str("rawJson")));
    case "remove_directory_partner": return ok(demoRemoveDirectoryPartner(str("id")));
    case "verify_directory_domain": return ok(demoVerifyDirectoryDomain(str("domain"), str("wallet")));
    default: return { handled: false };
  }
}
