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
        <li>
          <b className={em}>설정 보호</b>: 외부 변경으로 서명된 결제 조건이 완화되거나 보호 설정을 확인할 수 없으면 사용자 승인을
          요구합니다.
        </li>
        <li>
          <b className={em}>이상 거래·주소 경고</b>: 금액을 바꿔 연달아 결제하거나 판매자 주소가 바뀐 경우, 앞뒤 글자만 비슷한 가짜
          주소(주소 오염), 외부 응답이 유도한 연쇄 결제를 감지해 자율 결제를 멈추고 승인 창에 경고합니다.
        </li>
        <li>
          <b className={em}>정산·영수증 검증</b>: 온체인 정산은 블록체인 탐색기에서 확인하고, 지원하는 게이트웨이 영수증은{" "}
          <b className={em}>source_hash</b>·<b className={em}>verify_url</b> 등 가용 증빙을 웹 검증 페이지(dinggi5.github.io/budu)에서
          대조할 수 있습니다.
        </li>
      </ul>,
      <ul className="space-y-2">
        <li><b className={em}>Limits and project budgets</b>: set per-payment limits, daily limits and per-project budgets to block overspending.</li>
        <li><b className={em}>Emergency lock</b>: press the <b className={em}>shield button</b> at the bottom of the left rail to stop every payment at once.</li>
        <li><b className={em}>Pre-sign simulation</b>: simulates x402 payments, vault top-ups and manual sends right before signing and blocks mismatched balance changes.</li>
        <li>
          <b className={em}>Settings protection</b>: if external edits loosen signed payment rules or protected settings cannot be
          verified, Budu requires your explicit approval.
        </li>
        <li>
          <b className={em}>Anomaly and address warnings</b>: stops autonomous payments and warns on rapid amount-varied repeats, changed
          seller addresses, lookalike addresses (address poisoning), and payment links triggered by untrusted external responses.
        </li>
        <li>
          <b className={em}>Settlement and receipt checks</b>: confirm settlement on-chain, and inspect available receipt evidence
          (including gateway <b className={em}>source_hash</b> and <b className={em}>verify_url</b> when provided) at
          dinggi5.github.io/budu.
        </li>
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
          <b className={em}>AI 에이전트 키</b>: <b className={em}>AI 연결</b>에서 안티그래비티, 클로드 코드, 코덱스 등을 등록하면 그 AI만 쓰는 전용 키를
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
          <b className={em}>AI agent key</b>: when you register Antigravity, Claude Code, Codex or another AI in <b className={em}>Connect AI</b>, it gets a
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
          정산 트랜잭션 ID가 기록된 정산 완료 결제는 <b className={em}>결제 내역</b>에서 항목을 펼쳐 <b className={em}>검증 링크 복사</b>로
          무서버 웹 검증기(<b className={em}>dinggi5.github.io/budu</b>)에서 바로 확인할 수 있습니다.
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>원천 API 메타 영수증</b>: 지원하는 부두 게이트웨이 응답에는 출처 기관, 수집 시각, 응답 해시(
            <b className={em}>source_hash</b>)와 1클릭 검증 링크(<b className={em}>verify_url</b>)가 포함될 수 있습니다. 게이트웨이
            해시는 가공·샘플 데이터를 포함할 수 있으며, 웹 검증기는 게이트웨이 보고와 원천 기관 직접 서명 증빙을 구분해 표시합니다.
          </li>
          <li>
            <b className={em}>9항목 독립 검증</b>: 온체인 정산, 결제 형태(<b className={em}>payment shape</b>), AI 예산 서명, 에이전트
            서명 영수증(<b className={em}>agent-signed receipt</b>), 온체인 메모 해시, 예산 범위, 회사 도메인, 원천 API 출처, 비즈니스
            기밀 첨부 중 해당 결제에 존재하는 가용 증빙을 브라우저 안에서 대조합니다(미제공 항목은 건너뜀·미검증으로 표시).
          </li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>
          Expand any settled entry that has a settlement transaction ID in <b className={em}>Payments</b> and copy its verification link to
          inspect it in the serverless web verifier (<b className={em}>dinggi5.github.io/budu</b>).
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>Source API meta-receipt</b>: supported Budu gateway responses may include upstream provider metadata,
            collection timestamp, response <b className={em}>source_hash</b>, and a one-click <b className={em}>verify_url</b>. Gateway
            hashes can cover processed or sample data, and the verifier distinguishes a gateway claim from proof signed directly by the
            upstream provider.
          </li>
          <li>
            <b className={em}>9 independent checks</b>: the chain confirms settlement, and the verifier locally reports the evidence
            available for that payment — on-chain settlement, <b className={em}>payment shape</b>, AI mandate signature,{" "}
            <b className={em}>agent-signed receipt</b>, on-chain memo link, budget scope, company domain, upstream source evidence, and
            optional encrypted business attachment (missing evidence is reported as skipped or unverified).
          </li>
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
          왼쪽 메뉴 아래쪽의 <b className={em}>시드 백업(열쇠 버튼)</b>에서 표시된 복구 문구(<b className={em}>시드 키</b>)의 모든 단어를
          순서대로 종이 등 안전한 곳에 옮겨 적으세요.
        </p>
        <p>
          복구 문구는 자산의 소유를 증명하는 유일한 열쇠이며, 단어를 잃어버리면 지갑을 되찾을 수 없습니다. 팬텀 등 다른 솔라나 지갑에서도
          같은 복구 문구와 동일한 솔라나 파생 경로·계정 인덱스를 사용하면 같은 지갑에 접근할 수 있습니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>
          Open <b className={em}>Seed backup (key icon)</b> near the bottom of the left rail and write down every word shown in your{" "}
          <b className={em}>recovery phrase</b>, in order, somewhere safe offline.
        </p>
        <p>
          Your recovery phrase is the only key to your funds — if you lose it, nobody can recover the wallet. Entering the same recovery
          phrase with the same Solana derivation path and account index in Phantom or another Solana wallet accesses the same account.
        </p>
      </div>,
    ),
  },
];
