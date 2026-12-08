import type { Settings } from "@/lib/types";
import type { VaultStatusView } from "@/lib/vault";
import { formatReason } from "@/lib/ledgerReasons";
import { SOL_ADDR_RE } from "@/lib/vault";
import { csvCell } from "./tradeFormats";
import {
  network,
  address,
  amount,
  decimal,
  now,
  randomAddr,
  requireIdleWallet,
  requirePassword,
  state,
  vaultConfig,
  wallet,
} from "./model";

export type Args = Record<string, unknown>;
const fee = 5000n;
export const sendRules = { fee_lamports: Number(fee), usdc_fee_lamports: Number(fee), priority: "off", rent_exempt_min: 890880, ata_rent: 2039280 };
export const sendQuote = { ata_exists: true, sol_need: Number(fee), fee_lamports: Number(fee), rent_exempt_min: sendRules.rent_exempt_min };
const DEMO_USDT_MINT = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB";
const demoUsdtBalances = new Map<string, bigint>();
const demoUsdtKeyFor = (addr: string) => `${state.settings.chain_id}:${addr}`;
const demoUsdtGetFor = (addr: string) => demoUsdtBalances.get(demoUsdtKeyFor(addr)) ?? 25_000_000n;
const demoUsdtKey = () => demoUsdtKeyFor(address());
const demoUsdtGet = () => demoUsdtGetFor(address());

export function sendableTokens() {
  const raw = demoUsdtGet();
  if (raw <= 0n) return [];
  return [
    {
      mint: DEMO_USDT_MINT,
      symbol: "USDT",
      name: "Tether USD",
      decimals: 6,
      program: "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
      balance: decimal(raw),
      raw: String(raw),
      official: true,
    },
  ];
}

export function saveSettings(form: Settings) {
  if (form.chain_id !== state.settings.chain_id) requireIdleWallet();
  if (!state.networks.has(form.chain_id)) throw new Error("지원하지 않는 네트워크입니다.");
  for (const limits of Object.values(form.limits)) {
    for (const cap of Object.values(limits)) amount(cap);
  }
  state.settings = {
    ...structuredClone(form),
    ...form.limits[String(form.chain_id)],
    hide_balances: state.settings.hide_balances,
    business_mode: state.settings.business_mode,
  };
}

export function requireExpectedWallet(raw: unknown) {
  if (String(raw ?? "").trim() !== address()) {
    throw new Error("계정이 바뀌었습니다. 다시 확인해 주십시오.");
  }
}

export function requireVaultScope(a: Args) {
  requireExpectedWallet(a.expectedWallet);
  if (a.expectedChainId !== state.settings.chain_id) {
    throw new Error("네트워크가 바뀌었습니다. 다시 확인해 주십시오.");
  }
  const cur = wallet().vault;
  if (
    cur &&
    (cur.multisig !== String(a.expectedMultisig ?? "").trim() ||
      cur.spending_limit !== String(a.expectedSpendingLimit ?? "").trim())
  ) {
    throw new Error("연결된 금고가 이미 바뀌었습니다. 다시 확인해 주십시오.");
  }
}

export function discoverVaultLimits(a: Args) {
  const net = network();
  const ms = String(a.multisig ?? "").trim();
  const out = [];
  for (const cfg of net.knownVaults.values()) {
    if (cfg.chain_id !== state.settings.chain_id || cfg.multisig !== ms) continue;
    const sl = net.spendingLimits.get(cfg.spending_limit) ?? { limit: 50000000n, left: 0n };
    out.push({
      ...cfg,
      address: cfg.spending_limit,
      limit_usdc: decimal(sl.limit),
      remaining_usdc: decimal(sl.left),
      period: "day",
      member_authorized: true,
      destination_allowed: true,
      mint_matches_usdc: true,
    });
  }
  return out;
}

export function connectVault(a: Args) {
  requireExpectedWallet(a.expectedWallet);
  if (a.expectedChainId !== state.settings.chain_id) {
    throw new Error("네트워크가 바뀌었습니다. 다시 시도하십시오.");
  }
  const net = network();
  const key = `${String(a.multisig ?? "").trim()}:${String(a.spendingLimit ?? "").trim()}`;
  const found = net.knownVaults.get(key);
  if (!found || found.chain_id !== state.settings.chain_id) {
    throw new Error("체험용 금고 주소를 확인해 주세요.");
  }
  wallet().vault = { ...found, label: String(a.label ?? "") || found.label };
  return vaultView();
}

