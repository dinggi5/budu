// 잔액 — SOL·USDC 와 큰 창의 추가 토큰. 늦게 온 응답이 새 값을 덮지 않게 요청마다 세대 번호와 (체인·주소) 범위를 대조한다.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Balances, CustomToken, TokenBalance } from "@/lib/types";
import { notifySync } from "@/lib/sync";
import { isWindow } from "@/lib/win";

export type BalanceScope = { address: string; chainId: number; stale: boolean };

export function useBalances(address: string, chainId?: number) {
  const [balances, setBalances] = useState<Balances | null>(null);
  const [balanceScope, setBalanceScope] = useState<BalanceScope | null>(null);
  const [customTokens, setCustomTokens] = useState<CustomToken[]>([]);
  const [tokenBalances, setTokenBalances] = useState<Record<string, string>>({});
  const [balanceError, setBalanceError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const balanceReq = useRef(0);
  const manualBusy = useRef(0);
  const tokenReq = useRef(0);
  const silentBusy = useRef(false);
  const scopeRef = useRef(`${chainId ?? ""}|${address.trim()}`);

  useEffect(() => {
    const nextScope = `${chainId ?? ""}|${address.trim()}`;
    if (scopeRef.current !== nextScope) {
      scopeRef.current = nextScope;
      balanceReq.current += 1;
      tokenReq.current += 1;
      setBalanceScope(null);
    }
  }, [address, chainId]);

  const refreshTokens = useCallback(async () => {
    if (!isWindow) return;
    const req = ++tokenReq.current;
    const myScope = scopeRef.current;
    try {
      const list = await invoke<CustomToken[]>("get_custom_tokens");
      if (tokenReq.current !== req || scopeRef.current !== myScope) return;
      setCustomTokens(list);
      if (list.length === 0) {
        setTokenBalances({});
        return;
      }
      const tb = await invoke<TokenBalance[]>("get_token_balances", { addrHex: address });
      if (tokenReq.current !== req || scopeRef.current !== myScope) return;
      const map: Record<string, string> = {};
      for (const item of tb) map[item.mint] = item.balance;
      setTokenBalances(map);
    } catch {
      /* 추가 토큰 잔액 조회 실패 — 저장된 customTokens 는 유지, 미조회 행은 "—" 표시 */
    }
  }, [address]);

  const matchesBalanceResponse = (b: Balances, targetAddr: string, targetChainId?: number): boolean => {
    if (b.address && b.address.trim() !== targetAddr.trim()) return false;
    if (b.network && targetChainId !== undefined) {
      const n = b.network.trim().toLowerCase();
      if (targetChainId === 101 && !n.includes("mainnet")) return false;
      if (targetChainId === 103 && !n.includes("devnet")) return false;
    }
    return true;
  };

  const refreshBalances = useCallback(async () => {
    const myScope = `${chainId ?? ""}|${address.trim()}`;
    if (myScope !== scopeRef.current) return;
    const req = ++balanceReq.current;
    const myChain = chainId;
    manualBusy.current += 1;
    setRefreshing(true);
    setBalanceError(null);
    void refreshTokens();
    try {
      const b = await invoke<Balances>("get_balances", { addrHex: address });
      if (balanceReq.current === req && scopeRef.current === myScope && matchesBalanceResponse(b, address, myChain)) {
        setBalances(b);
        setBalanceScope(myChain !== undefined ? { address: address.trim(), chainId: myChain, stale: false } : null);
      }
    } catch (e) {
      if (balanceReq.current === req && scopeRef.current === myScope) {
        setBalanceError(String(e));
        setBalanceScope((prev) => (prev ? { ...prev, stale: true } : prev));
      }
    } finally {
      manualBusy.current -= 1;
      if (balanceReq.current === req) setRefreshing(false);
    }
  }, [address, chainId, refreshTokens]);

  const refreshBalancesSilent = useCallback(async () => {
    const myScope = `${chainId ?? ""}|${address.trim()}`;
    if (myScope !== scopeRef.current) return;
    if (silentBusy.current || manualBusy.current > 0) return;
    silentBusy.current = true;
    const req = ++balanceReq.current;
    const myChain = chainId;
    void refreshTokens();
    try {
      const b = await invoke<Balances>("get_balances", { addrHex: address });
      if (balanceReq.current === req && scopeRef.current === myScope && matchesBalanceResponse(b, address, myChain)) {
        setBalances(b);
        setBalanceScope(myChain !== undefined ? { address: address.trim(), chainId: myChain, stale: false } : null);
        setBalanceError(null);
      }
    } catch {
      if (balanceReq.current === req && scopeRef.current === myScope) {
        setBalanceScope((prev) => (prev ? { ...prev, stale: true } : prev));
      }
    } finally {
      silentBusy.current = false;
    }
  }, [address, chainId, refreshTokens]);

  const removeCustomToken = useCallback(
    async (mint: string, expectedChainId?: number) => {
      const myScope = scopeRef.current;
      try {
        const next = await invoke<CustomToken[]>("remove_custom_token", { mint, expectedChainId });
        if (scopeRef.current !== myScope) {
          // 삭제 도중 체인·계정이 바뀌었으면 옛 체인 목록을 덮지 않고 새 체인을 다시 읽는다.
          void refreshTokens();
          return;
        }
        tokenReq.current += 1;
        setCustomTokens(next);
        setTokenBalances((prev) => {
          const copy = { ...prev };
          delete copy[mint];
          return copy;
        });
        notifySync();
      } catch {
        /* 제거 실패는 무시 */
      }
    },
    [refreshTokens],
  );

  return {
    balances,
    balanceScope,
    setBalances,
    customTokens,
    setCustomTokens,
    tokenBalances,
    setTokenBalances,
    balanceError,
    setBalanceError,
    refreshing,
    refreshTokens,
    refreshBalances,
    refreshBalancesSilent,
    removeCustomToken,
  };
}
