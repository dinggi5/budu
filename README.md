<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center">부산항 업무를 하는 AI 에이전트를 위한 솔라나 지갑</p>

<p align="center"><a href="https://github.com/dinggi5/budu/actions/workflows/check.yml"><img src="https://github.com/dinggi5/budu/actions/workflows/check.yml/badge.svg" alt="check" /></a></p>

<br />

## 소개

'부두'는 부산항 업무를 하는 AI 에이전트 전용 솔라나 블록체인 지갑입니다. AI 에이전트가 '부두'의 x402 결제 기능을 통해 USDC 등 스테이블 코인을 지불하여 부산항 무역에 필요한 데이터를 호출할 수 있습니다.

<br />

## 기술 스택

| 구분 | 기술 |
| :--- | :--- |
| 앱 | Tauri 2 · Rust |
| 화면 | React 19 · TypeScript · Tailwind CSS 4 · Vite |
| 에이전트 연결 | MCP (stdio, `rmcp`) |
| 결제 | x402 `exact` · Solana · USDC (SPL Token) |
| 서명 | ed25519 · Solana offchain message v0 — 메시지와 명령은 손으로 직렬화, RPC 는 JSON-RPC |
| 데모 판매자 | Node · Express 5 · `@x402/express` · `@solana/kit` |

<br />

## 아키텍처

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
│   ├── shared/             두 Rust 크레이트가 같이 컴파일하는 규칙 · 에이전트 키 · 솔라나 RPC
│   └── budu-port/          데모 판매자 — 부산항 데이터
└── docs/                   구조 · 릴리스
```

자세한 구조는 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) 에 있습니다.

<br />

## 설치

**macOS · Apple Silicon**

1. [Releases](https://github.com/dinggi5/budu/releases/latest) 에서 `Budu-<버전>.dmg` 를 받습니다.
2. `Budu.app` 을 응용 프로그램 폴더로 옮깁니다.
3. 지갑을 만들고 복구 단어를 종이에 적습니다.
4. 왼쪽 «AI 연결» 에서 쓰는 AI 를 연결합니다.

설정 → 네트워크에서 데브넷을 고르면 시험용 토큰으로 써 볼 수 있습니다.
USDC 는 [faucet.circle.com](https://faucet.circle.com), SOL 은 [faucet.solana.com](https://faucet.solana.com) 에서 받습니다.

**개발**

```bash
npm ci
npm run sidecars
npm run tauri dev
```

```bash
npm run check
```

<br />

## 라이선스

[MIT](LICENSE)
