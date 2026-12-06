// 결제 내역 — 한 번에 HISTORY_PAGE 줄씩 읽고 「더 보기」 로 늘린다. 늦게 온 옛 응답은 세대 번호로 버린다.
// 상태와 세대 번호(ref)·읽기 함수를 한곳에 둔다. 언제 읽을지(효과)는 지갑 화면이 정한다.

import { useCallback, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { HistoryEntry } from "@/lib/types";

/** 내역 화면이 한 번에 읽는 줄 수. */
export const HISTORY_PAGE = 200;

export function useHistory() {
  const [history, setHistory] = useState<HistoryEntry[] | null>(null);
  // 내역은 한 번에 HISTORY_PAGE 줄씩 — 「더 보기」가 늘린다(200건을 넘친 기록도 보관 파일에 남는다).
  // 여러 곳이 부르는 loadHistory 가 늘 지금 줄 수로 읽게 ref 로 들고, 버튼 표시는 state 로 다시 그린다.
  const [historyLimit, setHistoryLimit] = useState(HISTORY_PAGE);
  const historyLimitRef = useRef(HISTORY_PAGE);
  const [historyMore, setHistoryMore] = useState(false);
  // 요청마다 세대 번호 — 늦게 온 옛 응답(200줄)이 새 응답(400줄)을 덮어 「더 보기」가 사라지지 않게.
  // 「마지막으로 **반영한** 세대보다 새것」이면 받는다 — 「가장 최근 요청의 응답만」이면
  // 그 최근 요청이 실패할 때 앞선 정상 응답까지 버려졌다.
  const historySeq = useRef(0);
  const historyShown = useRef(0);
  const loadHistory = useCallback(() => {
    const seq = ++historySeq.current;
    const limit = historyLimitRef.current;
    // 한 줄 더 달라고 해서 «더 있다» 를 판정한다 — 기록이 딱 limit 개일 때 «최근 N건 기준» 이 거짓으로 뜨지 않게.
    invoke<HistoryEntry[]>("get_history", { limit: limit + 1 })
      .then((list) => {
        if (seq > historyShown.current) {
          historyShown.current = seq;
          setHistoryMore(list.length > limit);
          setHistory(list.slice(0, limit));
        }
      })
      .catch(() => {});
  }, []);
  const setHistoryPage = useCallback(
    (limit: number) => {
      historyLimitRef.current = limit;
      setHistoryLimit(limit);
      loadHistory();
    },
    [loadHistory],
  );

  return { history, setHistory, historyLimit, historyMore, loadHistory, setHistoryPage };
}
