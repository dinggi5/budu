import type { HistoryEntry, PaymentRequest } from "@/lib/types";
import { formatReason } from "@/lib/ledgerReasons";
import { emit } from "./bridge";
import {
  network,
  address,
  agentReg,
  agentView,
  amount,
  chainSpent,
  decimal,
  now,
  PORT,
  PROJECT,
  SELLER,
  state,
  wallet,
} from "./model";

let notice = { text: "", proof: false };
export const getNotice = () => notice;
export function announce(text: string, proof = false) {
  notice = { text, proof };
  void emit("demo-notice");
}
export function room(value: string) {
  const cost = amount(value);
  const { daily_usdc: daily, single_usdc: single } = state.settings;
  const used = chainSpent();
  const left = amount(daily) > used ? amount(daily) - used : 0n;
  if (amount(daily) && cost > left) throw formatReason(`reason:precheck.limit.daily|${decimal(left)}|USDC`);
  if (amount(single) && cost > amount(single)) throw formatReason(`reason:precheck.limit.single|${single}|USDC`);
  return {
    daily: amount(daily) ? daily : "",
    single: amount(single) ? single : "",
    spent: decimal(used),
    left_after: amount(daily) ? decimal(left - cost) : "",
  };
}

const mandateExceeded = "Antigravity에 위임한 예산 범위를 넘었습니다.";

function check(req: PaymentRequest) {
  if (state.locked) throw "긴급 잠금 중입니다.";
  if (req.chain_id !== state.settings.chain_id || req.from !== address())
    throw "요청한 계정 또는 네트워크가 바뀌었습니다.";
  room(req.amount);
  const cost = amount(req.amount);
  if (wallet().usdc < cost) throw "USDC 잔액이 부족합니다.";
  const agent = agentView("antigravity");
  if (!agent.registered) throw "Antigravity 연결을 확인해 주세요.";
  const m = agent.mandate;
  if (
    m &&
    (m.expired ||
      m.stale ||
      (m.sellers.length && !m.sellers.includes(req.to)) ||
      (amount(m.budget) && amount(m.used) + cost > amount(m.budget)) ||
      (amount(m.daily) && amount(m.used_today) + cost > amount(m.daily)))
  )
    throw mandateExceeded;
}

function record(req: PaymentRequest, status: "settled" | "blocked", detail: string) {
  const row: HistoryEntry = {
    id: req.id,
    ts: now(),
    to: req.to,
    token: req.token,
    amount: req.amount,
    resource: req.resource,
    job: req.job,
    agent: "antigravity",
    mandate: status === "settled" || detail === mandateExceeded ? agentView("antigravity").mandate?.id : undefined,
    status,
    detail,
    checked: status === "settled",
    delivered: status === "settled",
  };
  wallet().history.unshift(row);
  state.pending = null;
  void emit("budu-sync");
}

export function requestPayment(overLimit: boolean) {
  if (state.pending) return;
  const daily = amount(state.settings.daily_usdc);
  if (overLimit && !daily) {
    announce("일일 한도가 무제한입니다. 설정에서 한도를 지정하거나 데모를 초기화해 주세요.");
    return;
  }
  const left = daily > chainSpent() ? daily - chainSpent() : 0n;
  const value = overLimit ? decimal(left + 10000n) : "0.01";
  const req: PaymentRequest = {
    id: crypto.randomUUID(),
    kind: "x402-svm",
    token: "USDC",
    amount: value,
    to: SELLER,
    resource: PORT + "/wave",
    job: PROJECT,
    created: now(),
    chain_id: state.settings.chain_id,
    account: state.active,
    from: address(),
    taint_checked: true,
    agent: { id: "antigravity", pubkey: agentReg("antigravity").pubkey, sig: "demo-request" },
    memo: "입항 브리핑에 필요한 부산항 파고와 바람 정보를 조회합니다.",
    svm: {
      network: state.settings.chain_id === 103 ? "solana-devnet" : "solana-mainnet",
      asset:
        state.settings.chain_id === 103
          ? "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU"
          : "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
      pay_to: SELLER,
      amount: amount(value).toString(),
      fee_payer: "6TcyBfPdBt1kjsvDZLzmBFnuMaLWiTaAt4RjUr9VA5YD",
    },
  };
  try {
    check(req);
    state.pending = req;
    announce("Antigravity가 결제 승인을 요청했습니다.");
  } catch (reason) {
    record(req, "blocked", String(reason));
    announce(`${value} USDC 차단 · ${String(reason)}`);
  }
}

