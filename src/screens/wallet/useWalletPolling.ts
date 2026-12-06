import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AgentStatus, JobView, PaymentRequest, SessionStatus } from "@/lib/types";
import { t } from "@/lib/i18n";
import { isApprover } from "@/lib/win";
import { notifySync } from "@/lib/sync";

// 같은 id 라도 내용이 바뀌었으면 새 요청으로 본다 — 요청 파일은 아무나 쓸 수 있어 창이 옛 내용을 보이면 안 된다
// (승인 때 백엔드가 창이 보낸 요청과 파일을 다시 대조한다).
const sameRequest = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function useWalletPolling({
  refreshBalances,
  loadLimits,
  loadHistory,
}: {
  refreshBalances: () => Promise<void>;
  loadLimits: () => void;
  loadHistory: () => void;
}) {
  const [locked, setLocked] = useState(false);
  const [lockError, setLockError] = useState<string | null>(null);
  // AI 에이전트(MCP)가 보낸 결제 승인 요청. 1초마다 폴링한다.
  const [pending, setPending] = useState<PaymentRequest | null>(null);
  // AI(MCP 클라이언트)가 지금 이 지갑에 연결돼 있는지 — 메인 화면 배지용.
  const [agent, setAgent] = useState<AgentStatus>({ connected: false, client: "" });
  // 자율 결제 세션 상태(메모리의 잠금 해제 키). 잠금 해제 시 한도 이하는 비번 없이 자동 승인.
  const [session, setSession] = useState<SessionStatus>({ unlocked: false, remaining_secs: 0, auto_limit: "0" });
  // 사람이 연 작업 예산 — 1초 폴링.
  const [jobView, setJobView] = useState<JobView | null>(null);
  const [endedJob, setEndedJob] = useState<JobView | null>(null);
  const jobSeq = useRef(0);
  // 결제 요청별 자율 승인 1회 시도 가드(중복 시도·진행 중 모달 깜빡임 방지).
  const autoTried = useRef<Set<string>>(new Set());
  const autoBusy = useRef<string | null>(null);

  // 긴급 잠금 토글 — 실패를 삼키지 않고 실제 상태를 다시 읽고 사용자에게 알린다.
  const toggleLock = useCallback(async () => {
    const next = !locked;
    setLockError(null);
    try {
      await invoke("set_locked", { locked: next });
      setLocked(next);
      notifySync();
    } catch (e) {
      setLockError(t(`긴급 잠금 상태를 바꾸지 못했습니다: ${String(e)}`, `Couldn't change emergency lock: ${String(e)}`));
      invoke<boolean>("is_locked").then(setLocked).catch(() => {});
    }
  }, [locked]);

  // 1초 폴링: ① AI 연결 상태 ② 세션 상태 ③ 결제 요청(=앱 생존 하트비트 갱신, 자율 승인 우선 시도).
  // 새 결제 요청 1건당 자율 승인을 먼저 시도 → 자율 불가면(NEEDS_PASSWORD·차단) 사람 승인 모달.
  // 같은 id면 객체를 유지(입력 안 끊기게).
  useEffect(() => {
    let active = true;
    const tick = async () => {
      invoke<AgentStatus>("get_agent_status")
        .then((s) => {
          if (active) setAgent((prev) => (prev.connected === s.connected && prev.client === s.client ? prev : s));
        })
        .catch(() => {});
      invoke<SessionStatus>("session_status")
        .then((s) => {
          if (active)
            setSession((prev) =>
              prev.unlocked === s.unlocked &&
              prev.remaining_secs === s.remaining_secs &&
              prev.auto_limit === s.auto_limit
                ? prev
                : s,
            );
        })
        .catch(() => {});
      const seq = jobSeq.current;
      invoke<JobView | null>("job_status")
        .then((v) => {
          // 끝내기·다시 열기를 누르기 전에 나간 조회는 버린다 — 끝낸 예산이 1초 다시 보이지 않게.
          if (active && seq === jobSeq.current && v) setEndedJob(null);
          if (active && seq === jobSeq.current)
            setJobView((prev) =>
              prev && v && prev.job === v.job && prev.spent === v.spent && prev.budget === v.budget &&
              prev.chain_id === v.chain_id && prev.from === v.from && prev.agent_key === v.agent_key &&
              prev.seller_addrs.join() === v.seller_addrs.join()
                ? prev
                : v,
            );
        })
        .catch(() => {});
      // 체인 확인이 내역을 바꿨으면(정산 확인·만료·한도 환불) 내역·한도·잔액을 다시 읽는다.
      // 두 표식은 **가져가면 사라진다** — 두 창이 같이 묻다 한쪽이 가져가면 다른 창은 모른다. 그래서 가져간 창이
      // 모든 창(자기 포함)에 알리고, 다시 읽기는 useSync 가 한다. 이 창이 막 언마운트됐어도 알림은 보낸다.
      invoke<boolean>("take_chain_updates")
        .then((changed) => {
          if (!changed) return;
          notifySync();
          // useSync 의 잔액 읽기는 조용한 쪽이라 이미 도는 조회가 있으면 건너뛴다 — 정산 뒤 잔액은 여기서 확실히.
          if (active) void refreshBalances();
        })
        .catch(() => {});
      // x402 정산 결과(MCP가 기록)를 내역에 반영.
      invoke<number>("apply_x402_settlements")
        .then((n) => {
          if (n <= 0) return;
          notifySync();
          if (active) void refreshBalances();
        })
        .catch(() => {});

      let r: PaymentRequest | null = null;
      try {
        r = await invoke<PaymentRequest | null>("get_pending_request");
      } catch {
        return;
      }
      if (!active) return;
      if (!r) {
        if (autoBusy.current === null) setPending(null);
        return;
      }
      // 팝오버는 승인하지 않는다 — 자율 승인도 모달도 큰 창 몫이다. 「승인하러 가기」 띠만.
      if (!isApprover) {
        const req = r;
        setPending((prev) => (prev?.id === req.id && sameRequest(prev, req) ? prev : req));
        return;
      }
      // 자율 승인 처리 중인 요청이면 모달을 띄우지 않고 기다린다.
      if (autoBusy.current === r.id) return;
      // 이미 자율 시도를 해본 요청이면 곧장 모달(같은 id면 객체 유지).
      if (autoTried.current.has(r.id)) {
        const req = r;
        setPending((prev) => (prev?.id === req.id && sameRequest(prev, req) ? prev : req));
        return;
      }
      // 처음 보는 요청 → 자율 승인 1회 시도.
      autoTried.current.add(r.id);
      if (autoTried.current.size > 200) {
        const oldest = autoTried.current.values().next().value;
        if (oldest !== undefined) autoTried.current.delete(oldest);
      }
      autoBusy.current = r.id;
      const req = r;
      try {
        await invoke("auto_approve_payment", { id: req.id });
        // 자율 승인 성공 → 모달 없이 조용히 처리. 잔액/내역 갱신.
        if (active) {
          setPending(null);
          void refreshBalances();
          loadLimits();
          loadHistory();
          notifySync();
        }
      } catch (e) {
        // 위임장 밖 — 백엔드가 기록·알림하고 요청을 끝냈다. 창을 띄우지 않는다.
        if (/^\[(AI 예산 밖|Outside mandate)\]/.test(String(e))) {
          if (active) {
            setPending(null);
            loadHistory();
          }
          return;
        }
        if (active) setPending(req);
      } finally {
        if (autoBusy.current === req.id) autoBusy.current = null;
      }
    };
    void tick();
    const h = setInterval(() => void tick(), 1000);
    return () => {
      active = false;
      clearInterval(h);
    };
  }, [refreshBalances, loadLimits, loadHistory]);

  // 사람 승인이 필요한 동안 창을 전면 고정 (가려진 채 5분 타임아웃을 놓친 실사례 방지).
  // macOS 14+는 포커스 뺏기를 무시해서 항상-위 고정 방식 — 승인이 끝나면(cleanup) 해제.
  const pendingId = pending?.id;
  useEffect(() => {
    if (!pendingId || !isApprover) return;
    // 순서가 뒤집혀도(둘 다 비동기) 백엔드가 대기 요청 유무를 직접 보고 판단하므로 안전하다.
    invoke("raise_main_window").catch(() => {});
    return () => {
      invoke("release_main_window").catch(() => {});
    };
  }, [pendingId]);

  // 세션 잠금 해제 — 잠금 해제가 성공한 뒤 상태 재조회만 실패해도 해제 실패로 오인하지 않는다.
  const unlockSession = useCallback(async (password: string) => {
    setLockError(null);
    await invoke("unlock_session", { password });
    try {
      const s = await invoke<SessionStatus>("session_status");
      setSession(s);
    } catch {
      setSession((prev) => ({ ...prev, unlocked: true }));
    }
    notifySync();
  }, []);

  // 세션 수동 잠금 — 실패 시 잠겼다고 거짓 표시하지 않고 실제 상태를 재조회하고 오류를 알린다.
  const lockSession = useCallback(async () => {
    setLockError(null);
    try {
      await invoke("lock_session");
      setSession((prev) => ({ ...prev, unlocked: false, remaining_secs: 0 }));
      notifySync();
    } catch (e) {
      setLockError(t(`세션 잠금에 실패했습니다: ${String(e)}`, `Couldn't lock the session: ${String(e)}`));
      invoke<SessionStatus>("session_status").then(setSession).catch(() => {});
    }
  }, []);

  const endJob = () => {
    const prev = jobView;
    const seq = ++jobSeq.current;
    invoke("end_job")
      .then(() => {
        if (seq !== jobSeq.current) return;
        setEndedJob(prev);
        setJobView(null);
        notifySync();
      })
      .catch(() => {
        invoke<JobView | null>("job_status")
          .then((v) => {
            if (seq === jobSeq.current) setJobView(v ?? null);
          })
          .catch(() => {});
      });
  };

  const resumeJob = () => {
    const seq = ++jobSeq.current;
    invoke<boolean>("resume_job")
      .then(() => invoke<JobView | null>("job_status"))
      .then((v) => {
        if (seq !== jobSeq.current) return;
        setEndedJob(null);
        setJobView(v ?? null);
        notifySync();
      })
      .catch(() => {});
  };

  // «다시 열기» 를 보이는 동안 1초마다 백엔드에 묻는다 — 되돌릴 시간·시간 상한이 지났거나 잠금(긴급·세션·자리비움)이
  // 끝낸 예산을 버렸으면 버튼도 거둔다. 묻는 쪽(can_resume_job)이 시간이 지난 키를 치운다.
  useEffect(() => {
    if (!endedJob) return;
    let live = true;
    const check = () =>
      invoke<boolean>("can_resume_job")
        .then((ok) => {
          if (live && !ok) setEndedJob(null);
        })
        .catch(() => {});
    void check();
    const h = setInterval(check, 1000);
    return () => {
      live = false;
      clearInterval(h);
    };
  }, [endedJob]);

  return {
    locked,
    setLocked,
    lockError,
    pending,
    setPending,
    agent,
    session,
    jobView,
    endedJob,
    toggleLock,
    unlockSession,
    lockSession,
    endJob,
    resumeJob,
  };
}
