import type { Settings } from "@/lib/types";
import type { VaultStatusView } from "@/lib/vault";
import { SOL_ADDR_RE } from "@/lib/vault";
import { csvCell } from "./tradeFormats";
import {
  network,
  address,
  amount,
  decimal,
  now,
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
const demoUsdtKey = () => `${state.settings.chain_id}:${address()}`;
const demoUsdtGet = () => demoUsdtBalances.get(demoUsdtKey()) ?? 25_000_000n;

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

export function vaultView(): VaultStatusView {
  const net = network();
  if (!net.vault) throw new Error("연결된 금고가 없습니다.");
  return {
    config: net.vault,
    threshold: 2,
    member_count: 2,
    members: [state.accounts[0].address, vaultConfig.multisig],
    vault_usdc: decimal(net.vaultBalance),
    vault_usdc_units: net.vaultBalance.toString(),
    vault_sol: "0.12",
    limit_usdc: decimal(net.vaultLimit),
    limit_units: net.vaultLimit.toString(),
    remaining_usdc: decimal(net.vaultLeft),
    remaining_units: net.vaultLeft.toString(),
    period: "day",
    last_reset: now(),
    active_wallet: address(),
    member_authorized: state.active === 0,
    destination_allowed: state.active === 0,
    mint_matches_usdc: true,
    budu_ata_exists: true,
    sol_need_lamports: Number(fee),
    rent_exempt_min: sendRules.rent_exempt_min,
  };
}

export function topup(a: Args) {
  const net = network();
  requirePassword(a.password);
  const view = vaultView();
  const signature = "demo-" + String(a.intentId);
  const previous = net.topups.find((row) => row.signature === signature);
  if (previous) return previous;
  const value = amount(String(a.amount));
  if (
    a.expectedChainId !== state.settings.chain_id ||
    a.expectedMultisig !== view.config.multisig ||
    a.expectedSpendingLimit !== view.config.spending_limit ||
    !view.member_authorized ||
    a.expectedTo !== address() ||
    !value ||
    value > net.vaultLeft ||
    value > net.vaultBalance ||
    wallet().sol < fee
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
  net.vaultLeft -= value;
  net.vaultBalance -= value;
  wallet().usdc += value;
  wallet().sol -= fee;
  net.topups.unshift(record);
  return record;
}

export function send(a: Args) {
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
  w.sol -= solCost;
  if (token === "USDC") w.usdc -= value;
  if (isSpl) demoUsdtBalances.set(demoUsdtKey(), usdtHave - value);
  w.sends.unshift(record);
  return record;
}

export function checkSimilarAddress(raw: unknown) {
  const target = String(raw ?? "").trim();
  if (!SOL_ADDR_RE.test(target)) return { matches: [], unreadable: false };
  const net = network();
  const pool = [
    ...state.accounts.map((acc) => ({ address: acc.address, source: "account" as const, label: acc.label || `계정 ${acc.index + 1}` })),
    ...net.trusted.map((addr) => ({ address: addr, source: "whitelist" as const, label: "" })),
    ...wallet().history.map((h) => ({ address: h.to, source: "payment" as const, label: "" })),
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
    ["시각", "프로젝트", "AI", "구매 대상", "USDC", "상태"],
    ...rows.map((r) => [new Date(r.ts * 1000).toISOString(), r.job, r.agent, r.resource, r.amount, r.status]),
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
