// 부두 결제 검증 — 화면. 판정은 전부 verify.js 가 한다(여기는 입력·조회·표시만).
import * as V from "./verify.js";

const ko = (navigator.language || "").toLowerCase().startsWith("ko");
const T = ko
  ? {
      eyebrow: "부두 결제 검증",
      go: "검증",
      hint: "부두가 만든 검증 링크나 정산 tx 를 붙여 넣으세요.",
      sample: "devnet 실결제 예시 불러오기 →",
      foot1: "해당 페이지를 통해 브라우저가 솔라나 RPC와 회사 도메인을 직접 조회합니다.",
      rpc: "RPC 변경",
      placeholder: "검증 링크 또는 tx",
      loading: "조회 중…",
      bad: "검증 링크나 tx 서명을 알아볼 수 없습니다.",
      notfound: "네트워크에서 해당 tx 를 찾지 못했습니다. 네트워크를 변경하세요.",
      genesis: "RPC 가 고른 네트워크와 다른 체인을 가리킵니다.",
      rpcfail: "RPC 에 연결하지 못했습니다. 잠시 뒤 다시 하거나 RPC 를 바꾸세요.",
      stateOk: "✓ 검증됨",
      stateWarn: "일부 확인 못 함",
      stateFail: "✕ 검증 실패",
      signedBy: (n) => `이 도메인이 «${n}» 이라는 이름으로 확인한 지갑`,
      devnet: "테스트 네트워크(devnet)",
      error: "검증하다 멈췄습니다. 링크가 손상됐을 수 있습니다.",
      wallet: "지갑",
      failWho: "아래에서 어긋난 줄을 확인하세요.",
      rows: {
        settled: "체인에서 정산됨",
        payment: "결제 내용",
        mandate: "AI 예산 서명",
        receipt: "조달 영수증",
        link: "결제 ↔ AI 예산 연결",
        scope: "AI 예산 범위 안",
        org: "회사 도메인",
        source: "원천 API 감사 증빙",
      },
      why: {
        "settled:failed": "체인에서 실패한 트랜잭션입니다 — 금액이 결제되지 않았습니다.",
        "settled:confirmed": "확정(finalized) 전입니다. 잠시 뒤 다시 보면 확정됩니다.",
        "payment:": (x) => `${fmt(x.amount)} USDC → ${short(x.payTo)}`,
        "payment:signers": "서명자가 둘(수수료 지불자 · 지갑)이 아닙니다.",
        "payment:transfer": "USDC 이체가 정확히 하나가 아닙니다.",
        "payment:memo": "메모가 둘 이상입니다.",
        "payment:mint": "이 네트워크의 USDC 가 아닙니다.",
        "payment:authority": "이체한 지갑이 서명한 지갑과 다릅니다.",
        "payment:payTo": "받는 주소를 읽지 못했습니다.",
        "payment:amount": "금액을 읽지 못했습니다.",
        "payment:extra": "결제 말고 다른 명령이 함께 들어 있습니다 — 부두가 만든 결제가 아닙니다.",
        "payment:sig": "이 tx 는 검증 링크가 가리키는 결제가 아닙니다(판매자가 알려 준 정산 tx 가 다름).",
        "mandate:": (x) => `${x.m.agent} · 예산 ${budget(x.m)} · ${sellers(x.m)}`,
        "mandate:signature": "서명이 맞지 않거나 AI 예산 문서가 아닙니다.",
        "mandate:signer": "AI 예산을 서명한 지갑과 결제한 지갑이 다릅니다.",
        "mandate:skip": "검증 링크에 AI 예산이 없습니다.",
        "mandate:browser": "이 브라우저는 Ed25519 서명을 검증하지 못합니다 — 최신 Chrome·Safari·Firefox 로 열어 주세요.",
        "receipt:": (x) => `${x.r.url} · 응답 SHA-256 ${x.r.sha256.slice(0, 16)}…`,
        "receipt:signature": "서명이 맞지 않거나 영수증 문서가 아닙니다.",
        "receipt:payment": "영수증이 가리키는 결제가 이 tx 가 아닙니다.",
        "receipt:terms": "영수증의 금액·판매자가 체인과 다릅니다.",
        "receipt:chain": "영수증의 네트워크가 다릅니다.",
        "receipt:agent": "AI 예산이 정한 AI 키가 서명하지 않았습니다.",
        "receipt:mandate": "영수증이 다른 AI 예산을 가리킵니다.",
        "receipt:skip": "영수증 없음",
        "receipt:browser": "이 브라우저는 Ed25519 서명을 검증하지 못합니다.",
        "receipt:signer-unknown": "내용은 체인과 맞지만, AI 예산이 없어 누가 서명했는지 확인할 수 없습니다.",
        "link:memo": "지갑이 서명한 결제 메모에 이 AI 예산의 해시가 들어 있습니다.",
        "link:receipt": "판매자 메모라 해시 대신 영수증으로 이었습니다.",
        "link:hash": "결제 메모의 해시가 이 AI 예산과 다릅니다.",
        "link:none": "이 결제를 AI 예산에 잇는 근거(메모 해시·영수증)가 없습니다.",
        "link:no-mandate": "결제 메모에 AI 예산 해시가 있습니다.",
        "link:memo-random": "지갑이 위임장 없이 낸 결제 모양입니다 — 영수증만으로는 AI 예산 결제로 보지 않습니다.",
        "link:browser": "서명을 검증하지 못해 연결은 확인하지 못했습니다.",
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
        "scope:skip": "AI 예산이 설정된 결제가 아닙니다",
        "org:": (x) => `${x.org}/.well-known/budu.json 이 이 지갑을 «${x.name}» 의 것으로 적었습니다.`,
        "org:wallet": (x) => `${x.org} 의 budu.json 에 이 지갑이 없습니다.`,
        "org:domain": "도메인 모양이 아닙니다.",
        "org:missing": (x) => `${x.org}/.well-known/budu.json 이 없습니다.`,
        "org:format": (x) => `${x.org} 의 budu.json 형식이 틀렸습니다.`,
        "org:unreachable": (x) => `${x.org} 에 닿지 못했습니다(CORS 허용이 없거나 꺼져 있음) — 틀린 게 아니라 확인 못 한 것입니다.`,
        "org:skip": "회사 도메인 없음",
        "source:gateway-claimed": (x) =>
          `에이전트 서명 보관(게이트웨이 보고 · 원천 기관 서명/zkTLS 미검증) · ${x.se.provider} · SHA-256 ${x.se.source_hash.slice(0, 16)}… · 수집 ${x.se.collected_at}` +
          (x.se.attestations?.length ? ` · 첨부 증명(${x.se.attestations.map((a) => a.kind).join(", ")}, 미검증)` : ""),
        "source:sample": (x) => `시연 샘플 데이터(${x.se.provider}) · SHA-256 ${x.se.source_hash.slice(0, 16)}…`,
        "source:partial-sample": (x) => `일부 시연 샘플 포함(${x.se.provider}) · SHA-256 ${x.se.source_hash.slice(0, 16)}…`,
        "source:not-raw": (x) => `원천 원문 미확보(가공 응답 대체 해시 · ${x.se.provider}) · SHA-256 ${x.se.source_hash.slice(0, 16)}…`,
        "source:tx-mismatch": "메타 영수증의 verify_url 이 이 정산 tx 또는 네트워크와 다릅니다.",
        "source:format": "원천 API 감사 증빙 형식이 올바르지 않습니다.",
        "source:receipt": "조달 영수증 검증이 실패해 원천 증빙을 신뢰할 수 없습니다.",
        "source:signer-unknown": "내용은 정산 tx 와 맞지만 AI 예산이 없어 영수증 서명자를 확인할 수 없습니다.",
        "source:skip": "원천 API 증빙 없음",
      },
      d: { tx: "정산 tx", payer: "지갑", seller: "판매자", amount: "금액", time: "블록 시각", mandate: "AI 예산", sourceProvider: "원천 출처", sourceHash: "원천 SHA-256", sourceAt: "수집 시각", explorer: "탐색기에서 보기", details: "자세히" },
    }
  : {
      eyebrow: "Budu payment verifier",
      go: "Verify",
      hint: "Paste a Budu verification link or a settlement tx.",
      sample: "Try a real devnet payment →",
      foot1: "Through this page, your browser queries Solana RPC and the company domain directly.",
      rpc: "Change RPC",
      placeholder: "Verification link or tx",
      loading: "Checking…",
      bad: "That isn't a verification link or a tx signature.",
      notfound: "That tx wasn't found on this network. Switch the network.",
      genesis: "The RPC points to a different chain than the selected network.",
      rpcfail: "Couldn't reach the RPC. Try again shortly or change the RPC.",
      stateOk: "✓ Verified",
      stateWarn: "Partly unverified",
      stateFail: "✕ Verification failed",
      signedBy: (n) => `Wallet this domain confirms under the name «${n}»`,
      devnet: "Test network (devnet)",
      error: "Verification stopped. The link may be damaged.",
      wallet: "Wallet",
      failWho: "See the line that doesn't match below.",
      rows: {
        settled: "Settled on-chain",
        payment: "Payment details",
        mandate: "AI budget signature",
        receipt: "Procurement receipt",
        link: "Payment ↔ AI budget",
        scope: "Within the AI budget",
        org: "Company domain",
        source: "Source API evidence",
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
        "payment:extra": "Other instructions ride along with the payment — not a Budu payment.",
        "payment:sig": "This tx isn't the payment the link points to (the seller-reported settlement differs).",
        "mandate:": (x) => `${x.m.agent} · budget ${budget(x.m)} · ${sellers(x.m)}`,
        "mandate:signature": "Bad signature, or not an AI budget document.",
        "mandate:signer": "The wallet that signed the AI budget didn't make this payment.",
        "mandate:skip": "No AI budget in the link.",
        "mandate:browser": "This browser can't verify Ed25519 signatures — open it in a current Chrome, Safari or Firefox.",
        "receipt:": (x) => `${x.r.url} · response SHA-256 ${x.r.sha256.slice(0, 16)}…`,
        "receipt:signature": "Bad signature, or not a receipt document.",
        "receipt:payment": "The receipt points to a different payment.",
        "receipt:terms": "The receipt's amount or seller differs from the chain.",
        "receipt:chain": "The receipt is for another network.",
        "receipt:agent": "Not signed by the AI key the budget names.",
        "receipt:mandate": "The receipt points to a different AI budget.",
        "receipt:skip": "No receipt",
        "receipt:browser": "This browser can't verify Ed25519 signatures.",
        "receipt:signer-unknown": "Matches the chain, but with no AI budget there's no telling who signed it.",
        "link:memo": "The memo the wallet signed carries this AI budget's hash.",
        "link:receipt": "Seller-set memo, so linked by the receipt instead.",
        "link:hash": "The memo's hash doesn't match this AI budget.",
        "link:none": "Nothing links this payment to the AI budget (memo hash or receipt).",
        "link:no-mandate": "The memo carries an AI budget hash — open the verification link to see who signed it.",
        "link:memo-random": "Looks like a payment the wallet made without a budget — a receipt alone doesn't make it one.",
        "link:browser": "Signatures couldn't be checked, so the link wasn't either.",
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
        "scope:skip": "Not a payment with an AI budget",
        "org:": (x) => `${x.org}/.well-known/budu.json lists this wallet as «${x.name}».`,
        "org:wallet": (x) => `${x.org}'s budu.json doesn't list this wallet.`,
        "org:domain": "Not a domain.",
        "org:missing": (x) => `${x.org}/.well-known/budu.json is missing.`,
        "org:format": (x) => `${x.org}'s budu.json is malformed.`,
        "org:unreachable": (x) => `Couldn't reach ${x.org} (no CORS, or offline) — unverified, not wrong.`,
        "org:skip": "No company domain",
        "source:gateway-claimed": (x) =>
          `Agent-signed gateway claim (origin signature/zkTLS not verified) · ${x.se.provider} · SHA-256 ${x.se.source_hash.slice(0, 16)}… · collected ${x.se.collected_at}` +
          (x.se.attestations?.length ? ` · attached proofs(${x.se.attestations.map((a) => a.kind).join(", ")}, unverified)` : ""),
        "source:sample": (x) => `Sample dataset (${x.se.provider}) · SHA-256 ${x.se.source_hash.slice(0, 16)}…`,
        "source:partial-sample": (x) => `Contains sample sub-source (${x.se.provider}) · SHA-256 ${x.se.source_hash.slice(0, 16)}…`,
        "source:not-raw": (x) => `Raw upstream bytes not captured (hashed processed JSON · ${x.se.provider}) · SHA-256 ${x.se.source_hash.slice(0, 16)}…`,
        "source:tx-mismatch": "Meta receipt verify_url doesn't match this settlement tx or network.",
        "source:format": "Malformed source API evidence.",
        "source:receipt": "Procurement receipt failed, so source evidence cannot be trusted.",
        "source:signer-unknown": "Matches this tx, but without an AI budget the receipt signer is unverified.",
        "source:skip": "No source API evidence",
      },
      d: { tx: "Settlement tx", payer: "Wallet", seller: "Seller", amount: "Amount", time: "Block time", mandate: "AI budget", sourceProvider: "Source API", sourceHash: "Source SHA-256", sourceAt: "Collected at", explorer: "View in explorer", details: "Details" },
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
    // 크게 보이는 건 도메인 — 이름은 그 도메인이 스스로 적은 글자라 보조로만.
    head.append(el("p", "who", j.headline.signer.org));
    head.append(el("p", "sub", T.signedBy(j.headline.signer.name)));
  } else {
    head.append(el("p", "who mono", short(j.headline.signer.wallet)));
    head.append(el("p", "sub", T.wallet));
  }
  if (chain.id === V.CHAINS.devnet.id) head.append(el("p", "sub fail", T.devnet));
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
  const se = j.rows.find((r) => r.key === "source" && r.se)?.se;
  if (se) {
    add(T.d.sourceProvider, `${se.provider} (${se.source})`, false);
    add(T.d.sourceHash, se.source_hash, true);
    add(T.d.sourceAt, se.collected_at, false);
  }
  det.append(dl);
  out.replaceChildren(head, ul, det);
}

