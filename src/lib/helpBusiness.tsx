// 도움말 비즈니스·금고·신원 섹션 — helpContent.tsx 에서 분리(400줄 제한 유지).

import { t } from "./i18n";
import type { HelpSection } from "./helpContent";

const em = "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]";

export const BUSINESS_HELP_SECTIONS: HelpSection[] = [
  {
    id: "vault",
    title: t("회사 금고와 비즈니스 모드", "Company vault & Business mode"),
    body: t(
      <div className="space-y-3">
        <p>
          회사 자금을 <b className={em}>Squads 멀티시그 금고</b>에 보관하고, 정해진 지출 한도 안에서만 이 부두 지갑으로
          USDC를 충전해 AI 결제에 쓰는 기능입니다.
        </p>
        <div className="space-y-1.5">
          <p className={em}><b>Tangem · Ledger · Phantom 같은 기존 지갑은 어떻게 쓰나요?</b></p>
          <p>
            기존 지갑 자체가 금고가 되는 것이 아니라, Squads 금고를 만들고 승인할 때 쓰는 <b className={em}>도장(서명자)</b> 역할을
            합니다.
          </p>
          <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li>
              <b className={em}>Tangem (카드형 콜드월렛)</b> — Squads(app.squads.so)에서 <b className={em}>WalletConnect(QR)</b>로
              Tangem 앱을 연결한 뒤, 카드를 태그해 승인합니다.
            </li>
            <li>
              <b className={em}>Ledger · Trezor (USB 콜드월렛)</b> — PC에 연결해 하드웨어 지갑 메뉴로 서명합니다.
            </li>
            <li>
              <b className={em}>Phantom · Solflare</b> — 브라우저 확장이나 모바일 앱으로 바로 연결합니다.
            </li>
          </ul>
          <p>
            Squads에서 담당자 지갑들을 서명자로 등록하고 승인 조건(예: <b className={em}>3명 중 2명 승인</b>)을 정하면 솔라나 체인 위에
            새 회사 금고 주소가 만들어집니다. 회사 USDC는 개인 지갑이 아니라 이 금고 주소로 입금해 보관합니다.
          </p>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>부두 지갑 연결 순서</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>Squads에서 회사 금고를 만들고, 기존 지갑(Tangem 등)에서 <b className={em}>금고 입금 주소(Vault)</b>로 USDC를 입금합니다.</li>
            <li>
              Squads의 <b className={em}>Spending Limits(지출 한도)</b>에서 USDC 한도를 만들고, Member에 이 부두 지갑 주소를
              등록합니다.
            </li>
            <li>
              왼쪽 메뉴의 <b className={em}>비즈니스</b> 화면에서 비즈니스 모드로 전환한 뒤, Squads 설정의{" "}
              <b className={em}>멀티시그 주소(Multisig PDA)</b>를 넣고 «한도 찾기» → «금고 연결»을 누릅니다.
            </li>
            <li>
              연결 후에는 부두 홈·비즈니스 화면에서 한도 내로 바로 USDC를 충전할 수 있고, 큰돈 이동이나 서명자 변경은 Squads에서 다중 승인으로
              안전하게 관리됩니다. (충전 수수료용 소량 SOL 필요)
            </li>
          </ol>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>언제 쓰면 좋은가요?</b></p>
          <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li>
              <b className={em}>개인 · 소규모 팀</b> — 다중 승인이 필요 없다면 비즈니스 모드 없이 기존 지갑(Tangem·Phantom 등)에서 부두
              지갑으로 필요한 만큼 직접 입금해 사용하면 됩니다.
            </li>
            <li>
              <b className={em}>여러 명이 회사 공금을 관리하는 경우</b> — 처음 한 번만 Squads 금고와 지출 한도를 연결해 두면, 평소에는
              콜드월렛을 꺼내지 않고도 부두에서 버튼 한 번으로 한도만큼 충전해 쓸 수 있습니다.
            </li>
            <li>
              <b className={em}>운용 팁</b> — 거래소·거래처에서 회사 USDC를 Squads 금고 주소로 바로 입금하고, Tangem·Ledger 같은 기존
              지갑에는 USDC를 둘 필요 없이 서명 수수료용 소량의 SOL만 넣어 순수 «회사 인감도장(서명 키)»으로만 활용할 수 있습니다.
            </li>
          </ul>
        </div>
      </div>,
      <div className="space-y-3">
        <p>
          Keep company funds in a <b className={em}>Squads multisig vault</b> and top up this Budu wallet with USDC only within a set
          spending limit for AI payments.
        </p>
        <div className="space-y-1.5">
          <p className={em}><b>How do existing wallets like Tangem, Ledger, or Phantom fit in?</b></p>
          <p>
            Your existing wallet isn't the vault itself — it acts as a <b className={em}>signer key</b> used to create and approve actions
            on the Squads vault.
          </p>
          <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li>
              <b className={em}>Tangem (card cold wallet)</b> — connect the Tangem app on app.squads.so via{" "}
              <b className={em}>WalletConnect (QR)</b>, then tap the card to approve.
            </li>
            <li>
              <b className={em}>Ledger · Trezor (USB cold wallet)</b> — plug into your PC and sign through the hardware wallet menu.
            </li>
            <li>
              <b className={em}>Phantom · Solflare</b> — connect directly via browser extension or mobile app.
            </li>
          </ul>
          <p>
            Once you add team wallets as signers in Squads and set a threshold (e.g. <b className={em}>2 of 3</b>), Solana creates a new
            company vault address. Deposit company USDC into that vault address, not personal wallets.
          </p>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>Connecting to Budu</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>
              Create a company vault in Squads and deposit USDC to its <b className={em}>Vault deposit address</b> from an existing wallet
              (e.g. Tangem).
            </li>
            <li>In Squads <b className={em}>Spending Limits</b>, add a USDC limit with this Budu wallet address as Member.</li>
            <li>
              Open the <b className={em}>Business</b> tab in the left rail and switch to Business mode, then paste the Squads{" "}
              <b className={em}>Multisig address (Multisig PDA)</b> and click «Find limits» → «Connect vault».
            </li>
            <li>
              Once connected, top up USDC anytime within the limit from Home or Business, while large moves and signer changes stay
              protected by multisig approvals in Squads. (A small amount of SOL is needed for top-up fees.)
            </li>
          </ol>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>When is it useful?</b></p>
          <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li>
              <b className={em}>Individuals &amp; small teams</b> — if you don't need multisig approvals, skip Business mode and simply send
              USDC directly from Tangem or Phantom into your Budu wallet as needed.
            </li>
            <li>
              <b className={em}>Teams managing shared company funds</b> — link a Squads vault and spending limit once, then top up within the
              limit with one click without pulling out cold wallets every day.
            </li>
            <li>
              <b className={em}>Best practice</b> — deposit company USDC directly from exchanges or counterparties to the Squads vault
              address, and keep only a tiny amount of SOL for signing fees on Tangem or Ledger so they act purely as company signing keys.
            </li>
          </ul>
        </div>
      </div>,
    ),
  },
  {
    id: "identity",
    title: t("회사 신원 (도메인 인증)", "Company identity (domain verification)"),
    body: t(
      <div className="space-y-2.5">
        <p>
          회사 도메인에 인증 파일(<b className={em}>budu.json</b>)을 올려 두어, 거래하는 지갑이 실제 그 회사 지갑임을 증명합니다.
        </p>
        <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            왼쪽 메뉴 <b className={em}>비즈니스 → 회사 신원</b>에 회사 도메인(예: <b className={em}>haeun.co.kr</b>)과 회사 이름을 입력하고
            저장합니다.
          </li>
          <li>
            저장하면 아래에 짧은 인증 파일(<b className={em}>budu.json</b>)과 올릴 주소(<b className={em}>/.well-known/budu.json</b>)가
            자동으로 만들어집니다.
          </li>
          <li>
            이 파일을 실제 회사 홈페이지 서버에 올려 두면, 영수증 검증 페이지가 도메인을 직접 확인해 «이 회사가 확인한 결제»로 표시합니다.
          </li>
        </ol>
      </div>,
      <div className="space-y-2.5">
        <p>
          Host a verification file (<b className={em}>budu.json</b>) on your company domain to prove that the wallet making payments
          belongs to your company.
        </p>
        <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            Enter your company domain (e.g. <b className={em}>haeun.co.kr</b>) and name in the left-rail{" "}
            <b className={em}>Business → Company identity</b> section and save.
          </li>
          <li>
            Budu generates a small verification file (<b className={em}>budu.json</b>) and the exact path (
            <b className={em}>/.well-known/budu.json</b>) to host it at.
          </li>
          <li>
            Once uploaded to your company web server, the receipt verifier checks that file and displays your verified company identity.
          </li>
        </ol>
      </div>,
    ),
  },
];
