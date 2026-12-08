<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center">부산항 업무를 하는 AI 에이전트를 위한 솔라나 지출 통제 지갑</p>

<p align="center">
  <a href="https://github.com/dinggi5/budu/actions/workflows/check.yml"><img src="https://github.com/dinggi5/budu/actions/workflows/check.yml/badge.svg" alt="check" /></a>
  <a href="https://github.com/dinggi5/budu/wiki"><img src="https://img.shields.io/badge/Wiki-%EA%B8%B0%EC%88%A0%20%C2%B7%20%EB%B3%B4%EC%95%88%20%EB%AC%B8%EC%84%9C-004B95" alt="Wiki 기술·보안 문서" /></a>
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
| **mainnet x402 실결제** | [`3ehsuMkZ…BZHu`](https://explorer.solana.com/tx/3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu) (0.06 USDC · 위임장 메모 포함) · [실행 기록과 `curl` 확인 (Wiki)](https://github.com/dinggi5/budu/wiki/Onchain-Proofs) |
| **devnet Squads v4 금고** | [`2AeZpThy…PRop`](https://explorer.solana.com/tx/2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop?cluster=devnet) (금고 생성 · 한도 등록) · [구조와 PDA 로그 (Wiki)](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault) |
| **기술 · 보안 위키** | [**보안 모델 · 공격 테스트 B01–B19 · 아키텍처 전체 보기 →**](https://github.com/dinggi5/budu/wiki) |
| **자동 검사 · 배포** | 자동 테스트 **551건 통과**(CI · macOS/Windows) · Apple 공증 macOS 앱 · Windows 설치본(`v1.5.3`) · 기상청·부산항 실데이터 연동 |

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

### 작동 방식

0. 이용자가 부두 앱의 «AI 연결»에서 Claude Code, Codex, Antigravity 등을 연결하고 AI 예산(위임장)을 서명합니다.
1. AI가 판매 서버에 데이터를 요청하면, 판매 서버가 `402 Payment Required`로 결제를 요구합니다.
2. `budu-mcp`가 결제 조건을 지갑에 넘기고, `Budu.app`이 한도·위임장·설정 무결성을 재대조한 뒤 승인 창을 띄웁니다.
3. 이용자가 승인하면 지갑이 v0 트랜잭션을 직접 조립·역파서 검증·시뮬레이션·서명해 결제하고 데이터를 받습니다.

이때 트랜잭션 서명은 사용자 기기 안 `Budu.app`에서만 일어나며, AI 에이전트와 `budu-mcp`는 개인키·비밀번호를 보지 못합니다.

<p align="center">
  <img src=".github/readme/architecture.svg" width="100%" alt="부두 아키텍처" />
</p>

<br />

### 보안 핵심 요약

판매자와 통신하는 프로세스(`budu-mcp`)와 키를 보관하는 앱(`Budu.app`)을 분리하고, **공격 시나리오 B01–B19**와 전체 자동 테스트 **551건**을 CI(macOS · Windows)에서 매 커밋 검증합니다.

| 방어 계층 | 핵심 장치 | Wiki 상세 |
| :--- | :--- | :--- |
| **프로세스 · 자금 격리** | `budu-mcp`(키 없음) ↔ `Budu.app`(Argon2id + AES-256-GCM) 분리 · 회사 본체 자금은 Squads v4 온체인 `SpendingLimit` 금고에 격리 | [보안 모델](https://github.com/dinggi5/budu/wiki/Security-Model) · [Squads v4 금고](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault) |
| **서명 전 검증 · 시뮬레이션** | 닫힌 4명령 v0 직접 조립(공식 `@x402/svm` 바이트 100% 일치) · 독립 역파서 검증 · `simulateTransaction` 전후 잔액 변화 대조(fail-closed) | [x402 결제 · 시뮬레이션](https://github.com/dinggi5/budu/wiki/x402-Payment-and-Settlement) |
| **변조 · 공격 상시 탐지** | 계정 0 서명 설정 보호(`seal.json` + `wallet.enc` v4 AAD) · 연타/금액 변조 차단 · 판매자 주소 고정 · 유사 주소 경고(`similar.rs`) · 외부 응답 출처 추적(`taint.rs`) | [공격 테스트 B01–B19](https://github.com/dinggi5/budu/wiki/Security-Test-Matrix) |
| **감사 · 기밀 프라이버시** | 원천 API 메타 영수증(`source_hash` · `verify_url`) · 기밀 메타데이터 솔트 SHA-256 / X25519 암호화 첨부 · 무서버 웹 검증기 9항목 · `did:web` 도메인 증명 | [위임장 · X25519 · 웹 검증기](https://github.com/dinggi5/budu/wiki/Identity-Verification-and-Privacy) |

<br />

### 구현 현황

| 영역 | 실제 구현 및 검증 (`v1.5.3`) |
| :--- | :--- |
| **비수탁 지갑 · x402 코어** | BIP-39/SLIP-0010 · Argon2id/AES-256-GCM(`wallet.enc` v4) · v0 메시지 손 직렬화(`@x402/svm` 바이트 100% 일치) · mainnet·devnet 실정산 완료 |
| **Squads v4 비즈니스 금고** | `SQDS4ep…pCf` PDA·Borsh 손 직렬화 + 역파서 검증 · devnet 금고 및 온체인 `SpendingLimit` 실생성 완료 |
| **부산항 실데이터 (`budu-port`)** | 기상청·공공 API 실관측 연동 · 성공 후 정산(Pay-on-Success) · 메타 영수증(`source_hash` · `verify_url`) · 응답 캐시 · `/busan-arrival-brief` |
| **무서버 웹 검증기 · 배포 앱** | 정적 페이지 9항목 검증(X25519 로컬 복호화 · Rust 교차 테스트 23건) · Apple 공증 macOS DMG · 자동 업데이트 · Windows NSIS 설치본 |

> 지원 범위(`x402` V2 Solana USDC `exact`, macOS · Windows)와 세부 사항·남아 있는 한계는 [아키텍처 및 지원 범위 (Wiki)](https://github.com/dinggi5/budu/wiki/Architecture#6-현재-지원-범위-및-구조적-제약)와 [보안 모델 · 한계 (Wiki)](https://github.com/dinggi5/budu/wiki/Security-Model#4-남아-있는-한계)에서 확인할 수 있습니다.

<br />

### 기술 · 보안 위키 (Documentation)

상세한 아키텍처, 프로토콜 명세, 공격 차단 테스트 기록, 온체인 실행 증명과 배포 절차는 [**GitHub Wiki**](https://github.com/dinggi5/budu/wiki)에 체계적으로 정리해 두었습니다.

| 문서 | 다루는 내용 |
| :--- | :--- |
| [**시스템 아키텍처 & 신뢰 경계**](https://github.com/dinggi5/budu/wiki/Architecture) | 3개 프로세스 분리, 결제 시퀀스 다이어그램, 기술 스택·디렉터리 지도, `~/.budu/` 파일 명세 |
| [**x402 결제 · 시뮬레이션 · 정산**](https://github.com/dinggi5/budu/wiki/x402-Payment-and-Settlement) | v0 4명령 손 직렬화, 서명 전 `simulateTransaction`, `budu-port` Pay-on-Success, 응답 캐시, 정산 확정 규칙 |
| [**Squads v4 온체인 금고**](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault) | 페이실리테이터 실측 근거, Vault PDA / `SpendingLimit`, Borsh 손 직렬화 및 역파서 검증 |
| [**보안 모델 · 다층 방어 · 한계**](https://github.com/dinggi5/budu/wiki/Security-Model) | 주체별 위협 모델, 설정 보호(`seal.rs`), 상시 안전장치 4종, 남아 있는 한계 |
| [**공격 시나리오 테스트 (B01–B19)**](https://github.com/dinggi5/budu/wiki/Security-Test-Matrix) | B01–B19 공격별 기대 결과·구현 파일·테스트 매핑 및 `npm run check` 551건 재현 |
| [**위임장 · 원천 증빙 · X25519 · 웹 검증기**](https://github.com/dinggi5/budu/wiki/Identity-Verification-and-Privacy) | 에이전트 키·위임장·조달 영수증, `source_hash`, X25519 암호화 규격, `Budu Verify` 9항목 |
| [**Mainnet · Devnet 온체인 실행 기록**](https://github.com/dinggi5/budu/wiki/Onchain-Proofs) | Mainnet x402 실결제 TX, Devnet Squads 금고 PDA, 1클릭 웹 검증 및 `curl` 확인 |
| [**개발 · CI 검증 · 배포 및 서명**](https://github.com/dinggi5/budu/wiki/Build-and-Release) | `npm run check`, macOS 서명·공증, Windows NSIS·코드 서명, `budu-port` Docker 배포 |

<br />

### 테스트 해보기 (데브넷 · 5분)

1. [최신 설치 파일(macOS DMG · Windows 설치본)](https://github.com/dinggi5/budu/releases/latest)을 받아 설치합니다. (설치 없이 확인하려면 [웹 검증기 1클릭 예시](https://dinggi5.github.io/budu/)나 [앱 체험하기](https://dinggi5.github.io/budu/demo/)를 여세요.)
2. 설정 → 네트워크에서 Devnet을 고르고, [faucet.circle.com](https://faucet.circle.com)에서 데브넷 테스트용 USDC를 받습니다.
3. «AI 연결»에서 Claude Code, Codex, Antigravity 등의 AI를 연결합니다.
4. AI 에이전트에게 "부산항 입항 브리핑 사 줘"라고 하면 승인 창이 뜹니다.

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
