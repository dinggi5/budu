// 부두 결제 검증 — 화면. 판정은 전부 verify.js 가 한다(여기는 입력·조회·표시만).
import * as V from "./verify.js";

const ko = (navigator.language || "").toLowerCase().startsWith("ko");
const T = ko
  ? {
      eyebrow: "부두 결제 검증",
      title: "이 결제, 누가 허락했나요?",
      go: "검증",
      hint: "부두가 만든 검증 링크나 정산 tx 를 붙여 넣으세요.",
      foot1: "이 페이지는 서버 없이, 브라우저가 솔라나 RPC 와 회사 도메인을 직접 조회합니다. 외부 스크립트는 없습니다.",
      foot2: "범위 검사는 결제 한 건 기준입니다 — 누적 사용액은 결제 한 건으로는 알 수 없습니다.",
      rpc: "RPC 바꾸기",
      placeholder: "검증 링크 또는 tx",
      loading: "조회 중…",
      bad: "검증 링크나 tx 서명을 알아볼 수 없습니다.",
      notfound: "이 네트워크에서 그 tx 를 찾지 못했습니다. 네트워크를 확인하세요.",
      genesis: "RPC 가 고른 네트워크와 다른 체인을 가리킵니다.",
      rpcfail: "RPC 에 연결하지 못했습니다. 잠시 뒤 다시 하거나 RPC 를 바꾸세요.",
      stateOk: "✓ 검증됨",
      stateWarn: "일부 확인 못 함",
      stateFail: "✕ 검증 실패",
      signedBy: (o) => `${o} 가 확인한 지갑`,
      wallet: "지갑",
      failWho: "아래에서 어긋난 줄을 확인하세요.",
      rows: {
        settled: "체인에서 정산됨",
        payment: "부두 결제 모양",
        mandate: "AI 예산 서명",
        receipt: "조달 영수증",
        link: "결제 ↔ AI 예산 연결",
        scope: "AI 예산 범위 안",
        org: "회사 도메인",
      },
      why: {
        "settled:failed": "체인에서 실패한 트랜잭션입니다 — 돈이 나가지 않았습니다.",
        "settled:confirmed": "확정(finalized) 전입니다. 잠시 뒤 다시 보면 확정됩니다.",
        "payment:": (x) => `${fmt(x.amount)} USDC → ${short(x.payTo)}`,
        "payment:signers": "서명자가 둘(수수료 지불자 · 지갑)이 아닙니다.",
        "payment:transfer": "USDC 이체가 정확히 하나가 아닙니다.",
        "payment:memo": "메모가 둘 이상입니다.",
        "payment:mint": "이 네트워크의 USDC 가 아닙니다.",
        "payment:authority": "이체한 지갑이 서명한 지갑과 다릅니다.",
        "payment:payTo": "받는 주소를 읽지 못했습니다.",
        "payment:amount": "금액을 읽지 못했습니다.",
        "mandate:": (x) => `${x.m.agent} · 예산 ${budget(x.m)} · ${sellers(x.m)}`,
        "mandate:signature": "서명이 맞지 않거나 AI 예산 문서가 아닙니다.",
        "mandate:signer": "AI 예산을 서명한 지갑과 결제한 지갑이 다릅니다.",
        "mandate:skip": "검증 링크에 AI 예산이 없습니다.",
        "receipt:": (x) => `${x.r.url} · 응답 SHA-256 ${x.r.sha256.slice(0, 16)}…`,
        "receipt:signature": "서명이 맞지 않거나 영수증 문서가 아닙니다.",
        "receipt:payment": "영수증이 가리키는 결제가 이 tx 가 아닙니다.",
        "receipt:terms": "영수증의 금액·판매자가 체인과 다릅니다.",
        "receipt:chain": "영수증의 네트워크가 다릅니다.",
        "receipt:agent": "AI 예산이 정한 AI 키가 서명하지 않았습니다.",
        "receipt:mandate": "영수증이 다른 AI 예산을 가리킵니다.",
        "receipt:skip": "영수증 없음 — 응답 내용 증빙은 생략합니다.",
        "link:memo": "지갑이 서명한 결제 메모에 이 AI 예산의 해시가 들어 있습니다.",
        "link:receipt": "판매자 메모라 해시 대신 영수증으로 이었습니다.",
        "link:hash": "결제 메모의 해시가 이 AI 예산과 다릅니다.",
        "link:none": "이 결제를 AI 예산에 잇는 근거(메모 해시·영수증)가 없습니다.",
        "link:no-mandate": "결제 메모에 AI 예산 해시가 있습니다 — 검증 링크로 열면 누가 서명했는지까지 봅니다.",
        "link:skip": "AI 예산 없음.",
        "scope:": "판매자 · 기간 · 금액이 모두 AI 예산 안입니다.",
        "scope:revoked": "끝낸 AI 예산입니다.",
        "scope:chain": "AI 예산의 네트워크가 다릅니다.",
        "scope:seller": "AI 예산이 허용하지 않은 판매자입니다.",
        "scope:before": "AI 예산을 서명하기 전의 결제입니다.",
        "scope:expired": "AI 예산 기간이 끝난 뒤의 결제입니다.",
        "scope:budget": "결제 한 건이 AI 예산 전체보다 큽니다.",
        "scope:daily": "결제 한 건이 AI 예산의 하루 한도보다 큽니다.",
        "scope:time": "블록 시각이 없어 기간은 확인하지 못했습니다.",
        "scope:skip": "AI 예산과 이어진 결제가 아니라 범위는 보지 않습니다.",
        "org:": (x) => `${x.org}/.well-known/budu.json 이 이 지갑을 «${x.name}» 의 것으로 적었습니다.`,
        "org:wallet": (x) => `${x.org} 의 budu.json 에 이 지갑이 없습니다.`,
        "org:domain": "도메인 모양이 아닙니다.",
        "org:missing": (x) => `${x.org}/.well-known/budu.json 이 없습니다.`,
        "org:format": (x) => `${x.org} 의 budu.json 형식이 틀렸습니다.`,
        "org:unreachable": (x) => `${x.org} 에 닿지 못했습니다(CORS 허용이 없거나 꺼져 있음) — 틀린 게 아니라 확인 못 한 것입니다.`,
        "org:skip": "회사 도메인 없음 — 지갑까지만 확인합니다.",
      },
      d: { tx: "정산 tx", payer: "지갑", seller: "판매자", amount: "금액", time: "블록 시각", mandate: "AI 예산", explorer: "탐색기에서 보기", details: "자세히" },
    }
  : {
      eyebrow: "Budu payment verifier",
      title: "Who authorized this payment?",
      go: "Verify",
      hint: "Paste a Budu verification link or a settlement tx.",
      foot1: "No server: your browser queries Solana RPC and the company domain directly. No third-party scripts.",
      foot2: "Scope is checked per payment — cumulative spending can't be known from one payment.",
      rpc: "Change RPC",
      placeholder: "Verification link or tx",
      loading: "Checking…",
      bad: "That isn't a verification link or a tx signature.",
      notfound: "That tx wasn't found on this network. Check the network.",
      genesis: "The RPC points to a different chain than the selected network.",
      rpcfail: "Couldn't reach the RPC. Try again shortly or change the RPC.",
      stateOk: "✓ Verified",
      stateWarn: "Partly unverified",
      stateFail: "✕ Verification failed",
      signedBy: (o) => `Wallet confirmed by ${o}`,
      wallet: "Wallet",
      failWho: "See the line that doesn't match below.",
      rows: {
        settled: "Settled on-chain",
        payment: "Budu payment shape",
        mandate: "AI budget signature",
        receipt: "Procurement receipt",
        link: "Payment ↔ AI budget",
        scope: "Within the AI budget",
        org: "Company domain",
      },
      why: {
        "settled:failed": "The transaction failed on-chain — no money moved.",
        "settled:confirmed": "Not finalized yet. Check again shortly.",
        "payment:": (x) => `${fmt(x.amount)} USDC → ${short(x.payTo)}`,
        "payment:signers": "Signers aren't exactly two (fee payer · wallet).",
        "payment:transfer": "Not exactly one USDC transfer.",
        "payment:memo": "More than one memo.",
        "payment:mint": "Not this network's USDC.",
        "payment:authority": "The transferring wallet isn't the signing wallet.",
        "payment:payTo": "Couldn't read the recipient.",
        "payment:amount": "Couldn't read the amount.",
        "mandate:": (x) => `${x.m.agent} · budget ${budget(x.m)} · ${sellers(x.m)}`,
        "mandate:signature": "Bad signature, or not an AI budget document.",
        "mandate:signer": "The wallet that signed the AI budget didn't make this payment.",
        "mandate:skip": "No AI budget in the link.",
        "receipt:": (x) => `${x.r.url} · response SHA-256 ${x.r.sha256.slice(0, 16)}…`,
        "receipt:signature": "Bad signature, or not a receipt document.",
        "receipt:payment": "The receipt points to a different payment.",
        "receipt:terms": "The receipt's amount or seller differs from the chain.",
        "receipt:chain": "The receipt is for another network.",
        "receipt:agent": "Not signed by the AI key the budget names.",
        "receipt:mandate": "The receipt points to a different AI budget.",
        "receipt:skip": "No receipt — response-content proof skipped.",
        "link:memo": "The memo the wallet signed carries this AI budget's hash.",
        "link:receipt": "Seller-set memo, so linked by the receipt instead.",
        "link:hash": "The memo's hash doesn't match this AI budget.",
        "link:none": "Nothing links this payment to the AI budget (memo hash or receipt).",
        "link:no-mandate": "The memo carries an AI budget hash — open the verification link to see who signed it.",
        "link:skip": "No AI budget.",
        "scope:": "Seller, period and amount are all within the AI budget.",
        "scope:revoked": "The AI budget was ended.",
        "scope:chain": "The AI budget is for another network.",
        "scope:seller": "A seller the AI budget doesn't allow.",
        "scope:before": "Paid before the AI budget was signed.",
        "scope:expired": "Paid after the AI budget expired.",
        "scope:budget": "This one payment exceeds the whole AI budget.",
        "scope:daily": "This one payment exceeds the AI budget's daily limit.",
        "scope:time": "No block time, so the period wasn't checked.",
        "scope:skip": "Not linked to an AI budget, so scope isn't checked.",
        "org:": (x) => `${x.org}/.well-known/budu.json lists this wallet as «${x.name}».`,
        "org:wallet": (x) => `${x.org}'s budu.json doesn't list this wallet.`,
        "org:domain": "Not a domain.",
        "org:missing": (x) => `${x.org}/.well-known/budu.json is missing.`,
        "org:format": (x) => `${x.org}'s budu.json is malformed.`,
        "org:unreachable": (x) => `Couldn't reach ${x.org} (no CORS, or offline) — unverified, not wrong.`,
        "org:skip": "No company domain — verified up to the wallet.",
      },
      d: { tx: "Settlement tx", payer: "Wallet", seller: "Seller", amount: "Amount", time: "Block time", mandate: "AI budget", explorer: "View in explorer", details: "Details" },
    };

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
function fmt(units) {
  if (units == null) return "?";
  const s = units.toString().padStart(7, "0");
  return `${s.slice(0, -6)}.${s.slice(-6)}`.replace(/(\.\d*?[1-9])0+$|\.0+$/, "$1");
}
const short = (a) => (a && a.length > 12 ? `${a.slice(0, 4)}…${a.slice(-4)}` : a || "?");
const budget = (m) => (BigInt(m.budget || "0") > 0n ? `${fmt(BigInt(m.budget))} USDC` : "—");
const sellers = (m) => (m.sellers?.length ? m.sellers.map(short).join(", ") : ko ? "판매자 제한 없음" : "any seller");
const when = (s) => (s == null ? "?" : new Date(s * 1000).toISOString().replace("T", " ").slice(0, 19) + " UTC");

