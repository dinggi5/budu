// Squads v4 비즈니스 금고 프론트 타입 · 포맷 헬퍼.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t } from "./i18n";
import { useSync } from "./sync";

export interface VaultConfig {
  multisig: string;
  spending_limit: string;
  vault: string;
  vault_index: number;
  label: string;
  chain_id: number;
}

export interface VaultStatusView {
  config: VaultConfig;
  threshold: number;
  member_count: number;
  members?: string[];
  vault_usdc: string;
  vault_usdc_units: string;
  vault_sol: string;
  limit_usdc: string;
  limit_units: string;
  remaining_usdc: string;
  remaining_units: string;
  period: "one_time" | "day" | "week" | "month" | string;
  last_reset: number;
  member_authorized: boolean;
  destination_allowed: boolean;
  mint_matches_usdc: boolean;
  budu_ata_exists: boolean;
  sol_need_lamports: number;
  rent_exempt_min: number;
  active_wallet: string;
}

export interface DiscoveredSpendingLimit {
  address: string;
  vault: string;
  vault_index: number;
  limit_usdc: string;
  remaining_usdc: string;
  period: string;
  member_authorized: boolean;
  destination_allowed: boolean;
  mint_matches_usdc: boolean;
}

export interface VaultTopupRecord {
  ts: number;
  vault: string;
  to: string;
  units: number;
  units_str: string;
  signature: string;
  status: string;
  detail: string;
  valid_until: number;
  slot?: number | null;
  finalized?: boolean;
  chain_id: number;
}

export interface VaultTopupResult {
  signature: string;
  status: string;
}

export interface VaultCreateResult {
  signature: string;
  status: string;
  config: VaultConfig;
  view: VaultStatusView | null;
}

export const SOL_ADDR_RE = /^[1-9A-HJ-NP-Za-km-z]{32,44}$/;

export function periodLabel(period: string): string {
  switch (period) {
    case "one_time":
      return t("1회성", "One-time");
    case "day":
      return t("하루마다 초기화", "Resets daily");
    case "week":
      return t("일주일마다 초기화", "Resets weekly");
    case "month":
      return t("한 달마다 초기화", "Resets monthly");
    default:
      return period;
  }
}

export function unitsToDecimal(units: bigint, decimals: number): string {
  const base = 10n ** BigInt(decimals);
  const int = units / base;
  const frac = (units % base).toString().padStart(decimals, "0").replace(/0+$/, "");
  return frac ? `${int}.${frac}` : `${int}`;
}

export function decimalToUnits(s: string, decimals: number): bigint | null {
  const trimmed = s.trim();
  const m = /^(\d*)(?:\.(\d*))?$/.exec(trimmed);
  if (!m || (m[1] === "" && !m[2])) return null;
  const int = m[1] || "0";
  const frac = m[2] ?? "";
  if (frac.length > decimals) return null;
  const padded = frac.padEnd(decimals, "0");
  try {
    return BigInt(int) * 10n ** BigInt(decimals) + BigInt(padded || "0");
  } catch {
    return null;
  }
}

export function maxTopupUnits(view: VaultStatusView): bigint {
  try {
    const v = BigInt(view.vault_usdc_units);
    const r = BigInt(view.remaining_units);
    return v < r ? v : r;
  } catch {
    return 0n;
  }
}

export function topupStatusLabel(status: string): string {
  switch (status) {
    case "confirmed":
      return t("충전 완료", "Completed");
    case "sending":
      return t("확인 중", "Confirming");
    case "failed":
      return t("실패", "Failed");
    case "expired":
      return t("만료", "Expired");
    case "unknown":
      return t("결말 모름", "Unknown");
    default:
      return status;
  }
}

/** 메모리 SWR 캐시 — 탭을 오가거나 충전 시트를 다시 열 때 스피너 없이 마지막 상태를 바로 그린다. */
const vaultViewCache = new Map<string, VaultStatusView>();
let vaultCacheEpoch = 0;
const cacheKey = (chainId: number, addr: string) => `${chainId}:${addr.trim()}`;

export function getVaultCacheEpoch(): number {
  return vaultCacheEpoch;
}

export function getCachedVaultView(chainId: number, addr: string): VaultStatusView | null {
  return vaultViewCache.get(cacheKey(chainId, addr)) ?? null;
}

export function setCachedVaultView(v: VaultStatusView, epoch?: number) {
  if (epoch !== undefined && epoch !== vaultCacheEpoch) return;
  vaultViewCache.set(cacheKey(v.config.chain_id, v.active_wallet), v);
}

export function clearCachedVaultView(chainId?: number) {
  vaultCacheEpoch += 1;
  if (chainId === undefined) {
    vaultViewCache.clear();
    return;
  }
  const prefix = `${chainId}:`;
  for (const k of vaultViewCache.keys()) {
    if (k.startsWith(prefix)) vaultViewCache.delete(k);
  }
}

const BIZ_KEY = "budu.businessMode";
const BIZ_EVT = "budu:businessMode";

export function enableBusinessMode() {
  try {
    localStorage.setItem(BIZ_KEY, "on");
  } catch {
    /* ignore */
  }
  window.dispatchEvent(new Event(BIZ_EVT));
}

/** 비즈니스 모드 활성 여부 — 한 번 켜면 유지되며, 기존 금고·회사 신원이 있으면 자동으로 켜진다. */
export function useBusinessMode(hasVault: boolean): boolean {
  const read = () => {
    try {
      return localStorage.getItem(BIZ_KEY) === "on";
    } catch {
      return false;
    }
  };
  const [on, setOn] = useState<boolean>(read);

  useEffect(() => {
    const sync = () => setOn(read());
    const onStorage = (e: StorageEvent) => {
      if (e.key === BIZ_KEY) sync();
    };
    window.addEventListener(BIZ_EVT, sync);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener(BIZ_EVT, sync);
      window.removeEventListener("storage", onStorage);
    };
  }, []);

  useEffect(() => {
    if (hasVault && !on) enableBusinessMode();
  }, [hasVault, on]);

  useEffect(() => {
    if (on) return;
    let alive = true;
    invoke<{ domain?: string }>("get_identity")
      .then((v) => {
        if (alive && v?.domain) enableBusinessMode();
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [on]);

  return on || hasVault;
}

/** 활성 체인에 연결된 회사 금고 설정을 읽는다(홈 «금고 충전» 노출 판정용). */
export function useVaultConfig(chainId: number | undefined, address: string) {
  const [vaultConfig, setVaultConfig] = useState<VaultConfig | null>(null);
  const reqSeq = useRef(0);
  const reloadVault = useCallback(() => {
    const seq = ++reqSeq.current;
    invoke<VaultConfig | null>("get_vault_config")
      .then((cfg) => {
        if (reqSeq.current !== seq) return;
        setVaultConfig(cfg && (chainId === undefined || cfg.chain_id === chainId) ? cfg : null);
      })
      .catch(() => {
        if (reqSeq.current === seq) setVaultConfig(null);
      });
  }, [chainId]);
  useEffect(() => {
    reloadVault();
  }, [reloadVault, address]);
  useSync(reloadVault);
  const scoped = vaultConfig && (chainId === undefined || vaultConfig.chain_id === chainId) ? vaultConfig : null;
  return { vaultConfig: scoped, reloadVault };
}
