import { useEffect, useState } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { secsLeft } from "@/lib/format";
import type { JobView, LimitRoom, PaymentRequest, PaymentRisk, RequestAgentView, SimilarCheck, SimPreview } from "@/lib/types";

/// 십진 문자열을 토큰 decimals 기준 base unit(BigInt)으로. Rust `parse_amount` 와 같은 규칙(선택적 `+`, `.5` 허용, 자릿수 초과 거부).
export function toBaseUnits(decimal: string, decimals: number): bigint | null {
  const trimmed = decimal.trim();
  const body = trimmed.startsWith("+") ? trimmed.slice(1) : trimmed;
  const m = /^(\d*)(?:\.(\d*))?$/.exec(body);
  if (!m || (m[1] === "" && !m[2])) return null;
  const whole = m[1] || "0";
  const frac = (m[2] ?? "").replace(/0+$/, "");
  if (frac.length > decimals) return null;
  const fracPadded = (frac + "0".repeat(decimals)).slice(0, decimals);
  try {
    return BigInt(whole + fracPadded);
  } catch {
    return null;
  }
}

export function agentName(id: string): string {
  return id === "antigravity" ? "Antigravity" : id === "claude-code" ? "Claude Code" : id === "codex" ? "Codex" : id;
}

export function useApprovalData(request: PaymentRequest, busyRef: MutableRefObject<boolean>) {
  const [remaining, setRemaining] = useState(() => secsLeft(request.created));
  // 받는 주소가 이전에 비번으로 승인된 적 있는지 (null = 조회 중).
  const [trusted, setTrusted] = useState<boolean | null>(null);
  // 설정 보호 — 앱 밖에서 설정이 바뀌어 자율 결제가 멈춘 상태면 이 창이 왜 떴는지 한 줄로 알린다.
  const [sealHeld, setSealHeld] = useState(false);
  const [sealChecked, setSealChecked] = useState(false);
  const [sealFailed, setSealFailed] = useState(false);
  // 한도 상황 — «건당 한도 · 오늘 남은 한도 → 결제 뒤». 한도를 넘는 요청은 백엔드가 창 전에 돌려보내므로
  // 여기서 오류가 나는 건 창이 뜬 뒤 다른 결제로 한도가 줄었거나 장부를 못 읽은 경우뿐이다(서명 단계가 어차피 막는다).
  const [room, setRoom] = useState<LimitRoom | null>(null);
  const [roomError, setRoomError] = useState<string | null>(null);
  // 누가 요청했나 — 에이전트 키 서명으로 가른다(AI 이름은 키가 증명한 것만 보인다).
  const [who, setWho] = useState<RequestAgentView | null>(null);
  const [whoLoaded, setWhoLoaded] = useState(false);
  const [whoFailed, setWhoFailed] = useState(false);
  // 같은 곳으로 같은 금액이 방금(10분 안) 나갔는가 — 자율 결제가 이 창으로 넘어온 흔한 이유이고,
  // AI가 응답을 놓치고 다시 요청한 중복 결제를 사람이 알아보는 유일한 자리다. 몇 초 전인지, 없으면 null.
  const [repeatSecs, setRepeatSecs] = useState<number | null>(null);
  const [repeatLoaded, setRepeatLoaded] = useState(false);
  const [repeatFailed, setRepeatFailed] = useState(false);
  // 늘 켜져 있는 안전장치(연타 차단 · 판매자 주소 고정)가 이 결제를 사람에게 넘긴 이유 — 자율 결제 판정과 같은 함수의 답.
  // null = 조회 중, risksFailed = 조회 실패(통과로 오인하지 않게).
  const [risks, setRisks] = useState<PaymentRisk[] | null>(null);
  const [risksFailed, setRisksFailed] = useState(false);
  // 같은 작업에 이미 열린 예산 — 이 창이 뜬 이유(처음 보는 판매자·예산 초과)를 사람이 알아보게.
  const [openJob, setOpenJob] = useState<JobView | null>(null);
  // 유사 주소 검사 — 로컬 코퍼스(내 계정·화이트리스트·과거 결제/송금)와 앞뒤가 비슷한 주소면 경고한다.
  const [similar, setSimilar] = useState<SimilarCheck | null>(null);
  // 서명 전 RPC simulateTransaction 미리보기 — 잔액 변화 검증·표시.
  const [sim, setSim] = useState<SimPreview | null>(null);
  const [simLoading, setSimLoading] = useState(false);
  const [simNonce, setSimNonce] = useState(0);

  const job = (request.job ?? "").trim();

  // 카운트다운(보통 5분, seed 결제는 마감까지). 0이 되면 MCP가 요청을 거둬가고 폴링이 팝업을 닫는다.
  useEffect(() => {
    const h = setInterval(() => setRemaining(secsLeft(request.created)), 1000);
    return () => clearInterval(h);
  }, [request.created]);

  useEffect(() => {
    let live = true;
    setSealChecked(false);
    setSealFailed(false);
    invoke<{ state: string }>("seal_check")
      .then((c) => {
        if (!live) return;
        setSealHeld(c.state !== "ok");
        setSealFailed(false);
        setSealChecked(true);
      })
      .catch(() => {
        if (!live) return;
        setSealFailed(true);
        setSealChecked(true);
      });
    return () => {
      live = false;
    };
  }, [request.id]);

  useEffect(() => {
    // 요청의 체인으로 묻는다 — 자율 결제 판정과 같은 목록(창이 떠 있는 동안 네트워크를 바꿔도).
    invoke<boolean>("is_trusted_addr", { to: request.to, chainId: request.chain_id || null })
      .then(setTrusted)
      .catch(() => setTrusted(null));
  }, [request.to, request.chain_id]);

  // 창이 떠 있는 동안 한도를 바꾸거나 다른 결제가 나가면 숫자가 바뀐다 — 5초마다 다시 읽는다.
  useEffect(() => {
    const load = () =>
      busyRef.current ||
      invoke<LimitRoom>("limit_room", { amount: request.amount })
        .then((r) => {
          setRoom(r);
          setRoomError(null);
        })
        .catch((e) => {
          setRoom(null);
          setRoomError(String(e));
        });
    load();
    const h = setInterval(load, 5000);
    return () => clearInterval(h);
  }, [request.amount, busyRef]);

  useEffect(() => {
    let live = true;
    setWhoLoaded(false);
    setWhoFailed(false);
    invoke<RequestAgentView | null>("get_request_agent", { id: request.id })
      .then((v) => {
        if (!live) return;
        setWho(v);
        setWhoFailed(false);
        setWhoLoaded(true);
      })
      .catch(() => {
        if (!live) return;
        setWho(null);
        setWhoFailed(true);
        setWhoLoaded(true);
      });
    return () => {
      live = false;
    };
  }, [request.id]);

  useEffect(() => {
    let live = true;
    setRepeatLoaded(false);
    setRepeatFailed(false);
    invoke<number | null>("recent_same_payment_secs", {
      token: request.token,
      to: request.to,
      amount: request.amount,
    })
      .then((secs) => {
        if (!live) return;
        setRepeatSecs(secs);
        setRepeatFailed(false);
        setRepeatLoaded(true);
      })
      .catch(() => {
        if (!live) return;
        setRepeatSecs(null);
        setRepeatFailed(true);
        setRepeatLoaded(true);
      });
    return () => {
      live = false;
    };
  }, [request.id, request.token, request.to, request.amount]);

  useEffect(() => {
    let live = true;
    setRisks(null);
    setRisksFailed(false);
    invoke<PaymentRisk[]>("payment_risks", { id: request.id })
      .then((list) => {
        if (!live) return;
        setRisks(list);
        setRisksFailed(false);
      })
      .catch(() => {
        if (!live) return;
        setRisks([]);
        setRisksFailed(true);
      });
    return () => {
      live = false;
    };
  }, [request.id]);

  useEffect(() => {
    let live = true;
    const addr = request.to.trim();
    if (!/^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(addr)) {
      setSimilar({ matches: [], unreadable: false });
      return;
    }
    setSimilar(null);
    invoke<SimilarCheck>("check_similar_address", {
      address: addr,
      chainId: request.chain_id || null,
      account: request.from ? (request.account ?? 0) : 0,
    })
      .then((r) => live && setSimilar(r))
      .catch(() => live && setSimilar({ matches: [], unreadable: true }));
    return () => {
      live = false;
    };
  }, [request.id, request.to, request.chain_id, request.account, request.from]);

  useEffect(() => {
    if (!job) return;
    // 창이 떠 있는 동안 1초마다 — 환불·시간 초과로 «이미 쓴 돈» 이 바뀌면 승인 때 보낸 기준(jobBase)이 백엔드와 어긋나
    // 프로젝트 전체 승인이 영영 거절됐다.
    let live = true;
    const load = () =>
      invoke<JobView | null>("job_status")
        // 이름만이 아니라 체인·계정까지 — 백엔드(job/mod.rs)는 셋이 다 같을 때만 기존 예산을 이어 쓰고, 하나라도 다르면 새 예산을 연다.
        // 체인을 각인하지 않은 옛 요청(0)은 백엔드가 지금 체인으로 보므로 여기서도 체인을 따지지 않는다.
        .then((v) => {
          if (!live) return;
          const next =
            v &&
            v.job === job &&
            (!request.chain_id || v.chain_id === request.chain_id) &&
            !!request.from &&
            v.from.trim() === request.from.trim() &&
            // 예산은 연 AI의 키에 묶인다(job/mod.rs) — 다른 AI의 예산을 «열린 같은 예산» 으로 보면 남의 사용액을 기준으로 보낸다.
            (v.agent_key ?? null) === (request.agent?.pubkey ?? null)
              ? v
              : null;
          // 남은 시간(secs_left)은 매초 줄어 비교에서 뺀다 — 넣으면 매초 새 객체라 시트 전체가 다시 그려졌다.
          const same = (a: JobView | null, b: JobView | null) =>
            JSON.stringify(a && { ...a, secs_left: 0 }) === JSON.stringify(b && { ...b, secs_left: 0 });
          setOpenJob((prev) => (same(prev, next) ? prev : next));
        })
        // 한 번 못 읽은 건 «예산이 바뀌었다» 가 아니다 — 지난 값을 두고 다음 폴링을 기다린다. 비우면 손댄 예산 칸이
        // 기본값으로 되돌아가 사람이 넣은 금액이 사라진다(승인 기준은 백엔드가 어차피 다시 대조한다).
        .catch(() => undefined);
    void load();
    const h = setInterval(load, 1000);
    return () => {
      live = false;
      clearInterval(h);
    };
  }, [job, request.chain_id, request.from, request.agent?.pubkey]);

  useEffect(() => {
    setSim(null);
  }, [request.id]);

  useEffect(() => {
    if (request.kind !== "x402-svm" || request.token !== "USDC") {
      setSim(null);
      setSimLoading(false);
      return;
    }
    let live = true;
    setSimLoading(true);
    invoke<SimPreview>("simulate_x402_payment", { id: request.id, seen: request })
      .then((res) => {
        if (!live) return;
        setSim(res);
      })
      .catch((e) => {
        if (!live) return;
        setSim({ status: "unavailable", changes: [], error: String(e) });
      })
      .finally(() => {
        if (live) setSimLoading(false);
      });
    return () => {
      live = false;
    };
  }, [request, simNonce]);

  return {
    remaining, trusted, sealHeld, sealChecked, sealFailed, room, roomError,
    who, whoLoaded, whoFailed, repeatSecs, repeatLoaded, repeatFailed, openJob, risks, risksFailed, similar,
    sim, simLoading, retrySim: () => setSimNonce((n) => n + 1),
  };
}
