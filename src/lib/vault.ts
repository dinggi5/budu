// Squads v4 비즈니스 금고 프론트 타입 · 포맷 헬퍼.

import { useCallback, useEffect, useState } from "react";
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

/** 활성 체인에 연결된 회사 금고 설정을 읽는다(홈 «금고 충전» 노출 판정용). */
export function useVaultConfig(chainId: number | undefined, address: string) {
  const [vaultConfig, setVaultConfig] = useState<VaultConfig | null>(null);
  const reloadVault = useCallback(() => {
    invoke<VaultConfig | null>("get_vault_config")
      .then((cfg) => setVaultConfig(cfg && (chainId === undefined || cfg.chain_id === chainId) ? cfg : null))
      .catch(() => setVaultConfig(null));
  }, [chainId]);
  useEffect(() => {
    reloadVault();
  }, [reloadVault, address]);
  useSync(reloadVault);
  return { vaultConfig, reloadVault };
}
