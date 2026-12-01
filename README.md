<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center">부산항 업무를 하는 AI 에이전트를 위한 솔라나 지갑</p>

<br />

## 소개

AI 에이전트가 항만 데이터를 사야 할 때, 결제는 누가 하고 누가 책임질까요.

**부두**는 맥에서 도는 로컬 지갑입니다. Claude Code·Codex·Antigravity 같은 에이전트가 유료 API 를 부르면
부두가 [x402](https://www.x402.org) 결제 조건을 받아, 사람이 정한 한도와 승인 안에서만 USDC 로 값을 치릅니다.

- **키는 맥을 떠나지 않습니다.** 서명은 앱 하나만 하고, 에이전트는 요청만 합니다.
- **AI 마다 키와 예산이 따로 있습니다.** 누가 무엇을 샀는지 서명으로 남고, 예산 밖의 결제는 창 없이 막힙니다.
- **결제마다 영수증이 남습니다.** 받은 응답의 해시까지 서명해, 프로젝트별 CSV 로 내보냅니다.

함께 들어 있는 데모 판매자 `budu-port` 는 부산항의 파고·조석·터미널 혼잡을 건당 판매합니다.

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
├── src/            화면 (React)
├── src-tauri/      앱 — 키 · 한도 · 서명 · 승인 · 내역
├── budu-mcp/       에이전트용 MCP 서버 — 402 해석 · 재요청
├── shared/         두 Rust 크레이트가 같이 컴파일하는 규칙 · 에이전트 키 · 솔라나 RPC
├── budu-port/      데모 판매자 — 부산항 데이터
└── docs/           구조 · 릴리스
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