// 겹친 실행(해시 바뀜·다시 제출)에서 늦게 온 앞 결과가 새 결과를 덮지 않게 — 마지막 호출만 그린다.
let seq = 0;
async function run(input) {
  const link = V.parseLink(input);
  if (!link.tx) return message(T.bad, "fail");
  if (link.broken) return message(T.error, "fail");
  if (link.net) $("net").value = link.net;
  const chain = V.CHAINS[$("net").value];
  const rpcUrl = $("rpc").value.trim() || chain.rpc;
  if (!/^https:\/\//.test(rpcUrl)) return message(T.rpcfail, "fail");
  // 번호는 입력 검사를 지난 뒤에 — 앞에서 돌아간 호출이 진행 중인 실행의 버튼 복구를 막지 않게.
  const my = ++seq;
  const live = () => my === seq;
  $("go").disabled = true;
  message(T.loading);
  try {
    let got;
    try {
      got = await V.fetchTx(chain, rpcUrl, link.tx);
    } catch (e) {
      if (live()) message(e.message === "genesis" ? T.genesis : T.rpcfail, "fail");
      return;
    }
    if (!live()) return;
    if (!got) return message(T.notfound, "fail");
    const tx = V.readTx(got.res, chain);
    const o = link.bundle?.o ? V.normalizeOrg(link.bundle.o) : null;
    const org = o ? await V.fetchOrg(o) : null;
    const j = await V.judge({ tx, chain, finalized: got.finalized, bundle: link.bundle, org });
    if (live()) render(j, tx, chain);
  } catch {
    if (live()) message(T.error, "fail"); // 손상된 링크가 «조회 중…» 에 멈춰 있지 않게
  } finally {
    if (live()) $("go").disabled = false;
  }
}

const SAMPLE_DEVNET_TX = "5uBETEMXneBiEx5Qj29Cg8zoR7cMpVg7WAK3Lag3aApygmCrsV7dGmMWWnwxZirp6jVUKcikt21j3Z2qTSNKGdPW";
const SAMPLE_DEVNET_P = "eyJtIjp7Im1lc3NhZ2UiOiJ7XCJ2XCI6MSxcImtpbmRcIjpcImJ1ZHUubWFuZGF0ZVwiLFwiaWRcIjpcIm0tMTc5NjY3MDk2Ni1iM2I1YWNmNVwiLFwiY2hhaW5faWRcIjoxMDMsXCJmcm9tXCI6XCI3Y1BFa29pY0I0QWRzMVBxWnpKOXhVV25KWmN6VVBDNkpxTnJzTmNFQ29QMVwiLFwic2lnbmVyX3JvbGVcIjpcIndhbGxldFwiLFwiYWdlbnRcIjpcImFudGlncmF2aXR5XCIsXCJhZ2VudF9rZXlcIjpcIjRkeVFHWjRCUnRmYTdBcTZwOXRuUUNURlM2UlhISlBtZGpZSEtTTVBEOW5kXCIsXCJidWRnZXRcIjpcIjEwMDAwMDAwXCIsXCJkYWlseVwiOlwiNTAwMDAwMFwiLFwic2VsbGVyc1wiOltdLFwiZXhwaXJlc19hdFwiOjE3OTg4MzA5NjYsXCJpc3N1ZWRfYXRcIjoxNzk2NjcwOTY2LFwicHJldlwiOlwibS0xNzk2MjMwNTUzLTk5YWU3YmUwXCIsXCJyZXZva2VkXCI6ZmFsc2V9Iiwic2lnbmVyIjoiN2NQRWtvaWNCNEFkczFQcVp6Sjl4VVduSlpjelVQQzZKcU5yc05jRUNvUDEiLCJzaWciOiIzR213d3BDWWJWcDZGdHJ0TFpFdWtIY1hjOEdOZ203WlhUdDdWUThtUExwMmNINTkzVm9KTnp6cHRwSlVhOVRMVDVwTDhITnloRGRjbUF6UHhvZWlCZUNLIn0sInIiOnsibWVzc2FnZSI6IntcInZcIjoxLFwia2luZFwiOlwiYnVkdS5yZWNlaXB0XCIsXCJjaGFpbl9pZFwiOjEwMyxcInBheW1lbnRfc2lnXCI6XCIzR0FlS05Nd2t1bUVoZE1BeXNOVmpjOVBaUTMzSkxMQ1hFZTN1a3hzNTI2bTlvTFlUblJVeU1WcnlyTGdvQ29CZXBVVk5NODFxazNVWUFGZU5wMjQyVEV3XCIsXCJzZXR0bGVfdHhcIjpcIjV1QkVURU1YbmVCaUV4NVFqMjlDZzh6b1I3Y01wVmc3V0FLM0xhZzNhQXB5Z21DcnNWN2RHbU1XV253eFppcnA2alZVS2Npa3QyMWozWjJxVFNOS0dkUFdcIixcInBheV90b1wiOlwiRnUzRVcyNXFKRVFQcG1DdDk3VXFqQnVFWWRra2tmbXhxVk44UlhKeHE2ZWlcIixcImFtb3VudFwiOlwiNjAwMDBcIixcIm1ldGhvZFwiOlwiR0VUXCIsXCJ1cmxcIjpcImh0dHA6Ly8xMjcuMC4wLjE6NDAyMS9idXNhbi1hcnJpdmFsLWJyaWVmXCIsXCJyZWNlaXZlZF9hdFwiOjE3OTY2NzI0ODUsXCJzaGEyNTZcIjpcIjRkNzgxNDliZjJhZWZmZjFjZDJkNGNjMTlkYjRlZDY2YmYyY2RkY2VmMTU4ZjNiZTYyMzk4NGVkN2I5MTA1NWRcIixcImJ5dGVzXCI6MTE0MCxcImNvbnRlbnRfdHlwZVwiOlwiYXBwbGljYXRpb24vanNvblwiLFwiam9iXCI6XCJITU0g6rCA7Jio7Zi4IOu2gOyCsCDsnoXtla0g7KSA67mEXCIsXCJtYW5kYXRlXCI6XCJtLTE3OTY2NzA5NjYtYjNiNWFjZjVcIixcImFnZW50XCI6XCJhbnRpZ3Jhdml0eVwifSIsInNpZ25lciI6IjRkeVFHWjRCUnRmYTdBcTZwOXRuUUNURlM2UlhISlBtZGpZSEtTTVBEOW5kIiwic2lnIjoiMzJMVXM3YkQ3cjFKYkJUWkszRXh3R21WeDdxdTVWQUE2b0FLVHQzdkgxUjJrVVR1VGdnZUVjRms1dVJFUG1QSmtWa2VZZ0Rlbm1kVlpxSEREVmRuYzJLMSJ9LCJvIjoiZGluZ2dpNS5naXRodWIuaW8vYnVkdSIsInMiOiIzR0FlS05Nd2t1bUVoZE1BeXNOVmpjOVBaUTMzSkxMQ1hFZTN1a3hzNTI2bTlvTFlUblJVeU1WcnlyTGdvQ29CZXBVVk5NODFxazNVWUFGZU5wMjQyVEV3In0";

$("f").addEventListener("submit", (e) => {
  e.preventDefault();
  run($("q").value);
});

$("sample").addEventListener("click", () => {
  const hash = `#tx=${SAMPLE_DEVNET_TX}&net=devnet&p=${SAMPLE_DEVNET_P}`;
  $("net").value = "devnet";
  $("rpc").placeholder = rpcDefault();
  history.replaceState(null, "", hash);
  $("q").value = location.href;
  run(hash);
});

// 검증 링크로 열렸으면 바로 검증한다. 주소창의 `#…` 는 서버로 가지 않는다.
function fromHash() {
  if (location.hash.length <= 1) return;
  $("q").value = location.href;
  run(location.href);
}
fromHash();
window.addEventListener("hashchange", fromHash);
