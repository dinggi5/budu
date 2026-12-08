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

export function clearCachedVaultView(chainId?: number, addr?: string) {
  vaultCacheEpoch += 1;
  if (chainId === undefined) {
    vaultViewCache.clear();
    return;
  }
  if (addr !== undefined) {
    vaultViewCache.delete(cacheKey(chainId, addr));
    return;
  }
  const prefix = `${chainId}:`;
  for (const k of vaultViewCache.keys()) {
    if (k.startsWith(prefix)) vaultViewCache.delete(k);
  }
}

const LEGACY_BIZ_KEY = "budu.businessMode";

function readLegacyBusinessPref(): boolean {
  try {
    return localStorage.getItem(LEGACY_BIZ_KEY) === "on";
  } catch {
    return false;
  }
}

function clearLegacyBusinessPref() {
  try {
    localStorage.removeItem(LEGACY_BIZ_KEY);
  } catch {
    /* ignore */
  }
}

/**
 * 비즈니스 모드 활성 여부 — `~/.budu/settings.json` 의 `business_mode` 가 정본이다.
 * 구버전(≤1.5.2)의 WebView `localStorage("budu.businessMode")` 나 기존 금고·회사 신원이 있으면
 * 설정 파일로 자동 이관하며, 영속 저장이 확인된 뒤에만 레거시 키를 정리한다.
 */
export function useBusinessMode(
  settings: { business_mode?: boolean } | null,
  settingsBroken: boolean,
  hasVault: boolean,
  onPersisted: () => void,
): { on: boolean; loading: boolean; enable: () => Promise<void> } {
  const businessSetting = settings?.business_mode;
  const [migrated, setMigrated] = useState(false);
  const [hasLegacyData, setHasLegacyData] = useState(false);
  const inFlightRef = useRef(false);
  const legacyOn = businessSetting !== true && readLegacyBusinessPref();

  useEffect(() => {
    if (businessSetting === true || hasVault) return;
    let alive = true;
    Promise.all([
      invoke<boolean>("has_any_vault").catch(() => false),
      invoke<{ domain?: string }>("get_identity").then((v) => Boolean(v?.domain)).catch(() => false),
    ]).then(([vault, org]) => {
      if (alive && (vault || org)) setHasLegacyData(true);
    });
    return () => {
      alive = false;
    };
  }, [businessSetting, hasVault]);

  useEffect(() => {
    if (businessSetting === true) {
      clearLegacyBusinessPref();
      return;
    }
    if (!settings || businessSetting !== false || settingsBroken || inFlightRef.current) return;
    if (!hasVault && !hasLegacyData && !legacyOn) return;
    inFlightRef.current = true;
    void invoke("enable_business_mode")
      .then(() => {
        clearLegacyBusinessPref();
        setMigrated(true);
        onPersisted();
      })
      .catch(() => {
        /* 설정 파일 쓰기가 복구된 다음 재로드(settings 객체 갱신) 시 자동 재시도한다 */
      })
      .finally(() => {
        inFlightRef.current = false;
      });
  }, [settings, businessSetting, settingsBroken, hasVault, hasLegacyData, legacyOn, onPersisted]);

  const enable = useCallback(async () => {
    await invoke("enable_business_mode");
    clearLegacyBusinessPref();
    setMigrated(true);
    onPersisted();
  }, [onPersisted]);

  const on = Boolean(businessSetting) || migrated || hasVault || hasLegacyData || legacyOn;
  const loading = settings === null && !on;
  return { on, loading, enable };
}

/** 활성 체인·계정에 연결된 회사 금고 설정을 읽는다(홈 «금고 충전» 노출 판정용). */
export function useVaultConfig(chainId: number | undefined, address: string) {
  const [entry, setEntry] = useState<{ addr: string; cfg: VaultConfig | null }>({ addr: address, cfg: null });
  const reqSeq = useRef(0);
  const reloadVault = useCallback(() => {
    const seq = ++reqSeq.current;
    const targetAddr = address;
    if (!targetAddr) {
      setEntry({ addr: targetAddr, cfg: null });
      return;
    }
    invoke<VaultConfig | null>("get_vault_config", { expectedWallet: targetAddr })
      .then((cfg) => {
        if (reqSeq.current !== seq) return;
        const ok = cfg && (chainId === undefined || cfg.chain_id === chainId) ? cfg : null;
        setEntry({ addr: targetAddr, cfg: ok });
      })
      .catch(() => {
        if (reqSeq.current === seq) setEntry({ addr: targetAddr, cfg: null });
      });
  }, [chainId, address]);
  useEffect(() => {
    reloadVault();
  }, [reloadVault]);
  useSync(reloadVault);
  const scoped =
    entry.addr === address && entry.cfg && (chainId === undefined || entry.cfg.chain_id === chainId)
      ? entry.cfg
      : null;
  return { vaultConfig: scoped, reloadVault };
}
