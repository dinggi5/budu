// 오늘의 사용량과 절약 — 결제 내역(돈이 나간 것)과 사이드카의 절약 기록(캐시가 대신 답해 안 낸 것)을 같이 센다.
// 절약 기록은 src-tauri/src/savings.rs → budu-shared/policy.rs `SavingEntry`. 돈이 안 나간 기록이라 한도·예산과 상관없다.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useChain } from "./chain";
import { units } from "./ledger";
import { useSync } from "./sync";
import type { HistoryEntry } from "./types";

type SavingEntry = { ts: number; url: string; amount: string; pay_to?: string; job?: string; agent?: string };

/** 이 컴퓨터 시계의 오늘 0시(유닉스 초). */
export function todayStart(now = new Date()): number {
  const d = new Date(now);
  d.setHours(0, 0, 0, 0);
  return Math.floor(d.getTime() / 1000);
}

/** 돈이 나갔거나 나갔을 수 있는 결제 — 구형 `sent` 포함(`history::counts_as_paid` 와 동일). */
const PAID = new Set(["sent", "signed", "settled", "settle_failed", "unknown"]);

export function paidToday(entries: HistoryEntry[] | null, since: number): number {
  return (entries ?? []).filter((e) => e.ts >= since && PAID.has(e.status)).length;
}

export function sumSaved(list: SavingEntry[]): bigint {
  return list.reduce((s, e) => s + (units(e.amount) ?? 0n), 0n);
}

/** 오늘 캐시가 막은 중복 결제 — 몇 건, 얼마. 체인이 바뀌면 이전 응답을 버리고, 로딩/오류를 0건과 구분한다. */
export function useSavingsToday(): { count: number; saved: bigint; loaded: boolean; error: boolean } {
  const chain = useChain();
  const [list, setList] = useState<SavingEntry[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState(false);
  const seq = useRef(0);

  const reload = useCallback(() => {
    const req = ++seq.current;
    invoke<SavingEntry[]>("get_savings", { since: todayStart() })
      .then((rows) => {
        if (seq.current !== req) return;
        setList(rows);
        setLoaded(true);
        setError(false);
      })
      .catch(() => {
        if (seq.current !== req) return;
        setError(true);
      });
  }, []);

  useEffect(() => {
    seq.current += 1;
    setList([]);
    setLoaded(false);
    setError(false);
    reload();
    const id = window.setInterval(() => {
      if (!document.hidden) reload();
    }, 5000);
    return () => window.clearInterval(id);
  }, [chain.id, reload]);

  useSync(reload);
  return { count: list.length, saved: sumSaved(list), loaded, error };
}