export function createDevnetVault(a: Args) {
  if (state.locked) throw new Error("긴급 잠금 중입니다.");
  const net = network();
  const w = wallet();
  requirePassword(a.password);
  if (a.expectedChainId !== state.settings.chain_id || state.settings.chain_id !== 103) {
    throw new Error("현재 네트워크가 데브넷이 아닙니다.");
  }
  if (String(a.expectedFrom ?? "").trim() !== address()) {
    throw new Error("화면을 연 뒤 계정이 바뀌었습니다. 다시 시도하십시오.");
  }
  const limit = amount(String(a.dailyLimitUsdc ?? ""));
  const freshVault = {
    multisig: randomAddr(),
    spending_limit: randomAddr(),
    vault: randomAddr(),
    vault_index: 0,
    label: String(a.label ?? "") || vaultConfig.label,
    chain_id: 103,
  };
  net.vaultBalances.set(freshVault.vault, 0n);
  net.spendingLimits.set(freshVault.spending_limit, { limit, left: limit });
  net.knownVaults.set(`${freshVault.multisig}:${freshVault.spending_limit}`, { ...freshVault });
  w.vault = freshVault;
  return { config: w.vault, view: vaultView(), signature: "demo-" + crypto.randomUUID(), status: "confirmed" };
}

export function vaultView(): VaultStatusView {
  const net = network();
  const w = wallet();
  if (!w.vault) throw new Error("연결된 금고가 없습니다.");
  const bal = net.vaultBalances.get(w.vault.vault) ?? 0n;
  const sl = net.spendingLimits.get(w.vault.spending_limit) ?? { limit: 50000000n, left: 0n };
  return {
    config: w.vault,
    threshold: 2,
    member_count: 2,
    members: [address(), w.vault.multisig],
    vault_usdc: decimal(bal),
    vault_usdc_units: bal.toString(),
    vault_sol: "0.12",
    limit_usdc: decimal(sl.limit),
    limit_units: sl.limit.toString(),
    remaining_usdc: decimal(sl.left),
    remaining_units: sl.left.toString(),
    period: "day",
    last_reset: now(),
    active_wallet: address(),
    member_authorized: true,
    destination_allowed: true,
    mint_matches_usdc: true,
    budu_ata_exists: true,
    sol_need_lamports: Number(fee),
    rent_exempt_min: sendRules.rent_exempt_min,
  };
}

export function topup(a: Args) {
  if (state.locked) throw new Error("긴급 잠금 중입니다.");
  const net = network();
  const w = wallet();
  requirePassword(a.password);
  const view = vaultView();
  const signature = "demo-" + String(a.intentId);
  const previous = w.topups.find((row) => row.signature === signature);
  if (previous) return previous;
  const value = amount(String(a.amount));
  const bal = net.vaultBalances.get(view.config.vault) ?? 0n;
  const sl = net.spendingLimits.get(view.config.spending_limit) ?? { limit: 0n, left: 0n };
  if (
    a.expectedChainId !== state.settings.chain_id ||
    a.expectedMultisig !== view.config.multisig ||
    a.expectedSpendingLimit !== view.config.spending_limit ||
    !view.member_authorized ||
    a.expectedTo !== address() ||
    !value ||
    value > sl.left ||
    value > bal ||
    w.sol < fee
  )
    throw new Error("금고 권한과 남은 한도·잔액을 확인해 주세요.");
  const record = {
    ts: now(),
    vault: view.config.vault,
    to: address(),
    units: Number(value),
    units_str: String(value),
    signature,
    status: "confirmed",
    detail: "",
    valid_until: 0,
    chain_id: state.settings.chain_id,
  };
  net.spendingLimits.set(view.config.spending_limit, { limit: sl.limit, left: sl.left - value });
  net.vaultBalances.set(view.config.vault, bal - value);
  w.usdc += value;
  w.sol -= fee;
  w.topups.unshift(record);
  return record;
}

