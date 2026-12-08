// 도움말 안전·통제·영수증 검증·백업 섹션 — helpContent.tsx 에서 분리(400줄 제한 유지).

import { t } from "./i18n";
import type { HelpSection } from "./helpContent";

const em = "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]";

export const SAFETY_HELP_SECTIONS: HelpSection[] = [
  {
    id: "safety",
    group: "safety",
    title: t("어떤 보호 장치가 있나요?", "How are payments protected?"),
    body: t(
      <ul className="space-y-2">
        <li><b className={em}>한도와 프로젝트 예산</b>: 건당 한도, 하루 한도, 프로젝트별 예산을 정해 두고 넘는 결제를 자동으로 막습니다.</li>
        <li><b className={em}>긴급 잠금</b>: 왼쪽 메뉴 아래쪽의 <b className={em}>방패 버튼</b>을 누르면 모든 결제를 즉시 멈춥니다.</li>
        <li><b className={em}>서명 전 시뮬레이션</b>: x402 결제, 금고 충전, 직접 송금 모두 서명 직전 실제 잔액 변화를 확인해 어긋나면 서명을 막습니다.</li>
        <li><b className={em}>설정 보호</b>: 앱 밖에서 한도, 거래처 주소록, AI 키 설정을 몰래 바꾸면 변조를 감지해 자율 결제를 즉시 중단합니다.</li>
        <li><b className={em}>이상 거래·주소 경고</b>: 금액을 바꿔 연달아 결제하거나 판매자 주소가 바뀐 경우, 앞뒤 글자만 비슷한 가짜 주소(주소 오염), 외부 응답이 유도한 연쇄 결제를 감지해 자율 결제를 멈추고 승인 창에 경고합니다.</li>
        <li><b className={em}>정산·영수증 검증</b>: 서명한 결제와 데이터 원문 해시는 블록체인 내역과 웹 검증 페이지(dinggi5.github.io/budu)에서 직접 확인할 수 있습니다.</li>
      </ul>,
      <ul className="space-y-2">
        <li><b className={em}>Limits and project budgets</b>: set per-payment limits, daily limits and per-project budgets to block overspending.</li>
        <li><b className={em}>Emergency lock</b>: press the <b className={em}>shield button</b> at the bottom of the left rail to stop every payment at once.</li>
        <li><b className={em}>Pre-sign simulation</b>: simulates x402 payments, vault top-ups and manual sends right before signing and blocks mismatched balance changes.</li>
        <li><b className={em}>Settings protection</b>: detects external edits to limits, contacts or AI keys and stops autonomous payments immediately.</li>
        <li><b className={em}>Anomaly and address warnings</b>: stops autonomous payments and warns on rapid amount-varied repeats, changed seller addresses, lookalike addresses (address poisoning), and payment links triggered by untrusted external responses.</li>
        <li><b className={em}>Settlement and receipt checks</b>: verify every signed payment and response hash on-chain or via dinggi5.github.io/budu.</li>
      </ul>,
    ),
  },
  {
    id: "agents",
    group: "safety",
    title: t("AI 키와 예산은 뭔가요?", "What are AI keys and budgets?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          <b className={em}>AI 에이전트 키</b>: <b className={em}>AI 연결</b>에서 클로드나 코덱스 등을 등록하면 그 AI만 쓰는 전용 키를
          하나 발급합니다. AI가 보내는 결제 요청에는 이 키의 서명이 붙고, 부두 지갑은 서명을 통해 어느 AI의 요청인지 가립니다. 실제 결제
          서명은 지갑 키로만 이뤄집니다. <b className={em}>키 회수</b>를 누르면 해당 AI는 다시 등록할 때까지 매 결제마다 승인을 받아야
          합니다.
        </p>
        <p>
          <b className={em}>AI 예산</b>: AI마다 쓸 수 있는 예산을 정해 두는 설정입니다. 총 예산·하루 한도·허용 판매자·기간을 정하고 지갑
          비밀번호로 서명합니다. AI 예산을 넘어선 결제는 자동으로 막으며, AI 예산이 없는 AI는 지갑 기본 한도 안에서 결제합니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>
          <b className={em}>AI agent key</b>: when you register Claude, Codex or another AI in <b className={em}>Connect AI</b>, it gets a
          dedicated key. Each payment request carries that key's signature so Budu knows which AI asked, while the payment itself is signed
          only by the wallet key. Press <b className={em}>Revoke key</b> and that AI must ask for approval on every payment until
          re-registered.
        </p>
        <p>
          <b className={em}>AI budget (mandate)</b>: sets a total budget, daily limit, allowed sellers and period for each AI, signed with
          your wallet password. Payments beyond the budget are blocked automatically; an AI without one uses the wallet's default limits.
        </p>
      </div>,
    ),
  },
  {
    id: "receipt-verify",
    group: "safety",
    title: t("영수증과 웹 검증기는 어떻게 확인하나요?", "How do receipts and the web verifier work?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          정산이 끝난 결제는 <b className={em}>결제 내역</b>에서 항목을 펼쳐 <b className={em}>검증 링크 복사</b>로 무서버 웹 검증기(
          <b className={em}>dinggi5.github.io/budu</b>)에서 바로 확인할 수 있습니다.
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li><b className={em}>원천 API 메타 영수증</b>: 부두 게이트웨이 응답에는 출처 기관, 수집 시각, 원문 해시(<b className={em}>source_hash</b>)와 1클릭 검증 링크(<b className={em}>verify_url</b>)가 함께 기록됩니다.</li>
          <li><b className={em}>9항목 독립 검증</b>: 온체인 정산, 지갑 서명, AI 예산 서명, 조달 영수증 SHA-256, 온체인 메모 해시, 예산 범위, 회사 도메인, 원천 API 출처, 비즈니스 기밀 첨부까지 브라우저 안에서 직접 대조합니다.</li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>
          Expand any settled entry in <b className={em}>Payments</b> and copy its verification link to inspect it in the serverless web
          verifier (<b className={em}>dinggi5.github.io/budu</b>).
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li><b className={em}>Source API meta-receipt</b>: Budu gateway responses attach upstream provider metadata, collection timestamp, raw <b className={em}>source_hash</b>, and a one-click <b className={em}>verify_url</b>.</li>
          <li><b className={em}>9 independent checks</b>: verifies on-chain settlement, wallet signature, AI mandate signature, receipt SHA-256, on-chain memo link, budget scope, company domain, upstream source evidence, and optional encrypted business attachment locally in the browser.</li>
        </ul>
      </div>,
    ),
  },
  {
    id: "backup",
    group: "safety",
    title: t("시드 백업은 어떻게 하나요?", "How do I back up my seed?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          왼쪽 메뉴 아래쪽의 <b className={em}>시드 백업(열쇠 버튼)</b>에서 12개 단어로 된 <b className={em}>시드 키</b>를 확인하고 종이
          등 안전한 곳에 옮겨 적습니다.
        </p>
        <p>
          시드 키는 자산의 소유를 증명하는 유일한 열쇠이며, 단어를 잃어버리면 지갑을 되찾을 수 없습니다. 팬텀 등 다른 솔라나 지갑에 같은
          시드 키를 넣어도 동일한 지갑에 접근할 수 있습니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>
          Open <b className={em}>Seed backup (key icon)</b> near the bottom of the left rail to view your 12-word{" "}
          <b className={em}>recovery phrase</b> and write it down somewhere safe offline.
        </p>
        <p>
          Your recovery phrase is the only key to your funds — if you lose it, nobody can recover the wallet. Entering the same 12 words in
          Phantom or another Solana wallet accesses the same accounts.
        </p>
      </div>,
    ),
  },
];
