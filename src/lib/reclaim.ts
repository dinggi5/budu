// 빈 토큰 계정 — 잔액이 0 이라 닫으면 SOL 예치금을 돌려받을 수 있는 계정 목록(백엔드 `reclaim/mod.rs`).

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type EmptyAccount = {
  account: string;
  mint: string;
  program: string;
  /** 닫으면 돌아오는 SOL 예치금(lamports). */
  lamports: number;
};

export type EmptyAccounts = {
  accounts: EmptyAccount[];
  fee_lamports: number;
  max_per_tx: number;
};

/** 조회한 목록과 그 목록이 속한 네트워크·계정 — 다른 네트워크·계정 화면에 섞여 보이지 않게 함께 들고 다닌다. */
export type EmptyAccountsScope = EmptyAccounts & { chainId: number; address: string };

/**
 * 닫을 수 있는 빈 토큰 계정을 조회한다. `enabled` 일 때만 묻고, 네트워크·계정이 바뀌면 앞 결과를 바로 버린다.
 * 같은 네트워크·계정에서 다시 읽을 땐 새 결과가 올 때까지 앞 결과를 둔다 — 안내 줄이 깜빡이며 포커스를 잃지 않게.
 * 못 읽으면 조용히 비운다 — 닫기 안내는 있을 때만 보이는 부가 기능이라 홈에 오류를 띄우지 않는다.
 */
export function useEmptyTokenAccounts(
  address: string,
  chainId: number,
  enabled: boolean,
): [EmptyAccountsScope | null, () => void] {
  const [found, setFound] = useState<EmptyAccountsScope | null>(null);
  const [tick, setTick] = useState(0);

  const scopeRef = useRef("");

  useEffect(() => {
    const scope = `${chainId}|${address}|${enabled}`;
    if (scopeRef.current !== scope) {
      scopeRef.current = scope;
      setFound(null);
    }
    if (!enabled || !address) return;
    let live = true;
    invoke<EmptyAccounts>("list_empty_token_accounts", { addr: address })
      .then((r) => {
        if (live) setFound({ ...r, chainId, address });
      })
      .catch(() => {
        if (live) setFound(null);
      });
    return () => {
      live = false;
    };
  }, [address, chainId, enabled, tick]);

  const reload = useCallback(() => setTick((n) => n + 1), []);
  return [found, reload];
}
