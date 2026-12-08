// 도움말 비즈니스·금고·신원·기밀 보호·무역 경비 정산서 섹션 — helpContent.tsx 에서 분리(400줄 제한 유지).

import { t } from "./i18n";
import type { HelpSection } from "./helpContent";

const em = "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]";

export const BUSINESS_HELP_SECTIONS: HelpSection[] = [
  {
    id: "vault",
    group: "business",
    title: t("회사 금고는 어떻게 쓰나요?", "How do I use a company vault?"),
    body: t(
      <div className="space-y-3">
        <p>
          회사 자금을 <b className={em}>Squads 멀티시그 금고</b>에 보관하고, 정해진 지출 한도 안에서만 이 부두 지갑으로
          USDC를 충전해 AI 결제에 쓰는 기능입니다.
        </p>
        <div className="space-y-1.5">
          <p className={em}><b>Tangem · Ledger · Phantom 같은 기존 지갑은 어떻게 쓰나요?</b></p>
          <p>
            기존 지갑 자체가 금고가 되는 것이 아니라, Squads 금고를 만들고 승인할 때 쓰는 <b className={em}>서명 키(서명자)</b> 역할을
            합니다.
          </p>
          <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li><b className={em}>Tangem (카드형 콜드월렛)</b>: Squads(app.squads.so)에서 <b className={em}>WalletConnect(QR)</b>로 연결한 뒤 카드를 태그해 승인합니다.</li>
            <li><b className={em}>Ledger · Trezor (USB 콜드월렛)</b>: PC에 연결해 하드웨어 지갑 메뉴로 서명합니다.</li>
            <li><b className={em}>Phantom · Solflare</b>: 브라우저 확장이나 모바일 앱으로 바로 연결합니다.</li>
          </ul>
          <p>
            Squads에서 담당자 지갑들을 서명자로 등록하고 승인 조건(예: <b className={em}>3명 중 2명 승인</b>)을 정하면 새 회사 금고 주소가
            만들어집니다. 회사 USDC는 개인 지갑이 아니라 이 금고 주소로 입금해 보관합니다.
          </p>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>부두 지갑 연결 순서</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>Squads에서 회사 금고를 만들고, 기존 지갑에서 <b className={em}>금고 입금 주소(Vault)</b>로 USDC를 입금합니다.</li>
            <li>Squads의 <b className={em}>Spending Limits(지출 한도)</b>에서 USDC 한도를 만들고, Member에 이 부두 지갑 주소를 등록합니다.</li>
            <li>왼쪽 메뉴의 <b className={em}>비즈니스</b> 화면에서 Squads <b className={em}>멀티시그 주소(Multisig PDA)</b>를 넣고 «한도 찾기» → «금고 연결»을 누릅니다.</li>
            <li>연결 후에는 홈·비즈니스 화면에서 한도 내로 바로 USDC를 충전할 수 있고, 큰돈 이동이나 서명자 변경은 Squads 다중 승인으로 보호됩니다. (충전 수수료용 소량 SOL 필요)</li>
          </ol>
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
            <li><b className={em}>Tangem (card cold wallet)</b>: connect on app.squads.so via <b className={em}>WalletConnect (QR)</b> and tap the card to approve.</li>
            <li><b className={em}>Ledger · Trezor (USB cold wallet)</b>: plug into your PC and sign through the hardware wallet menu.</li>
            <li><b className={em}>Phantom · Solflare</b>: connect directly via browser extension or mobile app.</li>
          </ul>
          <p>
            Once you add team wallets as signers in Squads and set a threshold (e.g. <b className={em}>2 of 3</b>), Solana creates a company
            vault address. Deposit company USDC into that vault address, not personal wallets.
          </p>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>Connecting to Budu</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>Create a company vault in Squads and deposit USDC to its <b className={em}>Vault deposit address</b>.</li>
            <li>In Squads <b className={em}>Spending Limits</b>, add a USDC limit with this Budu wallet address as Member.</li>
            <li>Open the <b className={em}>Business</b> tab, paste the Squads <b className={em}>Multisig PDA</b>, and click «Find limits» → «Connect vault».</li>
            <li>Once connected, top up USDC within the limit from Home or Business while large moves remain protected by multisig approvals. (A small amount of SOL is needed for top-up fees.)</li>
          </ol>
        </div>
      </div>,
    ),
  },
  {
    id: "identity",
    group: "business",
    title: t("회사 도메인 인증은 뭔가요?", "What is domain verification?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          회사 도메인에 인증 파일(<b className={em}>budu.json</b>)을 올려 두어, 거래하는 지갑이 실제 그 회사 지갑임을 증명합니다.
        </p>
        <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            왼쪽 메뉴 <b className={em}>비즈니스 → 회사 신원</b>에 회사 도메인(예: <b className={em}>haeun.co.kr</b>), 회사 이름과
            선택적 사업자등록번호·LEI를 입력하고 저장합니다.
          </li>
          <li>저장하면 아래에 인증 파일(<b className={em}>budu.json</b>)과 올릴 주소(<b className={em}>/.well-known/budu.json</b>)가 만들어집니다.</li>
          <li>이 파일을 회사 웹 서버에 올려 두면 영수증 검증 페이지가 도메인을 직접 확인해 «이 회사가 확인한 결제»로 표시하고, 무역 경비 정산서·ERP 전표에도 회사 신원이 함께 기재됩니다.</li>
        </ol>
      </div>,
      <div className="space-y-2.5">
        <p>
          Host a verification file (<b className={em}>budu.json</b>) on your company domain to prove that the wallet making payments
          belongs to your company.
        </p>
        <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            Enter your company domain (e.g. <b className={em}>haeun.co.kr</b>), company name, and optional business registration number or
            LEI in <b className={em}>Business → Company identity</b> and save.
          </li>
          <li>Budu generates <b className={em}>budu.json</b> and the exact path (<b className={em}>/.well-known/budu.json</b>) to host it at.</li>
          <li>Once uploaded, the web verifier displays your verified company identity and trade statements include your company metadata.</li>
        </ol>
      </div>,
    ),
  },
  {
    id: "biz-privacy",
    group: "business",
    title: t("비즈니스 데이터 암호화 보호는 뭔가요?", "What is business data encryption?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          선박명·항차·B/L·계약 번호 같은 민감한 업무 정보를 퍼블릭 블록체인에 평문으로 남기지 않으면서도, 거래 증빙과 무결성을 검증할 수
          있는 기능입니다.
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>SHA-256 해시 모드 (기본)</b>: 온체인 메모에는 단방향 해시만 기록되어 외부인은 원문을 볼 수 없고, 내부 감사
            때 원문을 대조해 일치 여부를 증명합니다. 판매자가 자체 메모를 함께 요구하는 결제에서는 해시 모드가 거부되므로, X25519 암호화
            모드로 전환하거나 첨부를 빼고 진행하세요.
          </li>
          <li>
            <b className={em}>X25519 암호화 첨부</b>: <b className={em}>비즈니스 → 비즈니스 데이터 보호</b>에서 공개키를 설정하면 업무
            메타데이터가 암호화되어 기록되며, <b className={em}>Budu Verify</b> 브라우저 안에서 개인키로 로컬 복호화(서버 전송 없음)할 수
            있습니다. 개인키는 기기에 저장되지 않으므로 생성 시 안전하게 별도 보관해야 합니다.
          </li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>
          Attach sensitive trade metadata such as vessel, voyage, B/L, or contract numbers to payments for auditability without exposing
          plaintext on a public blockchain.
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>SHA-256 hash mode (default)</b>: records only a one-way hash on-chain so observers cannot read the payload,
            while auditors can verify the original text later. If a seller supplies its own memo alongside confidential metadata, Budu
            refuses hash mode — switch to X25519 or remove the attachment to continue.
          </li>
          <li>
            <b className={em}>X25519 encrypted attachment</b>: configure a public key under{" "}
            <b className={em}>Business → Confidential metadata</b> to encrypt metadata and decrypt it locally inside{" "}
            <b className={em}>Budu Verify</b> (never sent to any server). The private key is shown once and never stored on the device.
          </li>
        </ul>
      </div>,
    ),
  },
  {
    id: "trade-erp",
    group: "business",
    title: t("무역 경비 정산서와 ERP 전표는 어떻게 뽑나요?", "How do I export trade statements and ERP vouchers?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          <b className={em}>결제 내역</b>에서 각 프로젝트 상단에 선박명 · 항차(Voyage) · B/L 번호 · 프로젝트 코드를 선택 입력해 둘 수
          있습니다. (이 정보를 수정해도 프로젝트 예산은 바뀌지 않습니다.)
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li><b className={em}>경리 제출용 인쇄·PDF 정산서</b>: 회사 신원(도메인·사업자/LEI), 항차·B/L별 소계, 거래처, 온체인·부두 검증 링크가 담긴 A4 인쇄용 HTML 정산서를 저장해 브라우저에서 바로 PDF로 저장할 수 있습니다.</li>
          <li>
            <b className={em}>회계·ERP 전표 내보내기</b>: 프로젝트·B/L·선박·항차·프로젝트 코드별로 묶어{" "}
            <b className={em}>더존(SmartA/WEHAGO)</b> · <b className={em}>QuickBooks</b> 복식 전표 CSV 또는 <b className={em}>CargoWise</b>{" "}
            CSV/JSON 중 원하는 형식을 한 번에 하나씩 선택해 내보냅니다.
          </li>
          <li><b className={em}>환율 환산</b>: 메인넷 표시 통화 시세를 자동 제안하거나, 경리 기준 공식 환율을 직접 입력하거나, USDC 전용으로 출력할 수 있습니다.</li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>
          In <b className={em}>Payments</b>, you can tag any project with optional Vessel, Voyage, B/L number, and Project code references.
          Editing these details leaves the project budget unchanged.
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li><b className={em}>Printable / PDF statement</b>: exports a self-contained A4 HTML statement with company identity (domain, registration/LEI), subtotals by B/L or voyage, vendors, and on-chain verification links ready to save as PDF.</li>
          <li>
            <b className={em}>Accounting &amp; ERP vouchers</b>: select one export format per export — balanced journal CSVs for{" "}
            <b className={em}>Douzone (SmartA/WEHAGO)</b> or <b className={em}>QuickBooks</b>, or AP Charge CSV/JSON for{" "}
            <b className={em}>CargoWise</b> — grouped by project, B/L, vessel, voyage, or project code.
          </li>
          <li><b className={em}>FX conversion</b>: prefill from mainnet Display Currency rates, enter an official accounting FX rate manually, or export in USDC only.</li>
        </ul>
      </div>,
    ),
  },
];