document.documentElement.lang = ko ? "ko" : "en";
for (const n of document.querySelectorAll("[data-t]")) n.textContent = T[n.dataset.t];
$("q").placeholder = T.placeholder;
const rpcDefault = () => V.CHAINS[$("net").value].rpc;
$("rpc").placeholder = rpcDefault();
$("net").addEventListener("change", () => ($("rpc").placeholder = rpcDefault()));

function message(text, cls = "muted") {
  $("out").replaceChildren(el("p", cls, text));
}

function why(row) {
  if (row.key === "link" && row.state === "ok") return T.why[`link:${row.via}`];
  const k = `${row.key}:${row.state === "skip" && !row.why ? "skip" : row.why ?? ""}`;
  const v = T.why[k] ?? T.why[`${row.key}:`];
  return typeof v === "function" ? v(row) : v ?? "";
}

function render(j, tx, chain) {
  const out = $("out");
  const head = el("div", "head");
  const st = j.headline.state;
  head.append(el("p", `state ${st === "ok" ? "ok" : st === "fail" ? "fail" : "muted"}`, st === "ok" ? T.stateOk : st === "fail" ? T.stateFail : T.stateWarn));
  if (st === "fail") {
    head.append(el("p", "who", T.failWho));
  } else if (j.headline.signer.name) {
    head.append(el("p", "who", j.headline.signer.name));
    head.append(el("p", "sub", T.signedBy(j.headline.signer.org)));
  } else {
    head.append(el("p", "who mono", short(j.headline.signer.wallet)));
    head.append(el("p", "sub", T.wallet));
  }
  const ul = el("ul", "rows");
  for (const r of j.rows) {
    const li = el("li");
    const mark = { ok: ["✓", "ok"], fail: ["✕", "fail"], warn: ["!", "muted"], skip: ["–", "muted"] }[r.state];
    li.append(el("span", `mark ${mark[1]}`, mark[0]));
    li.append(el("span", `label${r.state === "skip" ? " muted" : ""}`, T.rows[r.key]));
    const d = why(r);
    if (d) li.append(el("span", "detail", d));
    ul.append(li);
  }
  const det = el("details");
  det.append(el("summary", null, T.d.details));
  const dl = el("dl");
  const add = (k, v, mono = true, href = "") => {
    dl.append(el("dt", null, k));
    const dd = el("dd", mono ? "mono" : "");
    if (href) {
      const a = el("a", null, v);
      a.href = href;
      a.target = "_blank";
      a.rel = "noopener noreferrer";
      dd.append(a);
    } else dd.textContent = v;
    dl.append(dd);
  };
  add(T.d.tx, tx.txid, true, `https://explorer.solana.com/tx/${tx.txid}${chain.explorer}`);
  add(T.d.payer, tx.payer);
  add(T.d.seller, tx.payTo || "?");
  add(T.d.amount, `${fmt(tx.amount)} USDC`, false);
  add(T.d.time, when(tx.blockTime), false);
  const m = j.rows.find((r) => r.key === "mandate" && r.m)?.m;
  if (m) add(T.d.mandate, m.id);
  det.append(dl);
  out.replaceChildren(head, ul, det);
}

