<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center">부산항 업무를 하는 AI 에이전트를 위한 솔라나 지출 통제 지갑</p>

<p align="center">
  <a href="https://github.com/dinggi5/budu/actions/workflows/check.yml"><img src="https://github.com/dinggi5/budu/actions/workflows/check.yml/badge.svg" alt="check" /></a>
</p>

<p align="center">
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기 (개발 중)" />&nbsp;
  <a href="https://dinggi5.github.io/budu/#tx=7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs&net=devnet"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>

<br />

### 30초 요약

> **한 문장:** AI 에이전트가 `x402`로 부산항 데이터를 건당 USDC 결제하되, **AI(`budu-mcp`)나 로컬 설정 파일이 오염돼도 지갑 키 서명 없이는 개인키 열람·임의 명령 주입·한도 우회·Squads v4 회사 금고 상한 초과가 불가능하다.**

| 항목 | 바로 확인 |
|---|---|
| **설치 없이 결제 검증** | [**부두 웹 검증기 (devnet 실결제 1클릭 확인)**](https://dinggi5.github.io/budu/#tx=7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs&net=devnet) — 서버 없이 브라우저가 Solana RPC 직접 조회 |
| **devnet x402 실결제** | [`7sBRWTYe…gffs`](https://explorer.solana.com/tx/7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs?cluster=devnet) (`0.01 USDC` `TransferChecked` + `Memo`) · [실행 기록 & `curl` 확인](docs/DEVNET-PROOF.md) |
| **devnet Squads v4 금고** | [`2AeZpThy…PRop`](https://explorer.solana.com/tx/2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop?cluster=devnet) (`MultisigCreateV2` + `MultisigAddSpendingLimit`) · [PDA·로그 보기](docs/DEVNET-PROOF.md#2-squads-v4-비즈니스-금고--온체인-spendinglimit-등록) |
| **보안 위협 모델 · 공격 테스트** | [**공격 시나리오 B01–B14 차단 증명**](docs/SECURITY.md) — 주체별 최대 피해 표 · 알려진 한계 공개 |
| **구현 규모** | 자동 테스트 **436건 통과**(CI) · Apple 공증 macOS 앱(`v1.4.0`) · 기상청·부산항 실데이터 게이트웨이 |

<br />

### 화면 미리보기

| 홈 · 한도 · 프로젝트 예산 | AI 결제 승인 창 |
| :---: | :---: |
| ![홈 화면](docs/screenshots/01-home.png) | ![AI 결제 승인 창](docs/screenshots/02-approval.png) |

| AI 연결 · 위임장 예산 | 결제 내역 · 중복 절약 · 차단 |
| :---: | :---: |
| ![AI 연결과 예산](docs/screenshots/03-ai-budget.png) | ![결제 내역과 절약](docs/screenshots/04-history-savings.png) |

추가 화면: [데이터 구매처 집계](docs/screenshots/05-sellers.png) · [macOS 메뉴바 팝오버](docs/screenshots/06-menubar.png)

<br />

### 왜 필요한가

부산항 중소 해운·물류사가 입항 준비 보고서 하나를 만들려면 기상청·국립해양조사원·항만 사이트를 사람이 일일이 들어가거나 각 기관마다 API 키를 따로 발급받아야 합니다. AI 에이전트에게 맡기고 싶어도 회원가입과 카드 결제를 대신할 수 없고, 그렇다고 지갑을 통째로 넘기기는 불안합니다.

부두는 **AI 전용 법인카드(비수탁 지갑 + Squads v4 금고)**와 **흩어진 부산항 데이터를 x402로 제공하는 첫 번째 데이터 게이트웨이(`budu-port`)**를 함께 만들어, AI가 건당 소액의 USDC로 필요한 데이터를 직접 사 오고 통제권과 온체인 영수증은 기업에 남기는 구조를 구현했습니다.

또한 부두는 특정 서버에 묶인 폐쇄형 지갑이 아닙니다. 개방형 `x402` 표준을 따르기 때문에, 앞으로 국내외 해운·물류·공공 데이터 제공자가 x402 판매 서버를 열수록 별도 연동 없이 부두 지갑 하나로 바로 결제할 수 있습니다.

<br />

### 부두가 하는 일

**1. AI가 스스로 구매 · 중복 지출 자동 절약**<br />
파고·조석·터미널 혼잡 같은 부산항 실데이터를 AI가 필요에 따라 건당 결제하고, 판매자가 설정한 신선도(`Cache-Control`) 안의 재호출은 0원으로 응답 캐시해 중복 결제를 막습니다.<br />
`x402 V2` `MCP` `응답 캐시` `절약 집계`

**2. 로컬 다층 통제 + 온체인 Squads v4 비즈니스 금고**<br />
결제당·일일 한도, AI별 서명 위임장(예산·기간·허용 판매자), 앱 외부 설정 변조 탐지(`seal.rs`), 비밀번호 승인 창으로 지출을 통제합니다. 회사 본체 자금은 **Squads v4 온체인 금고**에 두고 정해진 `SpendingLimit` 주기·상한 안에서만 운영 지갑으로 충전합니다.<br />
`AI 예산(위임장)` `설정 보호(seal.rs)` `Squads v4 SpendingLimit` `긴급 잠금`

**3. 누구나 검증하는 온체인 기록**<br />
모든 결제가 솔라나 온체인에 남고, 결제 메모의 위임장 해시·조달 영수증(응답 SHA-256)·회사 도메인(`/.well-known/budu.json`)을 서버 없는 [웹 검증 페이지](https://dinggi5.github.io/budu)에서 누구나 7항목으로 검증할 수 있습니다.<br />
`메모 해시` `조달 영수증` `회사 도메인 증명` `프로젝트별 CSV`

<br />

### 보안 요약 — 공격 시나리오 vs 차단 증명

세 프로세스(`AI 에이전트` ↔ `budu-mcp` ↔ `Budu.app`)를 신뢰 경계로 분리하고, 모든 핵심 방어 장치를 자동 테스트로 고정했습니다.

| 공격 시나리오 | 부두의 차단 장치 | 검증 근거 |
|---|---|---|
| 블라인드 서명 / `Approve`·`SetAuthority` 임의 명령 주입 | 닫힌 v0 메시지 직접 조립 + 바이트 역파싱 자체 검증 (`svm_x402.rs`) | **B01** (`verify_rejects_any_tampering`, 공식 바이트 100% 일치) |
| 앱 외부에서 설정 파일(한도·화이트리스트·AI 키) 몰래 완화 | 계정 0 서명 `seal.json` + `wallet.enc` v4 AES-GCM AAD 바인딩 | **B02 · B06** (`danger_regardless_of_autopay`, `protected_mark_survives_version_edits`) |
| 한도 초과 · 정수 오버플로 · 중복 환불 · 미래 날짜 조작 | 승인 전 선차단, 서명 시점 한도 선예약, 기록당 환불 1회 제한 | **B03** (`enforce_caps_rejects_over_daily`, `refund_once_per_record`) |
| 부두 지갑 탈취 시 회사 본체 자금 유출 시도 | 본체 자금은 **Squads v4 Vault PDA** 격리, 온체인 `SpendingLimit` 상한만 충전 | **B04** (`spending_limit_use_build_verify_and_tamper_detection`) |
| 악성 판매자 302 리다이렉트로 `PAYMENT-SIGNATURE` 헤더 탈취 | 결제 재요청 리다이렉트 전면 금지 · 비암호화 평문 HTTP 차단 | **B10** (`paid_retry_does_not_follow_redirects`, `payment_only_over_https_or_loopback`) |
| 승인 창 띄운 뒤 요청 바꿔치기(TOCTOU) · 미등록 AI 사칭 | 승인 원문 스냅샷 대조 · 에이전트 Ed25519 요청 서명 4분류 검증 | **B05 · B07** (`approval_refuses_a_request_swapped_under_the_same_id`) |

전체 주체별 위협 모델, 공격 테스트 **B01–B14**, 알려진 한계(남은 틈)는 **[docs/SECURITY.md](docs/SECURITY.md)** 에 정리되어 있습니다.

<br />

### 작동 방식

0. 이용자가 부두 앱의 «AI 연결»에서 Claude Code, Codex, Antigravity 등을 연결하고 AI 예산(위임장)을 서명합니다.
1. AI가 판매 서버에 데이터를 요청하면, 판매 서버가 `402 Payment Required`로 결제를 요구합니다.
2. `budu-mcp`가 결제 조건을 지갑에 넘기고, `Budu.app`이 한도·위임장·설정을 재대조한 뒤 승인 창을 띄웁니다.
3. 이용자가 승인(또는 열린 예산 안 자동 승인)하면 지갑이 v0 트랜잭션을 조립·검증·서명해 결제하고 데이터를 받습니다.

이때 결제 서명은 사용자 기기 안 `Budu.app`에서만 일어나며, AI 에이전트와 `budu-mcp`는 개인키·비밀번호를 본 적이 없습니다.

<br />

### 구현 현황과 현재 범위

| 요소 | 실제 구현 및 검증 |
| :--- | :--- |
| **비수탁 로컬 지갑** | BIP-39 → SLIP-0010 Ed25519 · Argon2id + AES-256-GCM 암호화 (`wallet.enc` v4) |
| **x402 V2 결제 코어** | 솔라나 v0 메시지 손 직렬화 — 공식 `@x402/svm` 골든 벡터와 1바이트 단위 일치, devnet 실정산 완료 |
| **Squads v4 비즈니스 금고** | `SQDS4ep…pCf` PDA·Borsh 손 직렬화 + 역파서 검증, devnet 금고·`SpendingLimit` 실생성 완료 |
| **부산항 실데이터 (`budu-port`)** | 기상청·공공 API 실관측 연동 · 응답 캐시(`Cache-Control`) · 묶음 `/busan-arrival-brief` |
| **무서버 웹 검증기** | 정적 페이지(`docs/`), Rust 정답 벡터와 JS 검증기 21건 교차 테스트 통과 |
| **배포 앱** | Apple Developer ID 서명 · 공증 완료 macOS DMG (`v1.4.0`) |

**현재 범위의 한계**
- 결제는 **x402 V2 · Solana · USDC `exact`** 단일 규격을 지원하며, 앱은 현재 **macOS (Apple Silicon)** 전용입니다(Windows 개발 중).
- AI별 위임장과 일일 한도는 로컬 앱에서 강제하고(온체인 검증은 메모 해시·서명으로 수행), 온체인 자금 상한 강제는 **Squads v4 `SpendingLimit`** 계층이 담당합니다.
- `seal.json` 되감기(앱 재시작 간)와 동일 OS 사용자 권한 파일 경계는 [docs/SECURITY.md §4](docs/SECURITY.md#4-알려진-한계-남은-틈--정직하게-공개)에 상세히 공개합니다.

<br />

### 테스트 해보기 (데브넷 · 5분)

1. [최신 DMG](https://github.com/dinggi5/budu/releases/latest)를 받아 응용 프로그램 폴더로 옮깁니다. (설치 없이 확인하려면 [웹 검증기 1클릭 예시](https://dinggi5.github.io/budu/#tx=7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs&net=devnet)를 여세요.)
2. 설정 → 네트워크에서 Devnet을 고르고, [faucet.circle.com](https://faucet.circle.com)에서 데브넷 테스트용 USDC를 받습니다.
3. «AI 연결»에서 Claude Code, Codex, Antigravity 등의 AI를 연결합니다.
4. AI 에이전트에게 «부산항 입항 브리핑 사 줘»라고 하면 승인 창이 뜹니다.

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

```text
 AI 에이전트 ── MCP ──▶  budu-mcp          ~/.budu          Budu.app
                         HTTP · 402 해석  ── 결제 요청 ──▶   키 보관 · 한도 · seal 보호 · 승인 창
                         키 없음          ◀── 결과 ────────  조립 → 자체 검증 → 서명
                                                             정산 확인 · 내역 · Squads v4 금고
```

```text
budu/
├── src/                    화면 (React)
├── src-tauri/              앱 — 키 · 한도 · 설정 보호(seal) · 서명 · 승인 · Squads v4 금고
├── packages/
│   ├── budu-mcp/           에이전트용 MCP 서버 — 402 해석 · 응답 캐시 · 리다이렉트 가드
│   ├── budu-shared/        앱과 MCP 공유 크레이트 — 규칙 · 에이전트 키 · 솔라나 RPC
│   └── budu-port/          데모 판매자 — 부산항 실데이터(파고·조석·혼잡·입항 묶음)
└── docs/                   구조(ARCHITECTURE) · 보안(SECURITY) · devnet 증명 · 웹 검증기
```

문서 안내: [아키텍처 상세](docs/ARCHITECTURE.md) · [위협 모델 및 공격 테스트](docs/SECURITY.md) · [devnet 온체인 실행 기록](docs/DEVNET-PROOF.md) · [릴리스/공증 절차](docs/RELEASE.md)

<br />

### 개발 및 전체 검증

```bash
npm ci
npm run sidecars
npm run tauri dev
```

```bash
npm run check   # 디자인 규칙 · tsc · clippy(-D warnings) · 자동 테스트 436건
```

<br />

### 라이선스 및 정책

[MIT](LICENSE) · [서비스 약관](TERMS.md) · [개인정보 처리방침](PRIVACY.md)

이름과 로고는 라이선스에 포함되지 않으며, 허락 없이 쓸 수 없습니다.

<br />

<p align="center">
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기 (개발 중)" />&nbsp;
  <a href="https://dinggi5.github.io/budu/#tx=7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs&net=devnet"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>