export function send(a: Args) {
  if (state.locked) throw new Error("긴급 잠금 중입니다.");
  requirePassword(a.password);
  const mint = typeof a.mint === "string" ? a.mint.trim() : "";
  const isSpl = mint.length > 0;
  if (isSpl && mint !== DEMO_USDT_MINT) throw new Error("데모에서 지원하지 않는 토큰 민트입니다.");
  const token = isSpl ? "USDT" : a.token === "SOL" ? "SOL" : a.token === "USDC" ? "USDC" : "";
  if (!token) throw new Error("보낼 토큰을 골라 주십시오.");
  const value = amount(String(a.amount), token === "SOL" ? 9 : 6);
  const to = String(a.to);
  const w = wallet();
  const signature = "demo-" + String(a.intentId);
  const previous = w.sends.find((row) => row.signature === signature);
  if (previous) return previous;
  const solCost = fee + (token === "SOL" ? value : 0n);
  const usdtHave = isSpl ? demoUsdtGet() : 0n;
  if (
    a.expectedChainId !== state.settings.chain_id ||
    !value ||
    !SOL_ADDR_RE.test(to) ||
    to === address() ||
    a.expectedFrom !== address() ||
    w.sol < solCost ||
    (token === "USDC" && w.usdc < value) ||
    (isSpl && usdtHave < value)
  )
    throw new Error("받는 주소와 잔액을 확인해 주세요.");
  const record = {
    ts: now(),
    to,
    token,
    units_str: String(value),
    units: Number(value),
    signature,
    status: "confirmed",
    detail: "",
  } as const;
  const net = network();
  const destIdx = state.accounts.findIndex((acc) => acc.address === to);
  const destWallet = destIdx >= 0 ? net.wallets[destIdx] : null;
  w.sol -= solCost;
  if (token === "SOL" && destWallet) destWallet.sol += value;
  if (token === "USDC") {
    w.usdc -= value;
    if (destWallet) destWallet.usdc += value;
    else if (net.vaultBalances.has(to)) {
      net.vaultBalances.set(to, (net.vaultBalances.get(to) ?? 0n) + value);
    }
  }
  if (isSpl) {
    demoUsdtBalances.set(demoUsdtKey(), usdtHave - value);
    if (destWallet) {
      demoUsdtBalances.set(demoUsdtKeyFor(to), demoUsdtGetFor(to) + value);
    }
  }
  w.sends.unshift(record);
  return record;
}

function effectiveIdleSecs(lockedIn: number): number {
  const live = Math.max(0, Number(state.settings.auto_lock_mins) * 60);
  if (lockedIn <= 0) return live;
  if (live <= 0) return lockedIn;
  return Math.min(lockedIn, live);
}

export function syncJobIdle(): number {
  const net = network();
  if (!net.job) return 0;
  const idle = effectiveIdleSecs(net.jobIdleSecs);
  if (idle <= 0) {
    net.job.secs_left = 0;
    return 0;
  }
  const elapsed = now() - net.jobUpdatedAt;
  if (elapsed > idle) {
    net.job = null;
    net.jobIdleSecs = 0;
    return 0;
  }
  net.job.secs_left = idle - elapsed;
  return net.job.secs_left;
}

export function sessionRemaining(): number {
  syncJobIdle();
  if (!state.unlocked) return 0;
  const idle = effectiveIdleSecs(state.unlockedIdleSecs);
  if (idle <= 0) return 0;
  const elapsed = now() - state.unlockedAt;
  if (elapsed > idle) {
    state.unlocked = false;
    state.unlockedIdleSecs = 0;
    network().job = null;
    return 0;
  }
  return idle - elapsed;
}

export function checkSimilarAddress(raw: unknown) {
  const target = String(raw ?? "").trim();
  if (!SOL_ADDR_RE.test(target)) return { matches: [], unreadable: false };
  const net = network();
  const pool = [
    ...state.accounts.map((acc) => ({ address: acc.address, source: "account" as const, label: acc.label || `계정 ${acc.index + 1}` })),
    ...net.trusted.map((addr) => ({ address: addr, source: "whitelist" as const, label: "" })),
    ...wallet().history.filter((h) => h.status === "settled").map((h) => ({ address: h.to, source: "payment" as const, label: "" })),
    ...wallet().sends.map((s) => ({ address: s.to, source: "send" as const, label: "" })),
  ];
  const seen = new Set<string>();
  const matches = pool.flatMap((it) => {
    if (it.address === target || seen.has(it.address)) return [];
    seen.add(it.address);
    let pre = 0, suf = 0;
    const min = Math.min(target.length, it.address.length);
    while (pre < min && target[pre].toLowerCase() === it.address[pre].toLowerCase()) pre++;
    while (suf < min && target[target.length - 1 - suf].toLowerCase() === it.address[it.address.length - 1 - suf].toLowerCase()) suf++;
    return pre >= 3 && suf >= 3 ? [{ ...it, prefix_match: pre, suffix_match: suf }] : [];
  });
  return { matches: matches.slice(0, 3), unreadable: false };
}

export function exportReceipt(job: string) {
  const rows = wallet().history.filter((r) => r.job === job);
  const csv = [
    ["시각", "프로젝트", "AI", "구매 대상", "USDC", "상태", "비고"],
    ...rows.map((r) => [
      new Date(r.ts * 1000).toISOString(),
      r.job,
      r.agent,
      r.resource,
      r.amount,
      r.status,
      r.status === "blocked" || r.status === "failed" ? formatReason(r.detail) : "",
    ]),
  ];
  const content = csv.map((row) => row.map((cell) => csvCell(String(cell ?? ""))).join(",")).join("\r\n");
  const url = URL.createObjectURL(new Blob(["\uFEFF", content], { type: "text/csv;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = job + ".csv";
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  return a.download;
}
