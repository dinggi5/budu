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

### 화면 미리보기

| 홈 | AI 결제 승인 창 |
| :---: | :---: |
| ![홈 화면](docs/screenshots/01-home.png) | ![AI 결제 승인 창](docs/screenshots/02-approval.png) |

| AI 에이전트 연결 | 결제 내역 |
| :---: | :---: |
| ![AI 연결과 예산](docs/screenshots/03-ai-budget.png) | ![결제 내역과 절약](docs/screenshots/04-history-savings.png) |

<br />

### 한눈에 보기

부두는 부산항 업무를 하는 AI 에이전트를 위한 솔라나 비수탁 지출 통제 지갑입니다. AI 에이전트가 `x402` 표준으로 솔라나 USDC를 지불해 항만·기상 데이터를 직접 구매하되, 개인키는 `Budu.app` 밖으로 나가지 않습니다. AI(`budu-mcp`)나 로컬 설정이 외부에서 조작되어도 **승인·한도·온체인 금고 상한을 넘는 결제는 차단**됩니다.

앱을 설치하지 않아도 아래에서 화면 체험, 결제 검증, 온체인 실행 기록을 바로 확인할 수 있습니다.

<table>
  <thead>
    <tr>
      <th align="left" width="205" nowrap>미리보기 · 실물 확인</th>
      <th align="left">설명</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td nowrap><a href="https://dinggi5.github.io/budu/demo/"><strong>웹에서 앱 체험하기</strong></a></td>
      <td>설치 없이 브라우저에서 지갑 화면과 AI 결제 승인 흐름을 직접 눌러 보는 데모</td>
    </tr>
    <tr>
      <td nowrap><a href="https://dinggi5.github.io/budu/"><strong>웹에서 결제 검증하기</strong></a></td>
      <td>메인넷 결제 예시 1클릭 검증 — 브라우저가 솔라나 RPC·회사 도메인을 직접 조회(최대 9항목 · 로컬 복호화)</td>
    </tr>
    <tr>
      <td nowrap><a href="https://explorer.solana.com/tx/3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu"><strong>메인넷 x402 실결제</strong></a></td>
      <td>AI 에이전트가 메인넷에서 부산항 브리핑을 <code>0.06 USDC</code>로 결제한 온체인 기록 · <a href="https://github.com/dinggi5/budu/wiki/Onchain-Proofs"><code>curl</code> 확인 (Wiki)</a></td>
    </tr>
    <tr>
      <td nowrap><a href="https://explorer.solana.com/tx/4gpUn2avAM2npiy4rNQRumuj45dnsY9DUdQjsTWdPjjEbMtcLHg7NU3XgaAie4SiqdffPE6xnH9XQAf2sh4ZdDbf"><strong>메인넷 Squads v4 금고</strong></a></td>
      <td>외부 관리자 멀티시그 금고에서 온체인 <code>SpendingLimit</code>으로 <code>0.1 USDC</code> 실충전한 기록 · <a href="https://github.com/dinggi5/budu/wiki/Squads-v4-Vault">금고 구조 (Wiki)</a></td>
    </tr>
    <tr>
      <td nowrap><a href="https://github.com/dinggi5/budu/wiki"><strong>개발 과정 · 기술 위키</strong></a></td>
      <td><a href="https://github.com/dinggi5/budu/wiki/Development-Journey">개발 과정 (<code>Kura</code> → <code>Budu</code>)</a> · 아키텍처 · 공격 테스트 <strong>B01–B19</strong> · 자동 테스트 <strong>562건</strong> (<code>v1.7.1</code>)</td>
    </tr>
  </tbody>
</table>

<br />

### 왜 필요한가

한국 수출입 물량의 <strong>99.7%</strong>가 해운으로 오가고 체선·체화료(Demurrage) 부담이 크지만, 중소 해운·물류 실무자는 여전히 Port-MIS·터미널 선석표·선사·해양기상 사이트를 수작업으로 확인합니다. 이를 AI 에이전트로 자동화하려 해도 기관별 연동 공수와 민간 AIS·기상 API의 고가 월구독이 장벽입니다.

- **`x402` 소액결제**: 건당 <strong>0.06 USDC(약 85원)</strong> 수준의 데이터 구매는 카드·PG 수수료가 결제액보다 커서 성립하지 않습니다. `x402`는 가입·월구독 없이 호출한 만큼만 즉시 정산합니다.
- **솔라나 기반 통제·증빙**: 빠른 확정과 사실상 0원에 가까운 수수료(구매자 **0 SOL**, 페이실리테이터 대납) 덕분에 전 세계 `x402` 거래의 <strong>약 70%</strong>가 솔라나에서 일어납니다. **Squads v4 온체인 금고**로 AI 지출 상한을 잠그고, 정산 기록과 원천 응답 해시(`source_hash`)를 분쟁·감사용 위변조 불가 증빙으로 남깁니다.

