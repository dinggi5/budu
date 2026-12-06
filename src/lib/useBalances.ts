// 잔액 — SOL·USDC 와 큰 창의 추가 토큰. 늦게 온 응답이 새 값을 덮지 않게 요청마다 세대 번호를 단다.
// 상태와 그 세대 번호(ref)·갱신 함수를 한곳에 둔다. 언제 부를지(효과)는 지갑 화면이 정한다.

import { useCallback, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Balances, CustomToken, TokenBalance } from "@/lib/types";
import { notifySync } from "@/lib/sync";
import { isWindow } from "@/lib/win";

export function useBalances(address: string) {
  const [balances, setBalances] = useState<Balances | null>(null);
  const [customTokens, setCustomTokens] = useState<CustomToken[]>([]);
  const [tokenBalances, setTokenBalances] = useState<Record<string, string>>({});
  const [balanceError, setBalanceError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  // 잔액 요청 세대 번호 — 늦게 도착한 옛 응답이 더 새 값을 덮지 않게.
  // 체인 전환 직후가 전형: 배경 30초 요청이 옛 체인에 나가 있는 사이 전환이 새 요청을
  // 쏘면, 옛 응답이 나중에 도착해 새 체인 화면에 옛 체인 잔액을 그린다. 수동·배경이
  // 같은 카운터를 쓰므로 마지막으로 시작한 요청만 화면에 닿는다.
  const balanceReq = useRef(0);
  // 수동 새로고침 진행 카운터(ref) — 배경 갱신이 수동 진행 중에 세대를 올리면 수동 쪽
  // finally 가 스피너를 못 끄고 영영 돈다. 배경은 수동이 하나라도 진행 중이면 쉰다.
  // (겹친 수동끼리는 세대 번호가 정리한다: 마지막 수동만 화면·스피너를 만진다.)
  const manualBusy = useRef(0);
  // 추가 토큰 목록·잔액은 큰 창에서만 별도 세대로 갱신한다 — SOL·USDC 잔액 표시를 지연시키지 않고,
  // 잔액 RPC 가 실패해도 저장해 둔 토큰 목록과 «추가됨» 표시는 그대로 유지한다.
  const tokenReq = useRef(0);
  const refreshTokens = useCallback(async () => {
    if (!isWindow) return;
    const req = ++tokenReq.current;
    try {
      const list = await invoke<CustomToken[]>("get_custom_tokens");
      if (tokenReq.current !== req) return;
      setCustomTokens(list);
      if (list.length === 0) {
        setTokenBalances({});
        return;
      }
      const tb = await invoke<TokenBalance[]>("get_token_balances", { addrHex: address });
      if (tokenReq.current !== req) return;
      const map: Record<string, string> = {};
      for (const item of tb) map[item.mint] = item.balance;
      setTokenBalances(map);
    } catch {
      /* 추가 토큰 잔액 조회 실패 — 저장된 customTokens 는 유지, 미조회 행은 "—" 표시 */
    }
  }, [address]);

  const refreshBalances = useCallback(async () => {
    const req = ++balanceReq.current;
    manualBusy.current += 1;
    setRefreshing(true);
    setBalanceError(null);
    void refreshTokens();
    try {
      const b = await invoke<Balances>("get_balances", { addrHex: address });
      if (balanceReq.current === req) setBalances(b);
    } catch (e) {
      if (balanceReq.current === req) setBalanceError(String(e));
    } finally {
      manualBusy.current -= 1;
      if (balanceReq.current === req) setRefreshing(false);
    }
  }, [address, refreshTokens]);

  // 입금 자동 반영의 배경 갱신 — 스피너·에러 없이 조용히. 실패하면 기존 값을
  // 유지한다(외부 입금 감지가 목적이라, 일시적 RPC 오류로 멀쩡한 화면을 더럽힐 이유가 없다).
  // in-flight 가드: 느린 RPC 에서 30초 주기가 요청을 겹겹이 쌓지 않게 —
  // 진행 중이면 이번 차례는 그냥 쉰다. 응답 순서 꼬임은 위의 세대 번호가 막는다.
  const silentBusy = useRef(false);
  const refreshBalancesSilent = useCallback(async () => {
    if (silentBusy.current || manualBusy.current > 0) return;
    silentBusy.current = true;
    const req = ++balanceReq.current;
    void refreshTokens();
    try {
      const b = await invoke<Balances>("get_balances", { addrHex: address });
      if (balanceReq.current === req) {
        setBalances(b);
        setBalanceError(null);
      }
    } catch {
      /* 다음 주기에 다시 */
    } finally {
      silentBusy.current = false;
    }
  }, [address, refreshTokens]);

  const removeCustomToken = useCallback(
    async (mint: string) => {
      try {
        // 진행 중이던 이전 토큰 조회를 무효화해 제거한 토큰이 늦은 응답으로 되살아나지 않게.
        const next = await invoke<CustomToken[]>("remove_custom_token", { mint });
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
    [],
  );

  return {
    balances,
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
