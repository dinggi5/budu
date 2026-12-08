// 도움말 콘텐츠 — 시작하기 · 입금과 결제 섹션 및 전체 목록 조합.
// 안전·통제 섹션은 helpSafety.tsx, 비즈니스 섹션은 helpBusiness.tsx 에 분리했다(400줄 제한 유지).

import type React from "react";
import { t } from "./i18n";
import { BUSINESS_HELP_SECTIONS } from "./helpBusiness";
import { SAFETY_HELP_SECTIONS } from "./helpSafety";

/** 배포 문서·정확한 설정값이 있는 곳. 공개 저장소라 누구나 열린다. */
export const GITHUB_URL = "https://github.com/dinggi5/budu";

export type HelpGroupId = "start" | "pay" | "safety" | "business";

export type HelpGroup = {
  id: HelpGroupId;
  title: string;
};

export const HELP_GROUPS: HelpGroup[] = [
  { id: "start", title: t("시작하기", "Getting started") },
  { id: "pay", title: t("입금과 결제", "Funding & payments") },
  { id: "safety", title: t("안전과 통제", "Safety & controls") },
  { id: "business", title: t("비즈니스", "Business") },
];

export type HelpSection = {
  id: string;
  group: HelpGroupId;
  title: string;
  body: React.ReactNode;
};

const em = "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]";