부두는 해운·물류 AI가 국경·통화·구독 장벽 없이 데이터를 조달하고 감사·증빙까지 잇는 <strong>Soft Infrastructure(금융·증빙 레이어)</strong>입니다. 개방형 `x402` 표준을 따르므로 국내외 데이터 제공자가 x402 서버를 열수록 별도 연동 없이 바로 결제할 수 있습니다.

<br />

### 작동 방식

1. 부두 앱 «AI 연결»에서 Antigravity, Claude Code, Codex 등을 연결하고 AI 예산(위임장)을 서명합니다.
2. AI가 판매 서버에 데이터를 요청하면 서버가 `402 Payment Required`로 결제를 요구합니다.
3. `budu-mcp`가 결제 조건을 넘기면 `Budu.app`이 한도·위임장·설정 무결성을 확인한 뒤 승인 창을 띄웁니다.
4. 승인 시 지갑이 v0 트랜잭션을 직접 조립·역파서 검증·시뮬레이션·서명해 결제하고 데이터를 받습니다.

서명은 사용자 기기 안 `Budu.app`에서만 일어나며, AI 에이전트와 `budu-mcp`는 개인키와 비밀번호를 보지 못합니다.

<p align="center">
  <img src=".github/readme/architecture.svg" width="100%" alt="부두 아키텍처" />
</p>

