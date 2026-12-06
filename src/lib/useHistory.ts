// 결제 내역 — 한 번에 HISTORY_PAGE 줄씩 읽고 「더 보기」 로 늘린다. 체인·계정이 바뀌면 이전 세대 응답을 즉시 무효화한다.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { HistoryEntry } from "@/lib/types";

/** 내역 화면이 한 번에 읽는 줄 수. */
export const HISTORY_PAGE = 200;

export function useHistory(chainId?: number, address?: string) {
  const [history, setHistory] = useState<HistoryEntry[] | null>(null);
  const [historyChainId, setHistoryChainId] = useState<number | undefined>(chainId);
  const [historyLimit, setHistoryLimit] = useState(HISTORY_PAGE);
  const historyLimitRef = useRef(HISTORY_PAGE);
  const [historyMore, setHistoryMore] = useState(false);

  const historySeq = useRef(0);
  const historyShown = useRef(0);
  const scopeRef = useRef(`${chainId ?? ""}|${(address ?? "").trim()}`);

  useEffect(() => {
    const nextScope = `${chainId ?? ""}|${(address ?? "").trim()}`;
    if (scopeRef.current !== nextScope) {
      scopeRef.current = nextScope;
      historySeq.current += 1;
      historyShown.current = historySeq.current;
      historyLimitRef.current = HISTORY_PAGE;
      setHistoryLimit(HISTORY_PAGE);
      setHistory(null);
      setHistoryMore(false);
      setHistoryChainId(chainId);
    }
  }, [chainId, address]);

  const loadHistory = useCallback(() => {
    const seq = ++historySeq.current;
    const myScope = scopeRef.current;
    const myChain = chainId;
    const limit = historyLimitRef.current;
    invoke<HistoryEntry[]>("get_history", { limit: limit + 1 })
      .then((list) => {
        if (scopeRef.current === myScope && seq > historyShown.current) {
          historyShown.current = seq;
          setHistoryMore(list.length > limit);
          setHistory(list.slice(0, limit));
          setHistoryChainId(myChain);
        }
      })
      .catch(() => {});
  }, [chainId]);

  const setHistoryPage = useCallback(
    (limit: number) => {
      historyLimitRef.current = limit;
      setHistoryLimit(limit);
      loadHistory();
    },
    [loadHistory],
  );

  return { history, historyChainId, setHistory, historyLimit, historyMore, loadHistory, setHistoryPage };
}
