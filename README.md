<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center">부산항 업무를 하는 AI 에이전트를 위한 솔라나 지출 통제 지갑</p>

<p align="center">
  <a href="https://github.com/dinggi5/budu/actions/workflows/check.yml"><img src="https://github.com/dinggi5/budu/actions/workflows/check.yml/badge.svg" alt="check" /></a>
</p>

<p align="center">
  <a href="https://dinggi5.github.io/budu/demo/"><img src=".github/readme/btn-demo.svg" height="44" alt="앱 체험하기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기" /></a>&nbsp;
  <a href="https://dinggi5.github.io/budu/"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>

<br />

### 한눈에 보기

'부두'는 부산항 업무를 하는 AI 에이전트 전용 솔라나 블록체인 지갑입니다. AI 에이전트가 '부두'의 `x402` 결제 기능을 통해 USDC 등 스테이블 코인을 지불하여 부산항 무역에 필요한 데이터를 호출할 수 있습니다. 이때 AI에게 지갑을 통째로 맡기면 사고가 나기 쉬워, AI(`budu-mcp`)나 설정 파일이 외부에서 조작되더라도 **지갑(`Budu.app`) 서명 없이는 개인키가 새지 않도록 하고, 한도 설정 기능을 넣어 한도 상한을 넘는 결제는 거부**하도록 만들었습니다.

