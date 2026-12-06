<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center">부산항 업무를 하는 AI 에이전트를 위한 솔라나 지갑</p>

<p align="center"><a href="https://github.com/dinggi5/budu/actions/workflows/check.yml"><img src="https://github.com/dinggi5/budu/actions/workflows/check.yml/badge.svg" alt="check" /></a></p>

<p align="center">
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기 (개발 중)" />&nbsp;
  <a href="https://dinggi5.github.io/budu"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>

<br />

### 소개

'부두'는 부산항 업무를 하는 AI 에이전트 전용 솔라나 블록체인 지갑입니다. AI 에이전트가 '부두'의 x402 결제 기능을 통해 USDC 등 스테이블 코인을 지불하여 부산항 무역에 필요한 데이터를 호출할 수 있습니다.

<br />

### 왜 필요한가

부산항 중소 해운·물류사가 입항 준비 보고서 하나를 만들려면 기상청·국립해양조사원·항만 사이트를 사람이 일일이 들어가거나 각 기관마다 API 키를 따로 발급받아야 합니다. AI 에이전트에게 맡기고 싶어도 회원가입과 카드 결제를 대신할 수 없고, 그렇다고 지갑을 통째로 넘기기는 불안합니다.

부두는 **AI 전용 법인카드(지갑)**와 **흩어진 부산항 데이터를 x402로 제공하는 첫 번째 데이터 게이트웨이(`budu-port`)**를 함께 만들어, AI가 건당 소액의 USDC로 필요한 데이터를 직접 사 오고 통제권과 영수증은 이용자에게 남기는 구조를 구현했습니다.

또한 부두는 특정 서버에 묶인 폐쇄형 지갑이 아닙니다. 개방형 `x402` 표준을 따르기 때문에, 앞으로 국내외 해운·물류·공공 데이터 제공자가 x402 판매 서버를 열수록 별도 연동 없이 부두 지갑 하나로 바로 결제할 수 있습니다.

<br />

### 부두가 하는 일

**1. AI가 스스로 구매**<br />
파고·조석·터미널 혼잡 같은 부산항 데이터를 AI가 필요에 따라 구매합니다.<br />
`x402` `MCP` `건당 결제`

**2. 이용자가 원하는대로 통제**<br />
하루 한도, AI 예산, 결제 승인 창 등을 이용자가 원하는대로 설정할 수 있습니다.<br />
`한도` `AI 예산` `승인 창`

**3. 블록체인을 통한 기록화**<br />
모든 결제가 블록체인 기록으로 남고, 누구나 검증 페이지에서 확인할 수 있습니다. 이를 통해 결제의 투명성 및 신뢰성을 확보하여, 검증된 CSV를 만들 수 있습니다.<br />
`영수증` `검증 페이지` `프로젝트별 CSV`

<br />

### 작동 방식

0. 이용자가 부두 앱의 «AI 연결»에서 AI 에이전트를 부두 지갑에 연결해 둡니다.
1. AI가 판매 서버에 데이터를 요청하면, 판매 서버가 결제를 요구합니다.
2. 부두 지갑이 가격과 판매 서버를 확인하고, 승인 창을 띄웁니다.
3. 이용자가 승인하면 결제하고 데이터를 받습니다.

이때 결제 서명은 사용자 기기 안에서 일어나고, AI 에이전트는 해당 서명 키를 보지 못합니다.

<br />

### 실제 데이터

부두는 기상청 실관측 데이터를 쓰며, 공공 API를 통해 실데이터를 연동합니다.

<br />

### 테스트 해보기 (데브넷 · 5분)

1. DMG를 받아 응용 프로그램 폴더로 옮깁니다.
2. 설정 → 네트워크에서 Devnet을 고르고, [faucet.circle.com](https://faucet.circle.com)에서 데브넷 테스트용 USDC를 받습니다.
3. «AI 연결»에서 Claude, Codex, Gemini 등의 AI를 연결합니다.
4. AI 에이전트에게 «부산항 입항 브리핑 사 줘»라고 하면 승인 창이 뜹니다.

<br />

### 용어

- **x402**: 웹에서 건당 소액을 결제하는 표준 방식
- **MCP**: AI가 외부 프로그램을 도구로 쓰는 표준 연결 방식
- **USDC**: x402 결제에 가장 많이 쓰이는 스테이블 코인
- **데브넷**: 테스트용 네트워크

<br />

### 기술 스택

| 구분 | 기술 |
| :--- | :--- |
| 앱 | Tauri 2 · Rust |
| 화면 | React 19 · TypeScript · Tailwind CSS 4 · Vite |
| 에이전트 연결 | MCP (stdio, `rmcp`) |
| 결제 | x402 `exact` · Solana · USDC (SPL Token) |
| 서명 | ed25519 · Solana offchain message v0 — 메시지와 명령은 손으로 직렬화, RPC 는 JSON-RPC |
| 데모 판매자 | Node · Express 5 · `@x402/express` · `@solana/kit` |

<br />

### 아키텍처

```
 AI 에이전트 ── MCP ──▶  budu-mcp          ~/.budu          Budu.app
                         HTTP · 402 해석  ── 결제 요청 ──▶   키 보관 · 한도 · 승인 창
                         키 없음          ◀── 결과 ────────  조립 → 자체 검증 → 서명
                                                             정산 확인 · 내역 · 영수증
```

세 프로세스는 신뢰 경계로 나뉩니다. 판매자와 말하는 쪽(`budu-mcp`)은 키를 본 적이 없고,
키를 쥔 쪽(`Budu.app`)은 판매자에게 요청을 보내지 않습니다.

```text
budu/
├── src/                    화면 (React)
├── src-tauri/              앱 — 키 · 한도 · 서명 · 승인 · 내역
├── packages/
│   ├── budu-mcp/           에이전트용 MCP 서버 — 402 해석 · 재요청
│   ├── budu-shared/        앱과 MCP 가 같이 쓰는 크레이트 — 규칙 · 에이전트 키 · 솔라나 RPC
│   └── budu-port/          데모 판매자 — 부산항 데이터
└── docs/                   구조 · 릴리스 · 결제 검증 페이지
```

자세한 구조는 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) 에 있습니다.

<br />

### 개발

```bash
npm ci
npm run sidecars
npm run tauri dev
```

```bash
npm run check
```

<br />

### 라이선스 및 정책

[MIT](LICENSE) · [서비스 약관](TERMS.md) · [개인정보 처리방침](PRIVACY.md)

이름과 로고는 라이선스에 포함되지 않으며, 허락 없이 쓸 수 없습니다.

<br />

<p align="center">
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기 (개발 중)" />&nbsp;
  <a href="https://dinggi5.github.io/budu"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>
