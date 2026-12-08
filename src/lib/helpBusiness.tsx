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
          회사 자금을 <b className={em}>Squads 멀티시그 금고</b>에 분리 보관하고, 정해진 주기·지출 한도 안에서만 이 부두 지갑으로
          USDC를 충전해 AI 결제에 쓰는 기능입니다.
        </p>
        <div className="space-y-1.5">
          <p className={em}><b>3단계 역할 분리 — 관리자 지갑 · Squads 금고 · 부두 지갑</b></p>
          <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li><b className={em}>1. 관리자 지갑 (서명 키)</b>: Tangem(WalletConnect QR)·Ledger·Phantom 같은 기존 지갑이 금고 생성·서명자 변경·큰돈 이동을 승인합니다.</li>
            <li><b className={em}>2. Squads 회사 금고 (Vault)</b>: 담당자 지갑들을 서명자(예: <b className={em}>3명 중 2명 승인</b>)로 묶어 만든 온체인 금고 주소에 회사 본체 USDC를 보관합니다.</li>
            <li><b className={em}>3. 부두 운영 지갑 (한도 충전)</b>: 실사용 금고에서는 부두 지갑에 멀티시그 권한을 주지 않고 <b className={em}>지출 한도(Spending Limits)</b>만 부여해 한도 안에서만 USDC를 충전해 쓰는 것을 권장합니다. (내장 데브넷 테스트 금고는 편의상 1/1 서명자로 생성됩니다.)</li>
          </ul>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>실전 연결 순서</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>Squads(<b className={em}>app.squads.so</b>)에서 관리자 지갑으로 회사 금고를 만들고, <b className={em}>금고 입금 주소(Vault)</b>로 USDC를 입금합니다.</li>
            <li>Squads의 <b className={em}>Spending Limits(지출 한도)</b>에서 USDC 한도를 추가하고, Member·수취 주소에 이 부두 지갑 주소를 등록합니다.</li>
            <li>왼쪽 메뉴 <b className={em}>비즈니스</b> 화면에서 Squads <b className={em}>멀티시그 주소(Multisig PDA)</b>를 붙여 넣고 «한도 찾기» → «금고 연결»을 누릅니다.</li>
            <li>연결 뒤에는 홈·비즈니스 화면에서 한도 내로 바로 충전할 수 있습니다. (충전 트랜잭션 수수료용 소량 SOL 필요)</li>
          </ol>
        </div>
      </div>,
      <div className="space-y-3">
        <p>
          Keep main company funds in a <b className={em}>Squads multisig vault</b> and top up this Budu wallet with USDC only within a
          periodic spending limit for AI payments.
        </p>
        <div className="space-y-1.5">
          <p className={em}><b>Three-layer separation — Admin wallets · Squads Vault · Budu wallet</b></p>
          <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li><b className={em}>1. Admin signer wallets</b>: existing wallets like Tangem (WalletConnect QR), Ledger, or Phantom approve vault creation, signer edits, and large transfers.</li>
            <li><b className={em}>2. Squads Vault</b>: an on-chain multisig vault address (e.g. <b className={em}>2 of 3</b>) that isolates main company USDC.</li>
            <li><b className={em}>3. Budu operating wallet</b>: for production vaults, grant this Budu wallet only a <b className={em}>Spending Limit</b> (without multisig voting authority) so it can only pull USDC within its periodic cap. (The built-in Devnet test vault creates a 1/1 signer for convenience.)</li>
          </ul>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>Step-by-step setup</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>Create a company vault on <b className={em}>app.squads.so</b> with your admin wallet and deposit USDC to its <b className={em}>Vault deposit address</b>.</li>
            <li>In Squads <b className={em}>Spending Limits</b>, add a USDC limit with this Budu wallet address as Member and Destination.</li>
            <li>Open the <b className={em}>Business</b> tab, paste the Squads <b className={em}>Multisig PDA</b>, and click «Find limits» → «Connect vault».</li>
            <li>Once connected, top up within the limit from Home or Business. (A small amount of SOL is needed for top-up network fees.)</li>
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
          <li>
            저장한 뒤 <b className={em}>«인증 파일 보기»</b>를 눌러 올릴 주소(<b className={em}>/.well-known/budu.json</b>)를 확인하고,
            인증 파일(<b className={em}>budu.json</b>) 내용을 복사할 수 있습니다.
          </li>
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
          <li>
            After saving, click <b className={em}>«Show verification file»</b> to check the upload path (
            <b className={em}>/.well-known/budu.json</b>) and copy the <b className={em}>budu.json</b> file contents.
          </li>
          <li>Once uploaded, the web verifier displays your verified company identity and trade statements include your company metadata.</li>
        </ol>
      </div>,
    ),
  },
  {
    id: "biz-privacy",
    group: "business",
    title: t("비즈니스 데이터 보호는 뭔가요?", "What is confidential business data protection?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          선박명·항차·B/L·계약 번호 같은 회사 내부 정보를 외부에 공개하지 않으면서도, 나중에 경비 증빙으로 확인할 수 있게 남기는
          기능입니다.
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>비공개 확인값만 기록 (기본)</b> — 평소 경비 증빙용: 결제 금액과 지갑 주소는 블록체인에 기록되지만, 첨부한
            업무 정보(선박명·항차·B/L 등)는 원문 대신 확인값만 남아 바로 읽히지 않습니다. 내부 감사 때 원본 자료와 대조해 같은
            기록인지 확인하는 용도이며, 유추하기 쉬운 정보까지 감춰야 한다면 아래 «감사자 전용 암호화»를 쓰세요. 판매자가 자체 메모를
            함께 요구하는 결제에서는 이 방식을 쓸 수 없으므로, «감사자 전용 암호화»로 바꾸거나 첨부를 빼고 결제하세요.
          </li>
          <li>
            <b className={em}>감사자 전용 암호화</b> — 재무팀·감사자가 내용을 직접 열람해야 할 때:{" "}
            <b className={em}>비즈니스 → 비즈니스 데이터 보호</b>에 암호화용 공개키를 등록해 두면 업무 정보가 잠겨서 기록됩니다. 대응하는
            복호화 비밀키를 가진 담당자만 <b className={em}>웹 검증 페이지</b> 브라우저 안에서 바로 풀어 볼 수 있으며(외부 서버 전송 없음),
            비밀키는 이 기기에 저장되지 않으므로 처음 만들 때 안전하게 따로 보관해야 합니다.
          </li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>
          Attach sensitive trade details such as vessel, voyage, B/L, or contract numbers to payments for audit records without making them
          visible to outsiders.
        </p>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>Private checksum only (default)</b> — for everyday expense records: payment amounts and wallet addresses
            remain on-chain, while attached trade details (vessel, voyage, B/L, etc.) are recorded as a checksum instead of plain text so
            they are not directly readable. Use this to match against your original record during audits; if values could be guessed by
            outsiders, use «Auditor-only encryption» below. If a seller requires its own memo alongside confidential details, switch to
            «Auditor-only encryption» or remove the attachment to continue.
          </li>
          <li>
            <b className={em}>Auditor-only encryption</b> — when finance or auditors need to read the details directly: save an encryption
            public key under <b className={em}>Business → Confidential metadata</b> to lock the attached details. Only someone holding the
            matching decryption secret key can unlock and read them inside the <b className={em}>web verification page</b> in their browser
            (never sent to any server). The secret key is shown once and never stored on this device.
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
        <p>AI가 결제한 무역·항만 데이터 비용을 경리 제출용 정산서나 회계·ERP 전표로 바로 내보낼 수 있습니다.</p>
        <ol className="space-y-1.5 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>선박·항차·B/L 태그 입력 (선택)</b>: <b className={em}>결제 내역</b>에서 프로젝트를 고른 뒤{" "}
            <b className={em}>+ 선박·항차·B/L 태그 추가</b>를 눌러 선박명, 항차(Voyage), B/L 번호, 프로젝트 코드를 적어 둡니다.
          </li>
          <li>
            <b className={em}>정산서·ERP 열기</b>: 전체 결제 내역이나 프로젝트 화면 오른쪽 위의 <b className={em}>정산서·ERP</b> 버튼을
            누릅니다.
          </li>
          <li>
            <b className={em}>형식·묶기 기준·환율 고르기</b>: 원하는 파일 형식 하나와 묶기 기준(프로젝트·B/L·선박·항차·프로젝트 코드),
            환율(표시 통화 시세 불러오기·경리 공식 환율 직접 입력·USDC 전용)을 고른 뒤 저장합니다.
          </li>
        </ol>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>경리 제출용 인쇄·PDF 정산서 (HTML)</b>: 회사 신원(도메인·사업자/LEI), 항차·B/L별 소계, 거래처, 검증 링크가
            담긴 A4 인쇄용 문서로 브라우저에서 바로 PDF로 저장할 수 있습니다.
          </li>
          <li>
            <b className={em}>부두 표준 무역 정산서 (CSV)</b>: 엑셀에서 바로 열리는 표준 표 형식으로, 선박·항차·B/L과 출처·검증 링크를
            함께 담습니다.
          </li>
          <li>
            <b className={em}>회계·ERP 전표</b>: <b className={em}>더존(SmartA/WEHAGO)</b> · <b className={em}>QuickBooks</b> 복식 전표
            CSV와 <b className={em}>CargoWise</b> AP Charge CSV/JSON 형식을 지원합니다.
          </li>
        </ul>
      </div>,
      <div className="space-y-2.5">
        <p>Export AI port and trade data spending as a finance-ready statement or accounting/ERP voucher in three steps.</p>
        <ol className="space-y-1.5 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>Tag vessel, voyage, and B/L (optional)</b>: pick a project in <b className={em}>Payments</b> and click{" "}
            <b className={em}>+ Add vessel / voyage / B/L tags</b> to record Vessel, Voyage, B/L number, and Project code.
          </li>
          <li>
            <b className={em}>Open Export ERP</b>: click the <b className={em}>Export ERP</b> button at the top right of All payments or
            any project view.
          </li>
          <li>
            <b className={em}>Choose format, grouping, and FX rate</b>: select one export format, a grouping key (project, B/L, vessel,
            voyage, or project code), and an FX option (prefill mainnet Display Currency rate, enter an official accounting rate, or export
            in USDC only), then save.
          </li>
        </ol>
        <ul className="space-y-1.5 list-disc pl-5 marker:text-[var(--color-ink-500)]">
          <li>
            <b className={em}>Printable / PDF statement (HTML)</b>: self-contained A4 report with company identity (domain,
            registration/LEI), subtotals by B/L or voyage, vendors, and verification links ready to save as PDF.
          </li>
          <li>
            <b className={em}>Budu Trade Expense Statement (CSV)</b>: Excel-ready CSV with vessel, voyage, B/L references, data-source
            proofs, and verification links.
          </li>
          <li>
            <b className={em}>Accounting &amp; ERP vouchers</b>: supports balanced journal CSVs for{" "}
            <b className={em}>Douzone (SmartA/WEHAGO)</b> and <b className={em}>QuickBooks</b>, plus AP Charge CSV/JSON for{" "}
            <b className={em}>CargoWise</b>.
          </li>
        </ul>
      </div>,
    ),
  },
];
