<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center">부산항 업무를 하는 AI 에이전트를 위한 솔라나 지출 통제 지갑</p>

<p align="center">
  <a href="https://github.com/dinggi5/budu/actions/workflows/check.yml"><img src="https://img.shields.io/github/actions/workflow/status/dinggi5/budu/check.yml?branch=main&label=CI%20check&logo=github&labelColor=4E5968&color=004B95" alt="CI check" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/wiki"><img src="https://img.shields.io/static/v1?label=Wiki&message=%EA%B8%B0%EC%88%A0%20%C2%B7%20%EB%B3%B4%EC%95%88%20%EB%AC%B8%EC%84%9C&color=004B95&labelColor=4E5968" alt="Wiki 기술·보안 문서" /></a>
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

앱을 설치하지 않아도 아래 링크에서 실제 화면 체험, 결제 검증, 온체인 실행 기록을 바로 미리 볼 수 있습니다.

| 미리보기 · 실물 확인 | 설명 |
| :--- | :--- |
| [**웹에서 앱 체험하기**](https://dinggi5.github.io/budu/demo/) | 설치 없이 브라우저에서 부두 지갑 화면과 AI 결제 승인 흐름을 직접 눌러 볼 수 있는 인터랙티브 데모 |
| [**웹에서 결제 검증하기**](https://dinggi5.github.io/budu/) | 실제 메인넷 결제 예시 1클릭 검증(최대 9항목) — 브라우저가 솔라나 RPC·회사 도메인을 직접 조회하고 기밀 첨부를 로컬 복호화 |
| [**메인넷 x402 실결제 기록**](https://explorer.solana.com/tx/3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu) | AI 에이전트가 솔라나 메인넷에서 부산항 데이터를 `0.06 USDC`로 실제 결제한 온체인 기록 · [`curl` 확인 (Wiki)](https://github.com/dinggi5/budu/wiki/Onchain-Proofs) |
| [**메인넷 Squads v4 금고 실충전**](https://explorer.solana.com/tx/4gpUn2avAM2npiy4rNQRumuj45dnsY9DUdQjsTWdPjjEbMtcLHg7NU3XgaAie4SiqdffPE6xnH9XQAf2sh4ZdDbf) | 외부 관리자 멀티시그 금고에서 온체인 `SpendingLimit`으로 부두 지갑에 `0.1 USDC` 실제 충전한 메인넷 기록 · [금고 구조 · PDA (Wiki)](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault) |
| [**기술 · 보안 위키 전체 보기**](https://github.com/dinggi5/budu/wiki) | 아키텍처 · 위협 모델 · 공격 차단 테스트 **B01–B19** · 자동 테스트 **562건** · macOS 공증 / Windows 배포(`v1.6.0`) |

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

한국 수출입 물량의 **99.7%가 해운**을 통해 오가고, 해운·물류에서 선박 체선(Demurrage)이 하루만 발생해도 수천만 원에서 억 단위의 손실이 생깁니다. 그런데 정작 부산항 중소 해운·물류사가 입항 판단 보고서 하나를 만들려면 기상청·국립해양조사원·항만 사이트를 사람이 일일이 들어가거나 기관마다 API 키를 따로 발급받아야 합니다. AI 에이전트에게 맡기고 싶어도 회원가입과 법인카드 결제를 대신할 수 없고, 그렇다고 회사 지갑을 통째로 넘기기는 불안합니다.

부두는 해운·물류 AI가 국경·통화·API 키 장벽 없이 데이터를 조달하고 감사·분쟁 증빙까지 남기는 <strong>Soft Infrastructure(금융·증빙 레이어)</strong>입니다. <strong>AI 전용 법인카드(비수탁 지갑 + Squads v4 금고)</strong>와 <strong>부산항 데이터를 x402로 제공하는 첫 번째 데이터 게이트웨이(<code>budu-port</code>)</strong>를 함께 만들어, AI가 건당 <strong>0.06 USDC(약 80원)</strong> 수준의 소액 결제로 파고·조석·혼잡 데이터를 직접 사 오고 통제권과 온체인 영수증(<code>source_hash</code>)은 기업에 남기는 구조를 구현했습니다. 체선·지연 하루만 막아도 데이터 비용 대비 ROI가 수만 배에 달합니다.

또한 부두는 특정 서버에 묶인 폐쇄형 지갑이 아닙니다. 개방형 `x402` 표준을 따르기 때문에, 앞으로 국내외 해운·물류·공공 데이터 제공자가 x402 판매 서버를 열수록 별도 연동 없이 부두 지갑 하나로 바로 결제할 수 있습니다.

<br />

### 부두가 하는 일

**1. AI가 스스로 구매 · 데이터 디렉터리 · 성공 후 정산 · 중복 지출 자동 절약**<br />
파고·조석·터미널 혼잡 같은 부산항 실데이터와 외부 파트너 무역 API를 디렉터리에서 한눈에 보고 원클릭으로 허용합니다. 부두 게이트웨이(`budu-port`)는 원천 API 응답을 검증한 뒤에만 정산해 장애 시 0원을 보장하며, 판매자 신선도(`Cache-Control`) 안의 재호출은 0원으로 응답 캐시합니다.<br />
`x402 V2` `MCP` `데이터 디렉터리` `성공 후 정산(Pay-on-Success)` `응답 캐시`

**2. 서명 전 시뮬레이션 · 로컬 다층 통제 · 온체인 Squads v4 금고**<br />
서명 직전에 솔라나 노드 시뮬레이션(`simulateTransaction`)으로 전후 잔액 변화를 검증·미리보기하고, 결제당·일일 한도, AI별 서명 위임장, 설정 변조 탐지(`seal.rs`), 비밀번호 승인으로 지출을 통제합니다. 회사 본체 자금은 **Squads v4 온체인 금고**의 `SpendingLimit` 안에서만 충전합니다.<br />
`서명 전 시뮬레이션` `AI 예산(위임장)` `설정 보호(seal.rs)` `Squads v4 SpendingLimit`

**3. 누구나 검증하는 온체인 기록 · 원천 API 메타 영수증 · 무역 경비 ERP 전표**<br />
정산 완료 응답에 1클릭 검증 링크(`verify_url`)와 원천 API 수신 바이트 SHA-256(`source_hash`)을 실어 주며, 선박명·B/L·인보이스 같은 기밀 메타데이터는 솔트 SHA-256 해시 또는 X25519 암호문으로 기록합니다. 결제 내역에 선박·항차·B/L·프로젝트 코드를 붙여 더존·QuickBooks·CargoWise 전표와 인쇄용 무역 경비 정산서(HTML)로 바로 내보낼 수 있습니다.<br />
`메모 해시` `X25519 기밀 첨부` `메타 영수증(source_hash)` `회사 도메인 증명` `무역 경비 정산서 · ERP 전표`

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

> 프로세스 분리·결제 시퀀스·프로토콜 상세: [**시스템 아키텍처 (Wiki)**](https://github.com/dinggi5/budu/wiki/Architecture) · [**x402 결제 · 정산 (Wiki)**](https://github.com/dinggi5/budu/wiki/x402-Payment-and-Settlement) · [**Squads v4 금고 (Wiki)**](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault)

<br />

### 핵심 보안 요약

핵심 방어 구조만 미리보기로 정리했습니다. 판매자 통신(`budu-mcp`)과 키 보관(`Budu.app`)을 분리하고, **공격 시나리오 B01–B19**와 전체 자동 테스트 **562건**을 CI(macOS · Windows)에서 매 커밋 검증합니다.

| 방어 계층 | 핵심 장치 |
| :--- | :--- |
| **프로세스 · 자금 격리** | `budu-mcp`(키 없음) ↔ `Budu.app`(Argon2id + AES-256-GCM) 분리 · 회사 본체 자금은 Squads v4 온체인 `SpendingLimit` 금고에 격리 |
| **서명 전 검증 · 시뮬레이션** | 닫힌 4명령 v0 직접 조립(공식 `@x402/svm` 바이트 100% 일치) · 독립 역파서 검증 · `simulateTransaction` 전후 잔액 변화 대조(fail-closed) |
| **변조 · 공격 상시 탐지** | 계정 0 서명 설정 보호(`seal.json` + `wallet.enc` v4 AAD) · 연타/금액 변조 차단 · 판매자 주소 고정 · 유사 주소 경고(`similar.rs`) · 외부 응답 출처 추적(`taint.rs`) |
| **감사 · 기밀 프라이버시** | 원천 API 메타 영수증(`source_hash` · `verify_url`) · 기밀 메타데이터 솔트 SHA-256 / X25519 암호화 첨부 · 무서버 웹 검증기 9항목 · `did:web` 도메인 증명 |

> 위협 모델·공격 차단 상세·남아 있는 한계: [**보안 모델 · 한계 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Model) · [**공격 시나리오 B01–B19 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Test-Matrix) · [**위임장 · X25519 · 웹 검증기 (Wiki)**](https://github.com/dinggi5/budu/wiki/Identity-Verification-and-Privacy)

<br />

### 핵심 구현 현황

현재 `v1.6.0` 기준 실제 구현과 검증이 끝난 핵심 범위 요약입니다. 세부 구조와 남아 있는 한계는 Wiki에서 확인할 수 있습니다.

| 영역 | 실제 구현 및 검증 (`v1.6.0`) |
| :--- | :--- |
| **비수탁 지갑 · x402 코어** | BIP-39/SLIP-0010 · Argon2id/AES-256-GCM(`wallet.enc` v4) · v0 메시지 손 직렬화(`@x402/svm` 바이트 100% 일치) · mainnet·devnet 실정산 완료 |
| **Squads v4 비즈니스 금고** | `SQDS4ep…pCf` PDA·Borsh 손 직렬화 + 역파서 검증 · mainnet·devnet 금고·온체인 `SpendingLimit` 등록 및 실충전 완료 |
| **부산항 실데이터 (`budu-port`)** | 기상청·공공 API 실관측 연동 · 성공 후 정산(Pay-on-Success) · 메타 영수증(`source_hash` · `verify_url`) · 응답 캐시 · x402 수수료(10%) 원장 및 공급사 수익 정산 |
| **데이터 디렉터리 · 무역 경비 ERP** | 항만·공급사 원클릭 화이트리스트 · 외부 파트너 JSON(v1) 및 수동 도메인 확인 · 선박/항차/B/L 태그 · 더존/QuickBooks/CargoWise 전표 · 인쇄용 HTML 정산서 |
| **무서버 웹 검증기 · 배포 앱** | 정적 페이지 9항목 검증(X25519 로컬 복호화 · Rust 교차 테스트 23건) · 4개 카테고리 아코디언 도움말 · Apple 공증 macOS DMG · 자동 업데이트 · Windows NSIS 설치본 |

> 지원 범위·제약과 온체인 실행 증명: [**지원 범위 및 제약 (Wiki)**](https://github.com/dinggi5/budu/wiki/Architecture#6-현재-지원-범위-및-구조적-제약) · [**남아 있는 한계 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Model#4-남아-있는-한계) · [**Mainnet · Devnet 실행 기록 (Wiki)**](https://github.com/dinggi5/budu/wiki/Onchain-Proofs)

<br />

### 앞으로의 확장 (Roadmap)

부두는 **부산항(`KRPUS`)을 기점으로 실전 검증한 무역·물류 AI 공통 인프라**입니다. 국제 항만·공항 통합 코드(`UN/LOCODE`) 디렉터리와 글로벌 ERP(`CargoWise`·더존·QuickBooks) 표준을 따르기 때문에, **싱가포르·로테르담 등 해외 주요 항만부터 인천공항(`KRICN`) 항공화물, 관세·IoT 민간 데이터 생태계까지** 코어를 바꾸지 않고 그대로 확장할 수 있습니다.

| 단계 · 축 | 핵심 계획 |
| :--- | :--- |
| **상시&nbsp;운영**<br /><code>v1.7</code> | `budu-port` 클라우드 상시 HTTPS 배포 · 메인넷 운영 `PAY_TO`(Squads v4 금고) 연동 · 입항 지연·체선(Demurrage) 리스크 등급 가공 브리핑 · 공공 API 운영계정 전환 |
| **복합물류&nbsp;·&nbsp;데이터**<br /><code>Phase&nbsp;2</code> | **무코드 OpenAPI → x402 래퍼 & 공급자 미들웨어**(파트너 원클릭 입점 · 10% 수수료) · **해외 항만 · 인천공항(`KRICN`) 항공화물 브리핑 및 `B/L · AWB` 통합 정산서** · **관세청 UNI-PASS** · **24h Rule · ISF 10+2** 사전신고 마감 경보(건당 최대 \$5,000 벌금 방어) · **민간 AIS · IoT 스마트 컨테이너**(리퍼 온도·문 개폐·진동) · **운임·적재 계산**(LCL R/T · 항공 부피중량 · 특수 컨테이너 추천) |
| **Team&nbsp;·&nbsp;Enterprise**<br /><code>Phase&nbsp;2</code> | Open-Core 팀 워크스페이스 · 중앙 정책 및 2인 결재 서버 · 부서별 Squads v4 금고 배분 · 조직 권한(RBAC) 및 데이터 크레딧 정산 · 전 직원 통합 감사 로그·ERP 연동 |
| **결제&nbsp;·&nbsp;글로벌&nbsp;AI**<br /><code>Phase&nbsp;2</code> | **MCP 네이티브 x402** 호환(HTTP 브리지를 넘어 타 유료 MCP 서버 직접 결제 통제) · **x402 결제 자산 확장**(Token-2022 규제형·원화 스테이블코인 — 직접 송금은 구현 완료) 및 법인 온램프 연동 · Windows 공식 코드 서명(SignPath Foundation → Azure Artifact Signing) |

> 해운→항공 확장 근거·수익 구조·단계별 상세 계획: [**로드맵 및 확장 전략 (Wiki)**](https://github.com/dinggi5/budu/wiki/Roadmap)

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

> CI 검증·macOS 공증·Windows NSIS·`budu-port` Docker 배포: [**개발 · 배포 및 서명 (Wiki)**](https://github.com/dinggi5/budu/wiki/Build-and-Release) · [**전체 위키 홈 →**](https://github.com/dinggi5/budu/wiki)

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