export function pendingRequest() {
  const req = state.pending;
  if (req && now() >= req.created + 300) reject(req.id, "승인 시간이 지났습니다.");
  return state.pending;
}
function pending(id: string) {
  if (!state.pending || state.pending.id !== id) throw new Error("이미 처리한 요청입니다.");
  return state.pending;
}

export function approve(id: string, budget?: string) {
  const net = network();
  const req = pending(id);
  check(req);
  const cost = amount(req.amount);
  const previous =
    net.job && net.job.job === req.job && net.job.from === req.from && net.job.agent_key === req.agent?.pubkey
      ? net.job
      : null;
  const used = cost + amount(previous?.spent ?? "0");
  if (budget) {
    if (amount(budget) < used) throw new Error("프로젝트 예산이 부족합니다.");
    const idleSecs = Math.max(0, Number(state.settings.auto_lock_mins) * 60);
    net.job = {
      job: req.job!,
      spent: decimal(used),
      budget,
      left: decimal(amount(budget) - used),
      secs_left: idleSecs,
      sellers: 1,
      seller_addrs: [req.to],
      chain_id: state.settings.chain_id,
      from: address(),
      agent_key: req.agent?.pubkey ?? null,
    };
    net.jobUpdatedAt = now();
    net.jobIdleSecs = idleSecs;
    net.ended = null;
  } else if (previous && amount(previous.left) >= cost) {
    previous.spent = decimal(used);
    previous.left = decimal(amount(previous.left) - cost);
    net.jobUpdatedAt = now();
  }
  wallet().usdc -= cost;
  record(req, "settled", req.id);
  announce(`${req.amount} USDC 승인 · 결제 내역에 기록했습니다.`, true);
}

export function reject(id: string, reason: string) {
  record(pending(id), "blocked", reason);
  announce(reason);
}

export function simulateX402() {
  const amt = pendingRequest()?.amount ?? "0.01";
  return {
    status: "ok",
    units_consumed: 15240,
    changes: [
      { role: "self", symbol: "USDC", delta: `-${amt}`, raw_delta: `-${amount(amt)}`, decimals: 6 },
      { role: "seller", symbol: "USDC", delta: `+${amt}`, raw_delta: `${amount(amt)}`, decimals: 6 },
    ],
  };
}

export function simulateVaultTopup(rawAmount: string) {
  const amt = rawAmount || "1";
  return {
    status: "ok",
    units_consumed: 41800,
    changes: [
      { role: "vault", symbol: "USDC", delta: `-${amt}`, raw_delta: `-${amount(amt)}`, decimals: 6 },
      { role: "self", symbol: "USDC", delta: `+${amt}`, raw_delta: `${amount(amt)}`, decimals: 6 },
      { role: "self", symbol: "SOL", delta: "-0.000005", raw_delta: "-5000", decimals: 9 },
    ],
  };
}

export function simulateSend(token: string, rawAmount: string) {
  const sym = token || "USDC";
  const amt = rawAmount || "1";
  const isSol = sym === "SOL";
  return {
    status: "ok",
    units_consumed: isSol ? 450 : 12400,
    changes: isSol
      ? [
          { role: "self", symbol: "SOL", delta: `-${amt}`, raw_delta: "-1005000", decimals: 9 },
          { role: "recipient", symbol: "SOL", delta: `+${amt}`, raw_delta: "1000000", decimals: 9 },
        ]
      : [
          { role: "self", symbol: sym, delta: `-${amt}`, raw_delta: `-${amount(amt)}`, decimals: 6 },
          { role: "recipient", symbol: sym, delta: `+${amt}`, raw_delta: `${amount(amt)}`, decimals: 6 },
          { role: "self", symbol: "SOL", delta: "-0.000005", raw_delta: "-5000", decimals: 9 },
        ],
  };
}