async function run(input) {
  const link = V.parseLink(input);
  if (!link.tx) return message(T.bad, "fail");
  if (link.net) $("net").value = link.net;
  const chain = V.CHAINS[$("net").value];
  const rpcUrl = $("rpc").value.trim() || chain.rpc;
  if (!/^https:\/\//.test(rpcUrl)) return message(T.rpcfail, "fail");
  $("go").disabled = true;
  message(T.loading);
  try {
    let got;
    try {
      got = await V.fetchTx(chain, rpcUrl, link.tx);
    } catch (e) {
      return message(e.message === "genesis" ? T.genesis : T.rpcfail, "fail");
    }
    if (!got) return message(T.notfound, "fail");
    const tx = V.readTx(got.res, chain);
    const o = link.bundle?.o ? V.normalizeOrg(link.bundle.o) : null;
    const org = o ? await V.fetchOrg(o) : null;
    const j = await V.judge({ tx, chain, finalized: got.finalized, bundle: link.bundle, org });
    render(j, tx, chain);
  } finally {
    $("go").disabled = false;
  }
}

$("f").addEventListener("submit", (e) => {
  e.preventDefault();
  run($("q").value);
});

// 검증 링크로 열렸으면 바로 검증한다. 주소창의 `#…` 는 서버로 가지 않는다.
if (location.hash.length > 1) {
  $("q").value = location.href;
  run(location.href);
}
