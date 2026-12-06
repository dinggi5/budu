import { useEffect, useRef } from "react";
import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Balances, CustomToken, HistoryEntry, Settings } from "@/lib/types";
import { useSync } from "@/lib/sync";

export function useWalletSync({
  address,
  settings,
  sendBusyRef,
  setModeBalance,
  setBalances,
  setCustomTokens,
  setTokenBalances,
  setBalanceError,
  setHistory,
  setLocked,
  refreshBalances,
  refreshBalancesSilent,
  loadLimits,
  loadHistory,
}: {
  address: string;
  settings: Settings | null;
  sendBusyRef: MutableRefObject<boolean>;
  setModeBalance: () => void;
  setBalances: Dispatch<SetStateAction<Balances | null>>;
  setCustomTokens: Dispatch<SetStateAction<CustomToken[]>>;
  setTokenBalances: Dispatch<SetStateAction<Record<string, string>>>;
  setBalanceError: Dispatch<SetStateAction<string | null>>;
  setHistory: Dispatch<SetStateAction<HistoryEntry[] | null>>;
  setLocked: Dispatch<SetStateAction<boolean>>;
  refreshBalances: () => Promise<void>;
  refreshBalancesSilent: () => Promise<void>;
  loadLimits: () => void;
  loadHistory: () => void;
}) {
  useEffect(() => {
    void refreshBalances();
    loadLimits();
    invoke<boolean>("is_locked").then(setLocked).catch(() => {});
  }, [refreshBalances, loadLimits, setLocked]);

  // 계정을 바꾸면 옛 계정의 잔액을 새 이름 아래 1초라도 보여주지 않는다 —
  // 새 조회가 올 때까지 「—」. 첫 마운트엔 어차피 null 이라 무해하다. 받기/보내기 카드도
  // 옛 계정 기준이었으니 잔액 카드로 돌아온다. 내역도 같다: 계정별
  // 파일이라 옛 계정 것을 비우고 재로드를 기다린다 — 안 비우면 IPC 가 실패할 때 영영 남는다.
  useEffect(() => {
    setBalances(null);
    setTokenBalances({});
    setBalanceError(null);
    setHistory(null);
    // 수동 송금이 진행 중일 때는 시트를 강제로 닫아 결과를 잃지 않게 한다.
    if (!sendBusyRef.current) setModeBalance();
  }, [address, sendBusyRef, setModeBalance, setBalances, setTokenBalances, setBalanceError, setHistory]);

  // 체인이 바뀌면(설정에서 테스트넷↔메인넷 전환) 잔액·내역은 체인별로 다르므로 다시 불러온다.
  // (사용액 spend 는 loadLimits 가 설정 저장 후 onClose 에서 갱신한다.)
  // 계정이 바뀌어도 같다 — 내역은 계정별 파일이다. refreshBalances 가 주소를 물고
  // 있어 주소가 바뀌면 이 효과도 다시 돈다.
  // RPC 주소도 같다 — 다른 창에서 RPC 만 다른 체인 것으로 바꾸면, 배경 갱신은 오류를 삼키고 옛 잔액을
  // 그대로 보였다. 체인·RPC 가 바뀌면 옛 잔액을 먼저 지우고(새 조회가 멈춰도 남의 체인 값을 안 보이게) 오류가 보이는 쪽으로 다시 읽는다.
  const chainId = settings?.chain_id;
  const rpcUrl = settings?.rpc_url;
  const balanceSource = useRef<string | null>(null);
  useEffect(() => {
    if (chainId === undefined) return;
    const source = `${chainId}|${rpcUrl ?? ""}`;
    if (balanceSource.current !== null && balanceSource.current !== source) {
      setBalances(null);
      setCustomTokens([]);
      setTokenBalances({});
    }
    balanceSource.current = source;
    void refreshBalances();
    loadHistory();
  }, [chainId, rpcUrl, refreshBalances, loadHistory, setBalances, setCustomTokens, setTokenBalances]);

  // 입금 자동 반영: 잔액이 시작·체인 전환·결제 직후·수동 ↻에서만 갱신돼서 외부
  // 입금은 재시작해야 보이던 문제(실사용 발견). 창이 보일 때만 30초 폴링 + 창이 다시
  // 보이거나 포커스가 돌아오면 즉시 1회. 팝오버가 숨으면 WKWebView 가 document.hidden 을
  // 켜므로 숨은 동안은 RPC 를 안 부른다.
  useEffect(() => {
    let last = 0;
    const tick = () => {
      if (document.hidden) return;
      last = Date.now();
      void refreshBalancesSilent();
    };
    const h = setInterval(tick, 30_000);
    // 복귀 1회.
    const onReturn = () => {
      if (document.hidden) return;
      // 설정을 다시 읽는다: 이 화면은 창이 숨어도 마운트된 채라, 사용자가
      // 배너대로 settings.json 을 고쳐도 다음 결제·설정 닫기·재시작 전엔 배너와 체인 라벨이
      // 옛 값에 머문다. 창이 돌아올 때 재확인하면 그 사이가 사라진다(파일 읽기 셋뿐). 아래
      // 잔액 스로틀 **앞**에 둔다: 30초 틱 직후 5초 안에 돌아오면 잔액은
      // 건너뛰어도 되지만 설정은 RPC 가 아니라 건너뛸 이유가 없다.
      loadLimits();
      // 잔액은 직전 갱신과 겹치지 않게 5초 스로틀(RPC).
      if (Date.now() - last < 5_000) return;
      last = Date.now();
      void refreshBalancesSilent();
    };
    document.addEventListener("visibilitychange", onReturn);
    window.addEventListener("focus", onReturn);
    return () => {
      clearInterval(h);
      document.removeEventListener("visibilitychange", onReturn);
      window.removeEventListener("focus", onReturn);
    };
  }, [refreshBalancesSilent, loadLimits]);

  // 다른 창이 상태를 바꿨거나 이 창이 앞으로 돌아왔다 — 한도·설정·잠금·내역을 다시 읽는다.
  // 잔액은 위의 30초·복귀 갱신이 맡는다(RPC 라 여기서 또 부르면 복귀마다 두 번 나간다). 다만 알림은
  // 송금·승인 직후에도 오므로 그때 잔액이 늦지 않게 조용한 갱신을 한 번 — in-flight 가드가 겹침을 막는다.
  useSync(() => {
    loadLimits();
    loadHistory();
    invoke<boolean>("is_locked").then(setLocked).catch(() => {});
    void refreshBalancesSilent();
  });
}