| 항목 | 바로 확인 |
| :--- | :--- |
| **설치 없이 결제 검증** | [**부두 웹 검증기 (mainnet 실결제 예시 · 최대 9항목)**](https://dinggi5.github.io/budu/) — 별도 서버 없이 브라우저가 솔라나 RPC·회사 도메인을 직접 조회하고 암호화된 비즈니스 첨부를 로컬 복호화합니다 |
| **mainnet x402 실결제** | [`3ehsuMkZ…BZHu`](https://explorer.solana.com/tx/3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu) (0.06 USDC · 위임장 메모 포함) · [실행 기록과 `curl` 확인](docs/MAINNET-PROOF.md) |
| **devnet Squads v4 금고** | [`2AeZpThy…PRop`](https://explorer.solana.com/tx/2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop?cluster=devnet) (금고 생성 · 한도 등록) · [PDA·로그 보기](docs/DEVNET-PROOF.md#2-squads-v4-비즈니스-금고--온체인-spendinglimit-등록) |
| **보안 모델과 공격 테스트** | [**공격 시나리오 B01–B19 차단 기록**](docs/SECURITY.md) — 서명 전 시뮬레이션·기밀 데이터 암호화 첨부·위협 모델과 남아 있는 한계를 정리했습니다 |
| **자동 검사** | 자동 테스트 **551건 통과**(CI · macOS/Windows) · Apple 공증 macOS 앱 · Windows 설치본(`v1.5.3`) · 기상청·부산항 실데이터 연동 |

<br />

### 화면 미리보기

| 홈 | AI 결제 승인 창 |
| :---: | :---: |
| ![홈 화면](docs/screenshots/01-home.png) | ![AI 결제 승인 창](docs/screenshots/02-approval.png) |

| AI 에이전트 연결 | 결제 내역 |
| :---: | :---: |
| ![AI 연결과 예산](docs/screenshots/03-ai-budget.png) | ![결제 내역과 절약](docs/screenshots/04-history-savings.png) |

<br />

### 왜 필요한가

부산항 중소 해운·물류사가 입항 준비 보고서 하나를 만들려면 기상청·국립해양조사원·항만 사이트를 사람이 일일이 들어가거나 각 기관마다 API 키를 따로 발급받아야 합니다. AI 에이전트에게 맡기고 싶어도 회원가입과 카드 결제를 대신할 수 없고, 그렇다고 지갑을 통째로 넘기기는 불안합니다.

부두는 <strong>AI 전용 법인카드(비수탁 지갑 + Squads v4 금고)</strong>와 <strong>흩어진 부산항 데이터를 x402로 제공하는 첫 번째 데이터 게이트웨이(<code>budu-port</code>)</strong>를 함께 만들어, AI가 건당 소액의 USDC로 필요한 데이터를 직접 사 오고 통제권과 온체인 영수증은 기업에 남기는 구조를 구현했습니다.

또한 부두는 특정 서버에 묶인 폐쇄형 지갑이 아닙니다. 개방형 `x402` 표준을 따르기 때문에, 앞으로 국내외 해운·물류·공공 데이터 제공자가 x402 판매 서버를 열수록 별도 연동 없이 부두 지갑 하나로 바로 결제할 수 있습니다.

<br />

### 부두가 하는 일

**1. AI가 스스로 구매 · 성공 후 정산 · 중복 지출 자동 절약**<br />
파고·조석·터미널 혼잡 같은 부산항 실데이터를 AI가 필요에 따라 건당 결제합니다. 부두 게이트웨이(`budu-port`)는 원천 API 응답을 검증한 뒤에만 정산해 장애 시 0원을 보장하며, 판매자 신선도(`Cache-Control`) 안의 재호출은 0원으로 응답 캐시합니다.<br />
`x402 V2` `MCP` `성공 후 정산(Pay-on-Success)` `응답 캐시`

**2. 서명 전 시뮬레이션 · 로컬 다층 통제 · 온체인 Squads v4 금고**<br />
서명 직전에 솔라나 노드 시뮬레이션(`simulateTransaction`)으로 전후 잔액 변화를 검증·미리보기하고, 결제당·일일 한도, AI별 서명 위임장, 설정 변조 탐지(`seal.rs`), 비밀번호 승인으로 지출을 통제합니다. 회사 본체 자금은 **Squads v4 온체인 금고**의 `SpendingLimit` 안에서만 충전합니다.<br />
`서명 전 시뮬레이션` `AI 예산(위임장)` `설정 보호(seal.rs)` `Squads v4 SpendingLimit`

**3. 누구나 검증하는 온체인 기록 · 원천 API 메타 영수증 · 기밀 첨부 암호화**<br />
정산 완료 응답에 1클릭 검증 링크(`verify_url`)와 원천 API 수신 바이트 SHA-256(`source_hash`)을 실어 주며, 선박명·B/L·인보이스 같은 기밀 메타데이터는 평문 대신 솔트 SHA-256 해시 또는 X25519 암호문으로 기록해 [웹 검증 페이지](https://dinggi5.github.io/budu) 9항목에서 권한 있는 감사자만 브라우저 로컬로 복호화합니다.<br />
`메모 해시` `X25519 기밀 첨부` `조달 영수증` `메타 영수증(source_hash)` `회사 도메인 증명` `프로젝트별 CSV`

<br />

### 보안과 차단 테스트

판매자와 통신하는 프로세스(`budu-mcp`)와 키를 보관하는 앱(`Budu.app`)을 나누고, 예상되는 공격 경로마다 자동 테스트를 붙여 막아 두었습니다.

| 공격 시나리오 | 막는 방식 | 상세 |
| :--- | :--- | :--- |
| 블라인드 서명이나 `Approve`·`SetAuthority` 같은 임의 명령 주입 | v0 메시지를 직접 조립하고 서명 전 역파싱으로 다시 확인합니다 | [B01 · `svm_x402.rs`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 앱 밖에서 한도·화이트리스트·AI 키 설정을 몰래 풀어 놓기 | 계정 0 서명(`seal.json`)과 `wallet.enc` v4 인증 데이터로 변조를 잡습니다 | [B02 · `seal.rs`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 한도 초과, 오버플로, 중복 환불, 날짜 조작으로 한도 넘기기 | 승인 창 전에 먼저 막고, 서명 순간 한도를 잡으며 환불은 1회만 허용합니다 | [B03 · `limits`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 부두 지갑이 털렸을 때 회사 본체 자금까지 빼 가려는 시도 | 본체 자금은 Squads v4 금고에 두고, 온체인 `SpendingLimit` 안에서만 충전합니다 | [B04 · `vault`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 악성 판매자가 302 리다이렉트로 결제 헤더를 가로채려는 시도 | 결제 재요청 때는 리다이렉트를 따라가지 않으며, 평문 HTTP도 막습니다 | [B10 · `budu-mcp`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 승인 창을 띄운 뒤 요청을 바꿔치기하거나 미등록 AI를 사칭하기 | 승인 시점 원문과 다시 대조하고, AI별 Ed25519 키 서명을 확인합니다 | [B05 · B07](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 판매자에게 회사 총예산·다른 거래처 목록이 노출되는 문제 | 결제 재요청에서 위임장 전문 헤더를 제거하고, 사후에는 온체인 메모 해시 또는 서명된 영수증으로 검증합니다 | [이슈 #61](https://github.com/dinggi5/budu/issues/61) · [PR #63](https://github.com/dinggi5/budu/pull/63) |
| 금액을 조금씩 바꿔 연달아 결제하거나 침해된 판매자 도메인이 받는 주소를 바꿔치기 | 10분 내 금액 변경 반복·4회 초과 연속 결제·판매자 주소 변경을 감지하면 자율 결제를 멈추고 승인 창에 경고합니다 | [B15 · B16](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 앞뒤 글자만 같은 가짜 주소(주소 오염)로 송금·주소록 등록·결제 승인 유도 | 로컬 주소 코퍼스(계정·서명 화이트리스트·결제/송금 내역)와 대조해 다른 글자를 빨간색으로 강조하고 확인 체크 전 승인을 막습니다 | [B17 · `similar.rs`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 외부 응답·웹 본문의 간접 프롬프트 인젝션으로 다른 사이트·주소 연쇄 결제 유도 | `budu-mcp`가 응답·리다이렉트의 다른 출처 URL·주소를 15분간 추적해 서명에 싣고, 자율·예산·자동 학습을 막은 뒤 승인 창에 경고합니다 | [B18 · `taint.rs`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |
| 예상과 다른 잔액 유출·실패 거래·변조된 토큰 계좌에 서명되는 위험 | x402 결제·금고 충전·직접 송금 모두 서명 직전 `simulateTransaction`으로 같은 슬롯의 전후 잔액 변화를 대조하고, 어긋나거나 실패하면 서명을 차단(fail-closed)하며 승인 화면에 미리보기를 표시합니다 | [PR #97](https://github.com/dinggi5/budu/pull/97) · `simulate.rs` |
| 업스트림 공공 API 장애·지연 시 빈 응답에 과금되거나 `"error"` 문구로 무료 우회 | 부두 게이트웨이가 9.5초 마감 안에 원천 응답과 필수 스키마를 검증한 뒤에만 정산하고, 실패·시간 초과 시 0 USDC 미정산(504/502)을 반환합니다 | [PR #98](https://github.com/dinggi5/budu/pull/98) · `pay-on-success.mjs` |
| 데이터 출처·원문 위변조 및 검증 링크에 다른 네트워크·파라미터 주입 | 정산 완료 응답에 수신 원문 바이트 SHA-256(`source_hash`)과 공식 `verify_url`을 싣고, MCP가 정산 tx·체인과 정확히 일치할 때만 서명 영수증에 고정하며 웹 검증기에서 게이트웨이 보고와 원천 기관 검증을 구분합니다 | [PR #99](https://github.com/dinggi5/budu/pull/99) · `source.rs` |
| 선박명·B/L·인보이스 등 비즈니스 기밀이 온체인 평문 메모로 영구 노출되는 위험 | 솔트 SHA-256 해시 또는 X25519+HKDF-SHA256+AES-256-GCM 암호화로만 기록(개인키는 기기 미저장 1회 표시)하고, 웹 검증기에서 네이티브 WebCrypto X25519로 브라우저 안에서만 복호화합니다 | [B19 · `biz_memo.rs`](docs/SECURITY.md#3-공격-시나리오별-차단-테스트-결과표-b01b19) |

세부 사항 및 한계는 [docs/SECURITY.md](docs/SECURITY.md)에 정리해 두었습니다.

<br />

### 작동 방식

0. 이용자가 부두 앱의 «AI 연결»에서 Claude Code, Codex, Antigravity 등을 연결하고 AI 예산(위임장)을 서명합니다.
1. AI가 판매 서버에 데이터를 요청하면, 판매 서버가 `402 Payment Required`로 결제를 요구합니다.
2. `budu-mcp`가 결제 조건을 지갑에 넘기고, `Budu.app`이 한도·위임장·설정을 재대조한 뒤 승인 창을 띄웁니다.
3. 이용자가 승인하면 지갑이 트랜잭션을 조립·자체 검증·시뮬레이션·서명해 결제하고 데이터를 받습니다.

이때 트랜잭션 서명은 사용자 기기 안 `Budu.app`에서만 일어나며, AI 에이전트와 `budu-mcp`는 개인키·비밀번호를 보지 못합니다.

<br />

### 구현 현황과 현재 범위

| 요소 | 실제 구현 및 검증 |
| :--- | :--- |
| **비수탁 로컬 지갑** | BIP-39 → SLIP-0010 Ed25519 · Argon2id + AES-256-GCM 암호화 (`wallet.enc` v4) |
| **x402 V2 결제 코어** | 솔라나 v0 메시지 손 직렬화 — 공식 `@x402/svm` 골든 벡터와 1바이트 단위 일치, mainnet·devnet 실정산 완료 |
| **Squads v4 비즈니스 금고** | `SQDS4ep…pCf` PDA·Borsh 손 직렬화 + 역파서 검증, devnet 금고·`SpendingLimit` 실생성 완료 |
| **부산항 실데이터 (`budu-port`)** | 기상청·공공 API 실관측 연동 · 성공 후 정산(Pay-on-Success) · 응답 메타 영수증(`verify_url`·`source_hash`) · 응답 캐시 · 묶음 `/busan-arrival-brief` |
| **무서버 웹 검증기** | 정적 페이지(`docs/`), 9항목(원천 API 증빙·X25519 로컬 복호화 포함) · Rust 정답 벡터와 JS 검증기 23건 교차 테스트 통과 |
| **배포 앱** | Apple Developer ID 서명 · 공증 완료 macOS DMG · 앱 내 자동 업데이트 · Windows NSIS 설치본 (`v1.5.3`) |

**현재 범위의 한계**
- 결제는 **x402 V2 · Solana · USDC `exact`** 단일 규격을 지원하며, macOS(Apple Silicon)와 Windows(x64 · 현재 미서명, 코드 서명 승인 대기 중)를 지원합니다.
- AI별 위임장과 일일 한도는 로컬 앱에서 강제하고(온체인 검증은 메모 해시·서명으로 수행), 온체인 자금 상한 강제는 **Squads v4 `SpendingLimit`** 계층이 담당합니다.
- 그 외 세부 사항 및 한계는 [docs/SECURITY.md §4](docs/SECURITY.md#4-남아-있는-한계)에 정리해 두었습니다.

<br />

### 테스트 해보기 (데브넷 · 5분)

1. [최신 설치 파일(macOS DMG · Windows 설치본)](https://github.com/dinggi5/budu/releases/latest)을 받아 설치합니다. (설치 없이 확인하려면 [웹 검증기 1클릭 예시](https://dinggi5.github.io/budu/)를 여세요.)
2. 설정 → 네트워크에서 Devnet을 고르고, [faucet.circle.com](https://faucet.circle.com)에서 데브넷 테스트용 USDC를 받습니다.
3. «AI 연결»에서 Claude Code, Codex, Antigravity 등의 AI를 연결합니다.
4. AI 에이전트에게 "부산항 입항 브리핑 사 줘"라고 하면 승인 창이 뜹니다.

<br />

### 기술 스택

| 구분 | 기술 |
| :--- | :--- |
| 앱 | Tauri 2 · Rust (`src-tauri/`) |
| 화면 | React 19 · TypeScript · Tailwind CSS 4 · Vite (`src/`) |
| 에이전트 연결 | MCP (stdio, `rmcp` · `packages/budu-mcp/`) |
| 결제 · 스마트 계정 | x402 V2 `exact` · Solana USDC (SPL Token) · Squads v4 (`SpendingLimit`) |
| 서명 · 직렬화 | Ed25519 · Solana v0 메시지 / Offchain Message v0 / Squads Borsh 손 직렬화 |
| 데모 판매자 | Node · Express 5 · `@x402/express` · `@solana/kit` (`packages/budu-port/`) |
| 웹 검증기 | Vanilla ES Modules · WebCrypto Ed25519 · Zero-server GitHub Pages (`docs/`) |

<br />

### 아키텍처

<p align="center">
  <img src=".github/readme/architecture.svg" width="100%" alt="부두 아키텍처" />
</p>

```text
budu/
├── src/                    화면 (React)
├── src-tauri/              앱 — 키 · 한도 · 설정 보호(seal) · 서명 · 승인 · Squads v4 금고
├── packages/
│   ├── budu-mcp/           에이전트용 MCP 서버 — 402 해석 · 응답 캐시 · 리다이렉트 가드
│   ├── budu-shared/        앱과 MCP 공유 크레이트 — 규칙 · 에이전트 키 · 솔라나 RPC
│   └── budu-port/          데모 판매자 — 부산항 실데이터(파고·조석·혼잡·입항 묶음)
└── docs/                   구조(ARCHITECTURE) · 보안(SECURITY) · mainnet/devnet 증명 · 웹 검증기
```

문서 안내: [아키텍처 상세](docs/ARCHITECTURE.md) · [위협 모델 및 공격 테스트](docs/SECURITY.md) · [mainnet 온체인 실행 기록](docs/MAINNET-PROOF.md) · [devnet 온체인 실행 기록](docs/DEVNET-PROOF.md) · [릴리스/공증 절차](docs/RELEASE.md) · [코드 서명 정책](docs/CODE-SIGNING-POLICY.md)

<br />

### 개발 및 전체 검증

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

[MIT](LICENSE) · [서비스 약관](TERMS.md) · [개인정보 처리방침](PRIVACY.md) · [코드 서명 정책](docs/CODE-SIGNING-POLICY.md)

Windows release builds use free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

<br />

<p align="center">
  <a href="https://dinggi5.github.io/budu/demo/"><img src=".github/readme/btn-demo.svg" height="44" alt="앱 체험하기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기" /></a>&nbsp;
  <a href="https://dinggi5.github.io/budu/"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>