> 프로세스 분리·결제 시퀀스·금고 설계: [**아키텍처 (Wiki)**](https://github.com/dinggi5/budu/wiki/Architecture) · [**x402 결제 · 정산 (Wiki)**](https://github.com/dinggi5/budu/wiki/x402-Payment-and-Settlement) · [**Squads v4 금고 (Wiki)**](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault)

<br />

### 주요 기능과 구현 현황 (`v1.7.1`)

<table>
  <thead>
    <tr>
      <th align="left" width="205" nowrap>영역</th>
      <th align="left">구현 및 검증 범위</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td nowrap><strong>지갑 · 온체인 금고</strong></td>
      <td>비수탁 솔라나 지갑(<code>Budu.app</code> · <code>budu-mcp</code> 분리) · 메인넷/데브넷 구분 UI · AI별 서명 위임장과 한도 · <strong>Squads v4 온체인 <code>SpendingLimit</code> 금고</strong> 실충전 완료</td>
    </tr>
    <tr>
      <td nowrap><strong>부산항 게이트웨이</strong></td>
      <td><code>budu-port</code> Cloud Run 상시 HTTPS 운영 · 공공 원본 3종 무료 분리 · <strong>파고·조석·선박운항 융합 입항·체선 리스크 가공 브리핑(<code>0.06 USDC</code>)</strong> · 공식 출처 고지 · <strong>성공 후 정산(<code>Pay-on-Success</code>)</strong> · 응답 캐시 · 수수료(10%) 원장</td>
    </tr>
    <tr>
      <td nowrap><strong>디렉터리 · 무역 ERP</strong></td>
      <td>항만·공급사 원클릭 화이트리스트 · 외부 파트너 JSON(v1) 및 도메인 확인 · 선박/항차/B/L 태그 · <strong>더존 · QuickBooks · CargoWise 전표</strong> 및 인쇄용 HTML 정산서</td>
    </tr>
    <tr>
      <td nowrap><strong>감사 검증 · 배포 앱</strong></td>
      <td>원천 메타 영수증(<code>source_hash</code> · <code>verify_url</code>) · 솔트 SHA-256 / <strong>X25519 기밀 첨부</strong> · 무서버 웹 검증기(9항목 · 로컬 복호화) · <strong>Apple 공증 macOS DMG</strong> · 자동 업데이트 · Windows NSIS 설치본</td>
    </tr>
  </tbody>
</table>

> 지원 범위·제약과 온체인 실행 증명: [**지원 범위 (Wiki)**](https://github.com/dinggi5/budu/wiki/Architecture#6-현재-지원-범위-및-구조적-제약) · [**남아 있는 한계 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Model#4-남아-있는-한계) · [**Mainnet · Devnet 기록 (Wiki)**](https://github.com/dinggi5/budu/wiki/Onchain-Proofs)

<br />

### 핵심 보안 요약

판매자 통신(`budu-mcp`)과 키 보관(`Budu.app`)을 프로세스 단위로 분리하고, **공격 시나리오 B01–B19**와 자동 테스트 **562건**을 macOS · Windows CI에서 매 커밋 검증합니다.

<table>
  <thead>
    <tr>
      <th align="left" width="205" nowrap>방어 계층</th>
      <th align="left">핵심 장치</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td nowrap><strong>프로세스 · 자금 격리</strong></td>
      <td><code>budu-mcp</code>(키 없음) ↔ <code>Budu.app</code>(Argon2id + AES-256-GCM) 분리 · 회사 본체 자금은 Squads v4 온체인 <code>SpendingLimit</code> 금고에 격리</td>
    </tr>
    <tr>
      <td nowrap><strong>서명 전 검증</strong></td>
      <td>닫힌 4명령 v0 직접 조립(<code>@x402/svm</code> 바이트 100% 일치) · 독립 역파서 검증 · 동일 슬롯 <code>simulateTransaction</code> 잔액 변화 대조</td>
    </tr>
    <tr>
      <td nowrap><strong>변조 · 공격 탐지</strong></td>
      <td>계정 0 서명 설정 보호(<code>seal.json</code> · <code>wallet.enc</code> v4 AAD) · 연타 차단 · 판매자 주소 고정 · 유사 주소 경고 · 외부 응답 출처 추적</td>
    </tr>
    <tr>
      <td nowrap><strong>감사 · 기밀 보호</strong></td>
      <td>원천 메타 영수증(<code>source_hash</code> · <code>verify_url</code>) · 기밀 메타데이터 솔트 SHA-256 / X25519 첨부 · 무서버 웹 검증기(9항목) · <code>did:web</code> 도메인 증명</td>
    </tr>
  </tbody>
</table>

> 위협 모델·공격 차단 상세·한계: [**보안 모델 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Model) · [**공격 시나리오 B01–B19 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Test-Matrix) · [**위임장 · X25519 · 웹 검증기 (Wiki)**](https://github.com/dinggi5/budu/wiki/Identity-Verification-and-Privacy)

<br />

### 앞으로의 확장 (`Phase 2`)

부산항(`KRPUS`)에서 검증한 공통 인프라를 `UN/LOCODE` 디렉터리와 글로벌 ERP 표준에 맞춰 **해외 주요 항만 · 인천공항(`KRICN`) 항공화물 · 관세·IoT 민간 데이터 생태계**로 코어 변경 없이 확장합니다.

<table>
  <thead>
    <tr>
      <th align="left" width="205" nowrap>확장 축</th>
      <th align="left">핵심 계획</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td nowrap><strong>데이터 마켓 · 공급사</strong></td>
      <td><strong>입항 의사결정 브리핑 v2</strong>(도선·크레인·해무 경보 · 대형선 조석 창 · 선종별 체류·일정 변경률 분석) · 무코드 OpenAPI → x402 래퍼(10% 수수료) · KYB/LEI 신원 미들웨어 · 민간 AIS 종량제 x402 중계</td>
    </tr>
    <tr>
      <td nowrap><strong>복합물류 · 관세 확장</strong></td>
      <td>해외 주요 항만(<code>SGSIN</code>·<code>NLRTM</code>) 및 인천공항(<code>KRICN</code>) 항공화물 확장 · 관세청 UNI-PASS(BYOK) · 수출입 사전신고 검증 · IoT 스마트 컨테이너</td>
    </tr>
    <tr>
      <td nowrap><strong>Team · Enterprise</strong></td>
      <td>Open-Core 팀 워크스페이스 · 중앙 정책 및 2인 결재 서버 · 부서별 Squads v4 금고 배분 · 조직 권한(RBAC) · 전 직원 통합 감사·ERP 연동</td>
    </tr>
    <tr>
      <td nowrap><strong>결제 · 온체인 금융</strong></td>
      <td>MCP 네이티브 x402 호환 · Token-2022 규제형·원화 스테이블코인 · 법인 온램프 · 크로스체인 무역 에스크로 · 유휴 금고 국채 RWA · Windows 코드 서명 연동(SignPath 승인 후)</td>
    </tr>
  </tbody>
</table>

> 해운→항공 확장 근거·수익 구조·단계별 계획: [**로드맵 및 확장 전략 (Wiki)**](https://github.com/dinggi5/budu/wiki/Roadmap)

<br />

### 개발 및 검증

```bash
npm ci
npm run sidecars
npm run tauri dev

# 전체 검사 (디자인 규칙 · tsc · Rust clippy/test · budu-port · 웹 검증기)
npm run check
```

> 배포·공증·Docker 운영: [**개발 · 배포 및 서명 (Wiki)**](https://github.com/dinggi5/budu/wiki/Build-and-Release) · [**개발 과정 (Wiki)**](https://github.com/dinggi5/budu/wiki/Development-Journey) · [**전체 위키 홈 →**](https://github.com/dinggi5/budu/wiki)

<br />

### 라이선스 및 정책

[MIT](LICENSE) · [서비스 약관](TERMS.md) · [개인정보 처리방침](PRIVACY.md) · [코드 서명 정책](docs/CODE-SIGNING-POLICY.md)

Windows release builds use free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/) *(application pending approval)*.

<br />

<p align="center">
  <a href="https://dinggi5.github.io/budu/demo/"><img src=".github/readme/btn-demo.svg" height="44" alt="앱 체험하기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기" /></a>&nbsp;
  <a href="https://dinggi5.github.io/budu/"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>
