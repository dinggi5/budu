// 도움말 콘텐츠 — 인앱 도움말 화면(HelpScreen)의 한 벌.
// "사람 말로" 원칙: 전문용어 최소화, 처음 켠 사람이 바로 이해하게.
//
// 한국어 문장이 원본이다 — 영어는 그 한국어에 맞춰 썼다.
// 두 언어를 한 섹션 안에 나란히 둔다 — 문서 성격의 글이라 한쪽만 고치면 금세 어긋난다.
// 번역이 아니라 **같은 말을 그 언어로** 쓴다: 영어 쪽도 짧은 문장, 조용한 톤, 느낌표 없이.


import { t } from "./i18n";

/** 배포 문서·정확한 설정값이 있는 곳. 공개 저장소라 누구나 열린다. */
export const GITHUB_URL = "https://github.com/dinggi5/budu";

export type HelpSection = {
  id: string;
  title: string;
  /** 도움말 화면·투어에 그대로 들어가는 본문. */
  body: React.ReactNode;
};

const em = "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]";

export const HELP_SECTIONS: HelpSection[] = [
  {
    id: "what",
    title: t("부두가 뭐예요?", "What is Budu?"),
    body: t(
      <p>
        부두는 클로드, 코덱스와 같은 AI가 <b className={em}>부산항 무역 관련 항만 데이터</b>를 x402 기술을 통해 필요할 때마다
        자동 요청할 수 있게 해 주는 <b className={em}>AI 에이전트 전용 솔라나 블록체인 지갑</b>입니다.
      </p>,
      <p>
        Budu is <b className={em}>a Solana wallet made for AI agents</b>. It lets AIs like Claude and Codex request{" "}
        <b className={em}>Busan port and trade data</b> automatically, whenever they need it, using x402.
      </p>,
    ),
  },
  {
    id: "x402",
    title: t("x402가 뭐예요?", "What is x402?"),
    body: t(
      <p>
        x402는 회원가입이나 월정액 구독 없이, 필요한 데이터를 부를 때마다 건당 결제하는 웹 표준입니다. AI가 데이터를 요청하면 서버가
        «이 요청은 0.01 USDC입니다(HTTP 402)»라고 답하고, AI는 부두 지갑을 통해 금액을 결제한 뒤 데이터를 받아 옵니다.
      </p>,
      <p>
        x402 is an open web standard for paying per request, with no sign-up or monthly subscription. When an AI asks for data, the
        server replies «this request costs 0.01 USDC (HTTP 402)», and the AI pays through Budu and gets the data back.
      </p>,
    ),
  },
  {
    id: "fund",
    title: t("AI한테 돈은 어떻게 주나요?", "How do I give the AI money?"),
    body: t(
      <div className="space-y-2.5">
        <p>
          AI가 지갑을 활용할 수 있게 지갑에 <b className={em}>USDC</b>를 채워야 합니다. <b className={em}>받기</b> 버튼을 누르면
          지갑 주소가 나옵니다.
        </p>
        <p>
          거래소나 다른 지갑에서 보낼 때는 네트워크를 반드시 <b className={em}>솔라나</b>로 골라야 합니다.
        </p>
      </div>,
      <div className="space-y-2.5">
        <p>
          Fill the wallet with <b className={em}>USDC</b> so the AI can use it. Press <b className={em}>Receive</b> to see the
          wallet address.
        </p>
        <p>
          When you send from an exchange or another wallet, always pick the <b className={em}>Solana</b> network.
        </p>
      </div>,
    ),
  },
  {
    id: "sol",
    title: t("결제에 솔라나가 필요한가요?", "Do I need SOL to pay?"),
    body: t(
      <p>
        결제에 <b className={em}>SOL은 없어도 됩니다.</b> 네트워크 수수료는 x402 판매자 쪽(이하 페이실리테이터)이 냅니다.
      </p>,
      <p>
        <b className={em}>You don't need SOL to pay.</b> The network fee is paid by the x402 seller's side (the facilitator).
      </p>,
    ),
  },
  {
    id: "flow",
    title: t("결제 과정은 어떻게 진행되나요?", "How does a payment go?"),
    body: t(
      <ol className="space-y-1.5 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
        <li>AI가 데이터를 요청하고, 판매자가 x402 결제를 요청합니다.</li>
        <li>승인 창이 뜨고 금액과 판매자를 보여 줍니다.</li>
        <li>사용자가 비밀번호로 승인합니다. 자동 승인도 설정에서 켤 수 있습니다.</li>
        <li>결제 트랜잭션을 만들고 서명합니다.</li>
        <li>판매자가 정산하면 데이터가 AI에게 전달됩니다. 모든 결제 내역은 블록체인에 공개됩니다.</li>
      </ol>,
      <ol className="space-y-1.5 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
        <li>The AI asks for data, and the seller asks for an x402 payment.</li>
        <li>The approval window opens and shows the amount and the seller.</li>
        <li>You approve with your password. You can also turn on automatic approval in Settings.</li>
        <li>The wallet builds the payment transaction and signs it.</li>
        <li>Once the seller settles, the data goes to the AI. Every payment is public on the blockchain.</li>
      </ol>,
    ),
  },
  {
    id: "uses",
    title: t("부두로 어떤 일을 할 수 있나요?", "What can I do with Budu?"),
    body: t(
      <ul className="space-y-2">
        <li>
          <b className={em}>입항 준비 보고서</b> — AI에게 «오슬로호 12월 18일 부산 입항 준비해»라고 하면 AI가 파고·조석·터미널
          대기 데이터를 사서 입항 창과 대기 예상을 정리하고 CSV로 만듭니다.
        </li>
        <li>
          <b className={em}>기상 확인</b> — 부산 인근 파고·풍속 최신 관측을 한 건당 0.01 USDC로 호출할 수 있습니다.
        </li>
        <li>
          <b className={em}>다른 x402 판매자</b> — 블록체인 생태계가 커져 x402 시장이 활성화되면 여러 판매자에게서 다양한 데이터를
          호출할 수 있습니다.
        </li>
      </ul>,
      <ul className="space-y-2">
        <li>
          <b className={em}>Port-call report</b> — tell the AI «prepare the Oslo's Busan arrival on December 18» and it buys
          wave, tide and terminal-wait data, lays out the arrival window and expected wait, and makes a CSV.
        </li>
        <li>
          <b className={em}>Weather check</b> — the latest wave height and wind near Busan, 0.01 USDC per call.
        </li>
        <li>
          <b className={em}>Other x402 sellers</b> — as the blockchain ecosystem grows and the x402 market takes off, you can
          call all kinds of data from many sellers.
        </li>
      </ul>,
    ),
  },
  {
    id: "cost",
    title: t("비용은 어느 정도 나가나요?", "How much does it cost?"),
    body: t(
      <div className="space-y-3">
        <p>
          데모 판매자 budu-port 가격(파고·조석 0.01, 혼잡 0.05, 입항 묶음 0.06 USDC)과 응답 캐시(파고 30분 · 조석 12시간 · 혼잡 15분) 기준 예시입니다. 유효 시간 안의 중복 호출은 결제 없이 캐시를 돌려주며, 판매자마다 가격과 신선도가 다릅니다.
        </p>
        <table className="w-full num">
          <tbody className="[&_td]:py-1.5 [&_td:last-child]:text-right">
            <tr><td>입항 보고서 1건 (묶음 / 개별)</td><td>0.06~0.07 USDC</td></tr>
            <tr><td>5분마다 항만 감시 (캐시 적용)</td><td>하루 약 5.3 USDC</td></tr>
            <tr><td>20척 동시 감시 (공통 항만 데이터)</td><td>하루 약 5.3 USDC (중복 0 USDC)</td></tr>
          </tbody>
        </table>
      </div>,
      <div className="space-y-3">
        <p>
          Examples at the demo seller budu-port's prices (waves and tides 0.01, congestion 0.05, arrival brief 0.06 USDC) with response caching (waves 30m, tides 12h, congestion 15m). Repeat calls within the freshness window return cached data for free; prices and freshness differ by seller.
        </p>
        <table className="w-full num">
          <tbody className="[&_td]:py-1.5 [&_td:last-child]:text-right">
            <tr><td>One port-call report (brief / separate)</td><td>0.06–0.07 USDC</td></tr>
            <tr><td>Watching port every 5 min (cached)</td><td>about 5.3 USDC a day</td></tr>
            <tr><td>Watching 20 ships (shared port data)</td><td>about 5.3 USDC a day (0 for repeats)</td></tr>
          </tbody>
        </table>
      </div>,
    ),
  },
  {
    id: "safety",
    title: t("결제 보호 장치가 따로 있나요?", "Is there anything that protects payments?"),
    // 사용자가 준 문장 그대로. 사실 문제가 보이면 고치지 말고 묻는다.
    body: t(
      <ul className="space-y-2">
        <li>
          <b className={em}>한도</b> — 결제당 한도, 하루 한도 등을 설정할 수 있습니다.
        </li>
        <li>
          <b className={em}>긴급 잠금</b> — 헤더의 방패 버튼을 누르면 모든 결제를 즉시 막아 사용자를 보호합니다.
        </li>
        <li>
          <b className={em}>프로젝트 예산</b> — 프로젝트마다 쓸 수 있는 예산을 정해 둘 수 있습니다.
        </li>
        <li>
          <b className={em}>정산 확인</b> — 서명한 결제는 블록체인 내역으로 직접 확인할 수 있습니다.
        </li>
      </ul>,
      <ul className="space-y-2">
        <li>
          <b className={em}>Limits</b> — set a per-payment limit, a daily limit and more.
        </li>
        <li>
          <b className={em}>Emergency lock</b> — press the shield button in the header to block every payment at once and protect you.
        </li>
        <li>
          <b className={em}>Project budget</b> — set a budget for each project.
        </li>
        <li>
          <b className={em}>Settlement check</b> — every payment you sign can be checked yourself in the blockchain's history.
        </li>
      </ul>,
    ),
  },
  {
    id: "agents",
    title: t("AI 에이전트 키와 AI 예산은 뭔가요?", "What are AI agent keys and mandates?"),
    // 사용자가 준 문장 그대로. 사실 문제가 보이면 고치지 말고 묻는다.
    body: t(
      <div className="space-y-2">
        <p>
          <b className={em}>AI 에이전트 키</b> — AI 연결에서 클로드나 코덱스 등을 등록하면 그 AI만 쓰는 키를 하나 부여합니다. AI가 보내는 결제 요청에는 해당 키의 서명이 붙고,
          부두 지갑은 서명을 통해 어느 AI의 요청인지 가립니다. 이후 지갑 키를 통해 결제 서명을 합니다. «키 회수»를 누르면 해당 AI의
          요청은 키를 재등록할 때까지 매 결제마다 승인을 받습니다.
        </p>
        <p>
          <b className={em}>AI 예산</b> — AI마다 쓸 수 있는 예산을 정해 두는 설정입니다. 예산·하루 한도·허용 판매자·기간을 정하고 지갑
          비밀번호로 서명합니다. AI 예산을 넘어선 결제는 자동으로 막습니다. AI 예산이 없는 AI는 지갑 한도 내에서 결제 가능합니다.
        </p>
      </div>,
      <div className="space-y-2">
        <p>
          <b className={em}>AI agent key</b> — When you register Claude, Codex or another AI in Connect an AI, it gets a key of its own. Every payment request the AI sends
          carries that key's signature, and the Budu wallet uses the signature to tell which AI asked. The payment itself is then signed
          with the wallet key. Press «Revoke key» and that AI's requests need approval on every payment until the key is registered again.
        </p>
        <p>
          <b className={em}>Mandate</b> — a setting for what each AI may spend: a budget, a daily limit, allowed sellers and a
          period, signed with your wallet password. Payments beyond the mandate are blocked automatically. An AI without a mandate pays
          within the wallet limits.
        </p>
      </div>,
    ),
  },
  {
    id: "backup",
    title: t("시드 백업", "Seed backup"),
    body: t(
      <div className="space-y-2.5">
        <p>
          12개 단어로 된 <b className={em}>시드 키</b>로 자산의 소유를 증명할 수 있습니다. 단어를 잃어버리면 지갑을 되찾을 수
          없습니다.
        </p>
        <p>팬텀 등 다른 솔라나 지갑에 시드 키를 넣어도 같은 지갑에 접근할 수 있습니다.</p>
      </div>,
      <div className="space-y-2.5">
        <p>
          Your 12-word <b className={em}>seed</b> proves the funds are yours. Lose the words and the wallet can't be recovered.
        </p>
        <p>Put the seed into Phantom or another Solana wallet and you reach the same wallet.</p>
      </div>,
    ),
  },
  {
    id: "vault",
    title: t("회사 금고와 비즈니스 모드", "Company vault & Business mode"),
    body: t(
      <div className="space-y-3">
        <p>
          회사 자금을 <b className={em}>Squads 스마트 계정 금고</b>(멀티시그)에 보관하고, 정해진 지출 한도 안에서만 이 부두 지갑으로
          USDC를 충전해 AI 결제에 쓰는 기능입니다.
        </p>
        <div className="space-y-1.5">
          <p className={em}><b>Tangem · Solflare · Trezor 같은 지갑은 어떻게 쓰나요?</b></p>
          <p>
            Tangem이나 Solflare 같은 기존 지갑 자체가 회사 금고가 되는 것이 아니라, <b className={em}>금고를 여는 열쇠(서명자)</b>가
            됩니다.
          </p>
          <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li><b className={em}>Tangem 등 모바일 지갑</b> — Squads 앱(app.squads.so)에서 <b className={em}>WalletConnect</b>를 고르고 QR을 스캔해 연결합니다.</li>
            <li><b className={em}>Trezor · Ledger</b> — 하드웨어 지갑 메뉴로 연결합니다.</li>
            <li><b className={em}>Solflare · Phantom</b> — 브라우저 확장으로 바로 연결합니다.</li>
          </ul>
          <p>
            Squads에서 새 금고를 만들 때 담당자 지갑들을 서명자로 넣고 승인 조건(예: <b className={em}>3명 중 2명 승인</b>)을 정하면
            솔라나 체인 위에 <b className={em}>별도의 금고 입금 주소</b>가 새로 생깁니다. 회사 USDC는 개인 지갑이 아니라 이 새 금고 주소에
            보관합니다.
          </p>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>부두 지갑 연결 순서</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>Squads 앱에서 회사 멀티시그 금고를 만들고, 금고 입금 주소로 USDC를 넣습니다.</li>
            <li>Squads의 <b className={em}>Spending Limits(지출 한도)</b> 메뉴에서 USDC 한도를 만들고, 서명자(Member)에 이 부두 지갑 주소를 등록합니다.</li>
            <li>부두 «설정 → 비즈니스 모드»를 켠 뒤 왼쪽 메뉴의 <b className={em}>비즈니스</b> 화면에 Squads 멀티시그 주소를 붙여 넣고 «한도 찾기» → «금고 연결»을 누릅니다.</li>
          </ol>
        </div>
        <p>
          연결이 끝나면 홈이나 설정에서 <b className={em}>금고 충전</b>으로 한도 안에서 바로 USDC를 옮길 수 있고, 큰돈 이동이나 서명자
          변경은 Squads 앱에서 다중 승인을 거쳐 안전하게 관리합니다. (충전 트랜잭션 수수료로 부두 지갑에 소량의 SOL이 필요합니다.)
        </p>
      </div>,
      <div className="space-y-3">
        <p>
          Keep company funds in a <b className={em}>Squads smart account vault</b> (multisig) and top up this Budu wallet with USDC within an
          on-chain spending limit for AI payments.
        </p>
        <div className="space-y-1.5">
          <p className={em}><b>How do wallets like Tangem, Solflare, or Trezor fit in?</b></p>
          <p>
            Your existing wallet isn't the vault itself — it acts as a <b className={em}>signer key</b> that approves vault actions.
          </p>
          <ul className="space-y-1 list-disc pl-5 marker:text-[var(--color-ink-500)]">
            <li><b className={em}>Tangem &amp; mobile wallets</b> — pick <b className={em}>WalletConnect</b> on app.squads.so and scan the QR code.</li>
            <li><b className={em}>Trezor · Ledger</b> — connect via the hardware wallet option.</li>
            <li><b className={em}>Solflare · Phantom</b> — connect directly via browser extension.</li>
          </ul>
          <p>
            When you create a vault in Squads with team signers and a threshold (e.g. <b className={em}>2 of 3</b>), Solana creates a{" "}
            <b className={em}>separate vault deposit address</b>. Deposit company USDC into that vault address, not your personal signer wallet.
          </p>
        </div>
        <div className="space-y-1.5">
          <p className={em}><b>Connecting to Budu</b></p>
          <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
            <li>Create a multisig vault in Squads and deposit USDC to its Vault address.</li>
            <li>In Squads <b className={em}>Spending Limits</b>, add a USDC limit with this Budu wallet address as Member.</li>
            <li>Enable Business mode in Settings, then paste the Squads Multisig address in the left-rail <b className={em}>Business</b> tab, click Find limits, and connect.</li>
          </ol>
        </div>
        <p>
          Once connected, top up USDC anytime within the limit (the Budu wallet needs a tiny amount of SOL for the top-up transaction fee).
        </p>
      </div>,
    ),
  },
  {
    id: "identity",
    title: t("회사 신원 (도메인 인증)", "Company identity (domain verification)"),
    body: t(
      <div className="space-y-2.5">
        <p>
          블록체인 지갑 주소는 원래 숫자·영문 문자열이라, 겉보기만으로는 어느 회사 지갑인지 알 수 없습니다.
        </p>
        <p>
          그렇다고 부두 앱 안에 회사 이름만 적어 두면 누구나 남의 회사 이름을 사칭할 수 있기 때문에, <b className={em}>회사 도메인 소유권을
          증명하는 방식</b>을 씁니다.
        </p>
        <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>왼쪽 메뉴 <b className={em}>비즈니스 → 회사 신원</b>에 회사 도메인(예: <b className={em}>haeun.co.kr</b>)과 회사 이름을 입력하고 저장합니다.</li>
          <li>저장하면 아래에 짧은 인증 파일(<b className={em}>budu.json</b>)과 올릴 주소(<b className={em}>/.well-known/budu.json</b>)가 자동으로 만들어집니다.</li>
          <li>이 파일을 실제 회사 홈페이지 서버에 올려 두면, 영수증 검증 페이지가 도메인을 직접 확인해 «이 회사가 확인한 결제»로 표시합니다.</li>
        </ol>
      </div>,
      <div className="space-y-2.5">
        <p>
          A blockchain address is just a string of characters, so outsiders can't tell which company owns it.
        </p>
        <p>
          Simply typing a company name in Budu wouldn't prevent impersonation, so Budu verifies ownership via your{" "}
          <b className={em}>company domain</b>.
        </p>
        <ol className="space-y-1 list-decimal pl-5 marker:text-[var(--color-ink-500)]">
          <li>Enter your company domain (e.g. <b className={em}>haeun.co.kr</b>) and name in the left-rail <b className={em}>Business → Company identity</b> section and save.</li>
          <li>Budu generates a small verification file (<b className={em}>budu.json</b>) and the exact path (<b className={em}>/.well-known/budu.json</b>) to host it at.</li>
          <li>Once uploaded to your company web server, the receipt verifier checks that file and displays your verified company identity.</li>
        </ol>
      </div>,
    ),
  },
];
