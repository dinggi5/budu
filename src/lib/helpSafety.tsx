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
          <b className={em}>정산·영수증 확인</b>: 실제 정산 여부는 솔라나 탐색기에서 확인하고, 영수증에 담긴 출처·검증 기록은 웹 검증
          페이지(dinggi5.github.io/budu)에서 바로 대조할 수 있습니다.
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
          <b className={em}>Settlement and receipt checks</b>: confirm settlement on Solana Explorer, and check the receipt's data-source
          and verification details on the web verification page (dinggi5.github.io/budu).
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
    title: t("영수증과 웹 검증 페이지는 어떻게 확인하나요?", "How do receipts and the web verification page work?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          정산 거래 기록이 남은 정산 완료 결제는 <b className={em}>결제 내역</b>에서 항목을 펼쳐 <b className={em}>열기</b>를 누르거나{" "}
          <b className={em}>검증 링크 복사</b>로 주소를 공유해, 별도 로그인이나 부두 중계 서버 없이 브라우저의{" "}
          <b className={em}>웹 검증 페이지(dinggi5.github.io/budu)</b>에서 바로 확인할 수 있습니다. (정산·도메인 확인을 위해 솔라나
          네트워크와 회사 도메인만 조회하며, 영수증 내용과 복호화 비밀키는 브라우저 밖으로 나가지 않습니다.)
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>데이터 출처 영수증</b>: 지원하는 부두 게이트웨이 결제에는 어느 기관 데이터인지, 언제 받아 왔는지, 데이터가
            중간에 바뀌지 않았는지 대조하는 확인값과 검증 링크가 함께 담깁니다. 가공·샘플 데이터 여부와 게이트웨이 보고 항목인지 여부를
            웹 검증 페이지에서 구분해 보여 줍니다(원천 기관 자체 서명 증빙은 미확인으로 별도 표시).
          </li>
          <li>
            <b className={em}>9가지 항목 한눈에 확인</b>: 실제 솔라나 정산 여부, 결제 금액·수취인 일치, AI 예산 승인 기록, AI 요청
            영수증, 거래 메모 일치, 예산 범위 준수, 회사 도메인 인증, 데이터 출처, 비공개 업무 첨부 등 해당 결제에 담긴 증빙 항목을
            브라우저 안에서 바로 대조합니다. 첨부되지 않은 항목은 건너뜀·미확인으로 표시됩니다.
          </li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>
          For any settled payment with a recorded settlement transaction, expand it in <b className={em}>Payments</b> and click{" "}
          <b className={em}>Open</b> — or use <b className={em}>Copy verification link</b> to share it — to inspect it in your browser on
          the <b className={em}>web verification page (dinggi5.github.io/budu)</b> with no sign-in or Budu backend. (The page only queries
          Solana RPC and, when present, the company domain; the receipt bundle and any decryption key never leave your browser.)
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>Data-source receipt</b>: supported Budu gateway payments can include the upstream agency name, collection
            time, a tamper-check fingerprint, and a direct verification link. The verification page clearly distinguishes gateway-reported
            records (including processed or sample data) from attached upstream origin proofs, which are marked separately as unverified.
          </li>
          <li>
            <b className={em}>9 independent checks</b>: directly in your browser, the page checks every proof attached to that payment —
            on-chain settlement, recipient and amount match, signed AI budget approval, AI request receipt, on-chain memo match, budget
            limits, verified company domain, data source details, and any encrypted business note (items not attached are shown as skipped
            or unverified).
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