const CORE_HELP_SECTIONS: HelpSection[] = [
  {
    id: "what",
    group: "start",
    title: t("부두가 뭐예요?", "What is Budu?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          부두는 안티그래비티(Google · Gemini), 클로드 코드, 코덱스 같은 AI가 <b className={em}>무역·항만 데이터</b>를 x402로 필요할 때마다 자동
          요청할 수 있게 해 주는 <b className={em}>AI 에이전트 전용 솔라나 지갑</b>입니다.
        </p>
        <p>개인키는 내 기기 안의 지갑에만 두고, AI는 정해진 예산과 한도 안에서만 결제를 요청하도록 통제합니다.</p>
      </div>,
      <div className="space-y-2.5">
        <p>
          Budu is <b className={em}>a Solana wallet made for AI agents</b>. It lets AIs like Antigravity (Google · Gemini), Claude Code and Codex request{" "}
          <b className={em}>port and trade data</b> automatically, whenever they need it, using x402.
        </p>
        <p>Your private key stays inside the wallet on your device, and the AI can only request payments within the budgets and limits you set.</p>
      </div>,
    ),
  },
  {
    id: "uses",
    group: "start",
    title: t("부두로 뭘 할 수 있나요?", "What can I do with Budu?"),
    body: t(
      <ul className="space-y-2">
        <li>
          <b className={em}>입항 준비 보고서</b>: AI에게 «오슬로호 12월 18일 부산 입항 준비해»라고 하면 파고·조석·선박운항 데이터를 사서
          입항 창과 대기 예상을 정리합니다.
        </li>
        <li>
          <b className={em}>실시간 기상·항만 확인</b>: 기상청 파고, 국립해양조사원 조석, 해양수산부 선박운항정보를 필요할 때 한 건씩
          호출합니다.
        </li>
        <li>
          <b className={em}>결제 증빙과 회계 전표</b>: 블록체인 결제 기록과 영수증이 남아, 항차·B/L별 정산서(인쇄용 HTML · 부두 표준 CSV)와
          더존·QuickBooks·CargoWise 중 원하는 형식의 전표로 내보내고 웹 검증 페이지(dinggi5.github.io/budu)에서 결제 기록을 확인할 수 있습니다.
        </li>
        <li>
          <b className={em}>다른 x402 판매자</b>: 개방형 x402 표준을 따르므로 외부 x402 판매자가 늘어날수록 별도 연동 없이 바로 결제할 수
          있습니다.
        </li>
      </ul>,
      <ul className="space-y-2">
        <li>
          <b className={em}>Port-call report</b>: tell the AI «prepare the Oslo's Busan arrival on December 18» and it buys wave, tide and
          vessel-traffic data and lays out the arrival window and wait estimate.
        </li>
        <li>
          <b className={em}>Live weather and port data</b>: call KMA wave height, KHOA tides and MOF vessel traffic one request at a time
          whenever needed.
        </li>
        <li>
          <b className={em}>Receipts and ERP vouchers</b>: on-chain payment records and receipts are kept for voyage/B/L statements
          (printable HTML and Budu standard CSV), your choice of Douzone, QuickBooks or CargoWise voucher format, and verification on the
          web verification page (dinggi5.github.io/budu).
        </li>
        <li>
          <b className={em}>Other x402 sellers</b>: because Budu follows the open x402 standard, it works with new x402 sellers without
          extra integration.
        </li>
      </ul>,
    ),
  },
  {
    id: "x402",
    group: "start",
    title: t("x402가 뭐예요?", "What is x402?"),
    body: t(
      <div className="space-y-2.5">
        <p>x402는 회원가입이나 월정액 구독 없이, 필요한 데이터를 부를 때마다 건당 결제하는 개방형 웹 표준입니다.</p>
        <p>
          AI가 데이터를 요청하면 서버가 «이 요청은 0.01 USDC입니다(HTTP 402)»라고 답하고, AI는 부두 지갑으로 금액을 결제한 뒤 데이터를
          받아 옵니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>x402 is an open web standard for paying per request, with no sign-up or monthly subscription.</p>
        <p>
          When an AI asks for data, the server replies «this request costs 0.01 USDC (HTTP 402)», and the AI pays through Budu and gets
          the data back.
        </p>
      </div>,
    ),
  },
  {
    id: "directory",
    group: "start",
    title: t("데이터 디렉터리와 수수료는 어떻게 되나요?", "How do the data directory and fees work?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          왼쪽 메뉴 <b className={em}>데이터 구매처</b>에서 AI가 호출할 수 있는 무역·항만 데이터 공급사와 건당 단가,{" "}
          <b className={em}>성공 후 정산(Pay-on-Success)</b> 지원 여부를 확인하고 <b className={em}>자동 승인 허용</b> 버튼으로 한도 내
          자동 결제 목록에 넣거나 해제할 수 있습니다.
        </p>
        <p>
          외부 데이터 공급사는 등록 파일(JSON)을 불러와 로컬에서 바로 추가할 수 있으며, 목록에 추가하거나 화면을 열어도 앱이 외부 서버로
          자동 연결하거나 결제하지 않습니다.
        </p>
        <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>구매자 추가 수수료 0원 · 로컬 등록 무료</b>: 부두 지갑이 구매자에게 붙이는 추가 수수료는 없으며, 로컬
            등록 파일(JSON)로 외부 공급사를 내 목록에 추가하는 것도 무료입니다(부두 게이트웨이를 거치지 않고 직접 연결하는 외부 공급사에는
            부두 중계 수수료가 붙지 않습니다). 실제 청구 금액은 결제할 때 지갑이 한도와 사전 확인으로 다시 검증합니다(외부 공급사 단가는
            공급사 신고값 기준).
          </li>
          <li>
            <b className={em}>민간 데이터 파트너 중계(연동)</b>: 부두 x402 게이트웨이를 통해 민간 API를 중계 연동할 때는 초기 연동비가
            무료이며, 결제가 실제로 성사될 때만 기본 10%(파트너별 예외율 가능) 중계 수수료가 적용됩니다. 회사 도메인(
            <b className={em}>/.well-known/budu.json</b>) 인증을 완료하면 첫 <b className={em}>100 USDC</b>(최대 90일)까지 수수료 0%가
            적용됩니다.
          </li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>
          Open <b className={em}>Data sources</b> in the left rail to browse port and trade data providers, per-call USDC prices, and{" "}
          <b className={em}>Pay-on-Success</b> support, then use <b className={em}>Allow auto-approve</b> to add or remove them from your
          auto-approve list within your limits.
        </p>
        <p>
          You can add external providers locally from a registration file (JSON); adding a provider or opening the directory never connects
          to external servers or triggers payments automatically.
        </p>
        <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>0 extra buyer fees · free local registration</b>: Budu adds no buyer surcharge, and registering an external
            provider locally via JSON is free (direct calls to third-party servers outside Budu gateways incur no Budu mediation fee). Your
            wallet always verifies the final amount against your limits and pre-sign check on each live x402 request (partner prices in the
            directory are self-reported).
          </li>
          <li>
            <b className={em}>Private data partner mediation</b>: onboarding private APIs through the Budu x402 gateway has no upfront
            setup fee; a default 10% mediation fee (with optional partner overrides) applies only to settled calls. Domain-verified partners
            (<b className={em}>/.well-known/budu.json</b>) pay 0% on their first <b className={em}>100 USDC</b> (up to 90 days).
          </li>
        </ul>
      </div>,
    ),
  },
  {
    id: "cost",
    group: "start",
    title: t("비용은 얼마나 드나요?", "How much does it cost?"),
    body: t(
      <div className="space-y-3">
        <p>
          부두 부산항 게이트웨이 기준(공공 원본 파고·조석·혼잡 3종 무료, 가공 입항 판단 브리핑 0.06 USDC)과 응답 캐시(파고 30분 · 조석
          12시간 · 혼잡·브리핑 15분) 예시입니다.
        </p>
        <p>
          유효 시간 안의 동일 지갑·에이전트 중복 호출은 캐시로 <b className={em}>0 USDC</b> 응답하며(조석·자정 경계에서는 캐시가 짧아질 수
          있음), 부두 게이트웨이에서는 원천 API 장애나 시간 초과가 나면 정산하지 않아 비용이 빠지지 않습니다. 판매자마다 가격과 캐시 시간은
          다릅니다.
        </p>
        <table className="w-full num">
          <tbody className="[&_td]:py-1.5 [&_td:last-child]:text-right">
            <tr><td>공공 원본 3종 (파고·조석·혼잡)</td><td>0 USDC (무료)</td></tr>
            <tr><td>가공 입항 판단 브리핑 1건</td><td>0.06 USDC</td></tr>
            <tr><td>5분마다 브리핑 감시 (15분 캐시 기준)</td><td>하루 약 5.8 USDC</td></tr>
            <tr><td>20척 동시 감시 (동일 에이전트 공통 브리핑)</td><td>하루 약 5.8 USDC (중복 0 USDC)</td></tr>
          </tbody>
        </table>
      </div>,
      <div className="space-y-3">
        <p>
          Examples at Budu Busan Port Gateway prices (public raw wave, tide, and congestion free; processed arrival decision brief 0.06 USDC)
          with response caching (waves 30m, tides 12h, congestion and brief 15m).
        </p>
        <p>
          Repeat calls from the same wallet and agent within the cache window return for <b className={em}>0 USDC</b> (the window may shorten
          near tide or midnight boundaries), and on Budu gateways upstream failures or timeouts are never settled. Prices and cache windows vary
          by seller.
        </p>
        <table className="w-full num">
          <tbody className="[&_td]:py-1.5 [&_td:last-child]:text-right">
            <tr><td>Public raw feeds (wave, tide, congestion)</td><td>0 USDC (Free)</td></tr>
            <tr><td>One processed arrival brief</td><td>0.06 USDC</td></tr>
            <tr><td>Watching brief every 5 min (15m cache est.)</td><td>about 5.8 USDC a day</td></tr>
            <tr><td>Watching 20 ships (same agent, shared brief)</td><td>about 5.8 USDC a day (0 for repeats)</td></tr>
          </tbody>
        </table>
      </div>,
    ),
  },
  {
    id: "fund",
    group: "pay",
    title: t("AI한테 돈은 어떻게 주나요?", "How do I give the AI money?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          AI가 결제에 쓸 <b className={em}>USDC</b>를 지갑에 채워야 합니다. 홈 화면의 <b className={em}>받기</b> 버튼을 누르면 지갑
          주소와 QR 코드가 나옵니다.
        </p>
        <p>
          거래소나 다른 지갑에서 보낼 때는 네트워크를 반드시 <b className={em}>솔라나</b>로 골라야 합니다. 회사 공금으로 운용할 때는
          비즈니스 모드의 <b className={em}>회사 금고</b>에서 한도만큼 충전할 수도 있습니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>
          Fill the wallet with <b className={em}>USDC</b> so the AI can pay. Press <b className={em}>Receive</b> on Home to see the wallet
          address and QR code.
        </p>
        <p>
          When sending from an exchange or another wallet, always pick the <b className={em}>Solana</b> network. For company funds, you
          can also top up within a spending limit from your <b className={em}>Company vault</b> in Business mode.
        </p>
      </div>,
    ),
  },
  {
    id: "flow",
    group: "pay",
    title: t("결제는 어떻게 진행되나요?", "How does a payment go?"),
    body: t(
      <ol className="space-y-1.5 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
        <li>AI가 데이터를 요청하면 판매자가 x402 결제 조건을 돌려줍니다.</li>
        <li>
          부두가 한도·설정을 확인하고 승인 창을 열며, 승인 창 안에서 <b className={em}>예상 잔액 변화 시뮬레이션</b>을 미리 보여 줍니다.
        </li>
        <li>사용자가 비밀번호로 승인합니다. 한도 내 소액은 설정에서 자동 승인을 켤 수도 있습니다.</li>
        <li>지갑이 서명 직전에 트랜잭션을 직접 조립·재시뮬레이션해 검증한 뒤 서명합니다. AI는 개인키와 비밀번호를 보지 못합니다.</li>
        <li>
          부두 게이트웨이는 업스트림 정상 응답과 스키마를 확인한 뒤에만 정산(<b className={em}>성공 후 정산</b>)합니다. 4단계 진행 상태와
          영수증은 앱의 <b className={em}>결제 내역</b>에서, 정산 트랜잭션은 솔라나 탐색기에서 확인할 수 있습니다.
        </li>
      </ol>,
      <ol className="space-y-1.5 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
        <li>The AI requests data and the seller replies with x402 payment terms.</li>
        <li>
          Budu checks limits and settings, opens the approval window, and loads a <b className={em}>balance-change simulation preview</b> inside it.
        </li>
        <li>You approve with your password (when required). You can also turn on automatic approval for small payments in Settings.</li>
        <li>Right before signing, the wallet builds, re-simulates, and verifies the transaction locally. The AI never sees your private key or password.</li>
        <li>
          Budu gateways settle only after validating upstream data (<b className={em}>Pay-on-Success</b>). Check the 4-step status and
          receipt in <b className={em}>Payments</b>, and the settlement transaction in Solana Explorer.
        </li>
      </ol>,
    ),
  },
  {
    id: "sol",
    group: "pay",
    title: t("결제에 SOL이 필요한가요?", "Do I need SOL to pay?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          AI의 <b className={em}>x402 결제에는 SOL이 없어도 됩니다.</b> 네트워크 수수료는 판매자 쪽(페이실리테이터)이 대신 냅니다.
        </p>
        <p>
          다만 사람이 직접 <b className={em}>보내기</b>로 토큰을 옮기거나 <b className={em}>회사 금고에서 충전</b>할 때는 네트워크
          수수료용 소량의 SOL이 필요합니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>
          <b className={em}>You don't need SOL for AI x402 payments.</b> The seller's facilitator pays the network fee.
        </p>
        <p>
          You only need a small amount of SOL when you manually <b className={em}>Send</b> tokens yourself or{" "}
          <b className={em}>top up from a Company vault</b>.
        </p>
      </div>,
    ),
  },
  {
    id: "priority-fee",
    group: "pay",
    title: t("우선순위 수수료가 뭔가요?", "What is a priority fee?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          솔라나 네트워크가 혼잡할 때 사람이 직접 보내는 송금이 밀리지 않도록 <b className={em}>소량의 SOL 수수료를 조금 더 얹어 우선
          처리</b>를 요청하는 설정입니다.
        </p>
        <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li><b className={em}>없음</b>: 기본 수수료만 냅니다. 평소에는 이 상태로 충분합니다.</li>
          <li><b className={em}>보통 · 빠름</b>: 메인넷이 붐빌 때 거래가 제때 확정되도록 소량의 추가 수수료를 붙입니다.</li>
        </ul>
        <p>
          AI의 <b className={em}>x402 결제에는 적용되지 않으며</b>(판매자 쪽 페이실리테이터가 부담), <b className={em}>보내기</b> 화면에서
          서명 직전에 예상 수수료를 다시 보여 줍니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>
          When Solana is busy, a priority fee adds a <b className={em}>small extra SOL tip</b> so your manual sends confirm promptly instead
          of stalling.
        </p>
        <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li><b className={em}>Off</b>: pays only the base fee. Fine for normal conditions.</li>
          <li><b className={em}>Normal · Fast</b>: adds a small tip during mainnet congestion so transfers clear reliably.</li>
        </ul>
        <p>
          It <b className={em}>does not apply to AI x402 payments</b> (the seller's facilitator pays those fees), and the{" "}
          <b className={em}>Send</b> screen shows the estimated network fee before you sign.
        </p>
      </div>,
    ),
  },
];

export const HELP_SECTIONS: HelpSection[] = [
  ...CORE_HELP_SECTIONS,
  ...SAFETY_HELP_SECTIONS,
  ...BUSINESS_HELP_SECTIONS,
];
