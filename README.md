<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="" />
</p>

<h1 align="center">부두 Budu</h1>

<p align="center"><strong>2026 부산 블록체인 해커톤 (Solana Busan 2026) · Track 02 — Solana Venture</strong></p>

<p align="center">부산항 해운·물류 실무자와 AI 에이전트를 위한 솔라나 지출 통제 지갑</p>

<p align="center">
  <a href="https://github.com/dinggi5/budu/actions/workflows/check.yml"><img src="https://img.shields.io/github/actions/workflow/status/dinggi5/budu/check.yml?branch=main&label=CI%20check&logo=github&labelColor=4E5968&color=004B95" alt="CI check" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/wiki"><img src="https://img.shields.io/static/v1?label=Wiki&message=%EA%B3%B5%EC%8B%9D%20%EB%AC%B8%EC%84%9C&color=004B95&labelColor=4E5968" alt="Wiki 공식 문서" /></a>
</p>

<p align="center">
  <a href="https://dinggi5.github.io/budu/demo/"><img src=".github/readme/btn-demo.svg" height="44" alt="앱 체험하기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기" /></a>&nbsp;
  <a href="https://dinggi5.github.io/budu/"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>

<br />

### 피칭 영상

https://github.com/user-attachments/assets/3929d711-58e7-400b-aa19-d45c9ebcc25b

<p align="center">(해당 영상은 팀 부두 예설우 님의 발표로 진행되었습니다)</p>

<br />

### 데모 영상

https://github.com/user-attachments/assets/e4b1a2dd-da76-4c58-8c37-28d7ce29a9d8

<p align="center">(해당 영상은 팀 부두 차유성 님의 발표로 진행되었습니다)</p>

<br />

### 화면 미리보기

<table width="100%">
  <thead>
    <tr>
      <th width="50%" align="center">홈</th>
      <th width="50%" align="center">AI 결제 승인 창</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td width="50%" align="center"><img src="docs/screenshots/01-home.png" alt="홈 화면" width="100%" /></td>
      <td width="50%" align="center"><img src="docs/screenshots/02-approval.png" alt="AI 결제 승인 창" width="100%" /></td>
    </tr>
  </tbody>
</table>

<table width="100%">
  <thead>
    <tr>
      <th width="50%" align="center">비즈니스 금고</th>
      <th width="50%" align="center">데이터 구매처</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td width="50%" align="center"><img src="docs/screenshots/03-vault.png" alt="비즈니스 금고" width="100%" /></td>
      <td width="50%" align="center"><img src="docs/screenshots/04-directory.png" alt="데이터 구매처" width="100%" /></td>
    </tr>
  </tbody>
</table>

<table width="100%">
  <thead>
    <tr>
      <th width="50%" align="center">AI 에이전트 연결</th>
      <th width="50%" align="center">정산서 · ERP 내보내기</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td width="50%" align="center"><img src="docs/screenshots/05-ai-budget.png" alt="AI 에이전트 연결" width="100%" /></td>
      <td width="50%" align="center"><img src="docs/screenshots/06-history-savings.png" alt="정산서 · 회계 전표 내보내기" width="100%" /></td>
    </tr>
  </tbody>
</table>

<br />

### 한눈에 보기

부두는 해운·물류 실무자가 **AI 에이전트에게 데이터 구매를 맡기면서도 예산·승인·회계 증빙을 직접 통제**하는 솔라나 비수탁 데스크톱 지갑입니다. 결제는 AI가 `x402` 표준으로 건당 소액의 USDC를 지불해 실행하고, 비개발자 실무자와 재무 담당자는 macOS·Windows 앱에서 한도 설정·결제 승인·ERP 전표 출력까지 한 번에 처리합니다. 개인키는 사용자 기기 밖으로 나가지 않으며, AI나 로컬 설정이 외부에서 조작되어도 **승인·한도·온체인 금고 상한을 넘는 결제는 차단**됩니다.

앱을 설치하지 않아도 아래에서 화면 체험, 결제 검증, 솔라나 메인넷 실거래 기록을 바로 확인할 수 있습니다.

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
      <td>메인넷 결제 예시 1클릭 검증 — 브라우저가 솔라나 네트워크·회사 도메인을 직접 조회(최대 9항목 · 기밀 첨부 복호화)</td>
    </tr>
    <tr>
      <td nowrap><a href="https://explorer.solana.com/tx/3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu"><strong>메인넷 x402 실결제</strong></a></td>
      <td>AI 에이전트가 메인넷에서 부산항 브리핑을 <code>0.06 USDC</code>로 결제한 온체인 기록 · <a href="https://github.com/dinggi5/budu/wiki/Onchain-Proofs"><code>curl</code> 확인 (Wiki)</a></td>
    </tr>
    <tr>
      <td nowrap><a href="https://explorer.solana.com/tx/4gpUn2avAM2npiy4rNQRumuj45dnsY9DUdQjsTWdPjjEbMtcLHg7NU3XgaAie4SiqdffPE6xnH9XQAf2sh4ZdDbf"><strong>메인넷 Squads v4 금고</strong></a></td>
      <td>외부 관리자 멀티시그 금고에서 온체인 지출 한도(<code>SpendingLimit</code>)로 <code>0.1 USDC</code> 실충전한 기록 · <a href="https://github.com/dinggi5/budu/wiki/Squads-v4-Vault">금고 구조 (Wiki)</a></td>
    </tr>
    <tr>
      <td nowrap><a href="https://github.com/dinggi5/budu/wiki"><strong>공식 문서 · 위키</strong></a></td>
      <td><a href="https://github.com/dinggi5/budu/wiki/Development-Journey">개발 과정 (<code>Kura</code> → <code>Budu</code>)</a> · 아키텍처 · <strong>공격 차단 검증</strong> · 자동 테스트 <strong>562건</strong></td>
    </tr>
  </tbody>
</table>

<br />

### 작동 방식

1. 부두 앱 «AI 연결»에서 Antigravity, Claude Code, Codex 등을 연결하고 AI별 예산(위임장)을 서명합니다.
2. AI가 판매 서버에 데이터를 요청하면 서버가 `402 Payment Required`로 결제를 요구합니다.
3. 중계 프로세스(`budu-mcp`)가 결제 조건을 넘기면 지갑(`Budu.app`)이 한도·위임장·설정 변조 여부를 확인한 뒤 승인 창을 띄웁니다.
4. 승인 시 지갑이 결제에 필요한 최소 명령만 직접 조립·재검증하고, 서명 전 잔액 변화를 미리 확인(시뮬레이션)한 뒤 결제합니다.

서명은 사용자 기기 안 `Budu.app`에서만 일어나며, AI 에이전트와 `budu-mcp`는 개인키와 비밀번호를 보지 못합니다.

<p align="center">
  <img src=".github/readme/architecture.svg" width="100%" alt="부두 아키텍처" />
</p>

> 구조·결제 흐름·금고 설계: [**아키텍처 (Wiki)**](https://github.com/dinggi5/budu/wiki/Architecture) · [**x402 결제 · 정산 (Wiki)**](https://github.com/dinggi5/budu/wiki/x402-Payment-and-Settlement) · [**Squads v4 금고 (Wiki)**](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault)

<br />

### 시장 기회

한국 수출입 물량의 <strong>99.7%</strong>가 해상운송에 의존하고([해양수산부](https://www.mof.go.kr/doc/ko/selectDoc.do?docSeq=59118&menuSeq=971&bbsSeq=10)), 부산항만 연간 <strong>2,488만 TEU</strong>의 컨테이너를 처리하지만([해양수산부 · 2025](https://www.mof.go.kr/doc/ko/selectDoc.do?docSeq=64735&menuSeq=971&bbsSeq=10)), 중소 해운사·선박대리점·포워더 실무자는 여전히 Port-MIS·터미널 선석표·선사·해양기상 사이트를 수작업으로 확인합니다. 이를 AI 에이전트로 자동화하려 해도 기관별 연동 공수와 민간 AIS·기상 API의 고가 월구독이 장벽이며, 지갑을 그대로 맡기기에는 지출 통제와 회계 증빙이 비어 있습니다.

- **`x402` 소액결제**: 호출당 수십~수백 원 단위의 초소액 결제는 기존 카드·PG 수수료 구조에서는 성립하기 어렵습니다. `x402`는 가입·월구독 없이 AI가 데이터를 호출할 때마다 쓴 만큼만 즉시 정산하는 개방형 웹 결제 표준입니다([x402 Foundation](https://www.linuxfoundation.org/press/linux-foundation-announces-operational-launch-of-x402-foundation-to-standardize-internet-native-payments-for-ai-agents-and-applications)).
- **솔라나 기반 정산**: 빠른 확정과 사실상 0원에 가까운 수수료(구매자 **0 SOL**, 페이실리테이터 대납) 덕분에 솔라나가 전 세계 `x402` 거래의 **70% 이상**(4주 기준 76% · 2,320만 건, [Artemis 집계](https://solanacompass.com/news/solana-processes-76-of-all-x402-ai-agent-transactions-232-million-in-four-weeks))을 처리하고 있습니다. **Squads v4 온체인 금고**로 AI 지출 상한을 잠그고, 정산 기록과 원천 데이터 해시를 분쟁·감사용 위변조 불가 증빙으로 남깁니다.

부두는 해운·물류 AI가 국경·통화·구독 장벽 없이 데이터를 조달하고 감사·증빙까지 잇는 <strong>Soft Infrastructure(금융·증빙 레이어)</strong>입니다. 개방형 `x402` 표준을 따르므로 국내외 데이터 제공자가 x402 서버를 열수록 별도 연동 없이 바로 결제할 수 있습니다.

<br />

### 사업 모델과 수익 구조

부두는 개발자용 터미널 도구나 판매자 매출 분석 도구가 아니라, **비개발자 해운·무역 실무자와 재무 담당자가 직접 설치해 쓰는 구매자 통제·정산 앱**(Apple 공증 macOS · Windows)입니다. 공공 원본 데이터 무료 진입로로 도입 장벽을 낮추고, **가공 데이터 직영 매출 · 민간 API 중개 수수료 · 기업용 B2B 구독**으로 수익을 확장합니다.

<table>
  <thead>
    <tr>
      <th align="left" width="205" nowrap>수익 축</th>
      <th align="left">과금 · 가격 근거 및 현재 구현</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td nowrap><strong>공공 원본 데이터</strong></td>
      <td><strong>무료 (<code>0 USDC</code> · 수수료 0%)</strong> · 기상청 파고·해양조사원 조석·해수부 선박운항 원본 3종 무료 분리 제공(공공데이터 활용 원칙 준수 · 무료 진입로)</td>
    </tr>
    <tr>
      <td nowrap><strong>가공 데이터 (직영)</strong></td>
      <td><strong>상품별 건당 차등 과금 (100% 직영 매출)</strong> · 월 고정 구독 없이 호출한 만큼만 과금하며, 분석 깊이와 데이터 가치에 따라 단가를 차등 책정(<code>budu-port</code> Cloud Run 상시 운영 중)</td>
    </tr>
    <tr>
      <td nowrap><strong>민간 데이터 파트너 중계 (10%)</strong></td>
      <td><strong>초기 연동비 무료 · 성사 거래 기본 <code>10%</code></strong> (도메인 인증 시 첫 <code>100 USDC</code> · 90일 0%, 구매자 추가 수수료 0원 · 로컬 JSON 등록 무료) · 민간 AIS·기상·관세·IoT 파트너 x402 중계 — 수수료 원장 및 파트너 수익 정산 구현 완료</td>
    </tr>
    <tr>
      <td nowrap><strong>Team · Enterprise</strong></td>
      <td><strong>Open-Core B2B 구독 (<code>Phase 2</code>)</strong> · 개인·소규모 무료 오픈소스 로컬 지갑을 유지하고, 중견·대기업에 팀 단위 정책·감사·ERP 연동 구독 제공</td>
    </tr>
  </tbody>
</table>

<p align="center">
  <img src=".github/readme/revenue-model.svg" width="100%" alt="부두 수익 구조" />
</p>

> 시장 근거·수익 구조 상세: [**수익 모델 (Wiki)**](https://github.com/dinggi5/budu/wiki/Roadmap#4-수익-모델-게이트웨이-원장-기준)

<br />

### 앞으로의 확장 (`Phase 2`)

부산항(`KRPUS`)에서 검증한 공통 인프라를 국제 항만 코드(`UN/LOCODE`)와 글로벌 해운 ERP 표준에 맞춰 **국내외 주요 항만 · 관세·IoT 민간 해운 데이터 생태계**로 코어 변경 없이 확장합니다.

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
      <td><strong>가공 데이터 고급화(직영)</strong> — 입항 의사결정 브리핑 v2(도선·크레인·해무 경보 · 대형선 조석 창 · 선종별 체류·일정 변경률 분석, 고부가 차등 과금) · <strong>민간 API 중계 확장</strong> — 무코드 OpenAPI → x402 입점 래퍼(10% 수수료) · 공급사 신원 인증(KYB/LEI) · 민간 AIS 종량제 중계</td>
    </tr>
    <tr>
      <td nowrap><strong>글로벌 항만 · 관세 확장</strong></td>
      <td>국내 주요 항만(광양·인천항) 및 해외 주요 항만(<code>SGSIN</code>·<code>NLRTM</code>) 확장 · 관세청 UNI-PASS 연동 · 수출입 사전신고 검증 · IoT 스마트 컨테이너</td>
    </tr>
    <tr>
      <td nowrap><strong>Team · Enterprise</strong></td>
      <td>Open-Core 팀 워크스페이스 · 중앙 정책 및 2인 결재 서버 · 부서별 Squads v4 금고 배분 · 조직 권한(RBAC) · 전 직원 통합 감사·ERP 연동</td>
    </tr>
    <tr>
      <td nowrap><strong>결제 · 온체인 금융</strong></td>
      <td>MCP 네이티브 x402 호환 · Squads v4 위 전용 Anchor 정책 가드 · 규제형·원화 스테이블코인 · 법인 온램프 · 무역 조건부 에스크로 · 유휴 금고 국채 RWA · Windows 공식 코드 서명 연동</td>
    </tr>
  </tbody>
</table>

> 단계별 계획 상세: [**로드맵 (Wiki)**](https://github.com/dinggi5/budu/wiki/Roadmap)

<br />

### 규제 대응 · 단계별 상용화

부두는 운영사가 개인키나 고객 자금을 보관·중개하지 않는 **비수탁 로컬 소프트웨어 지갑**입니다. 현행법 범위에서 바로 쓸 수 있는 **부산항 소액 데이터 API 조달과 회계 증빙**으로 시작해, 국내 외환·스테이블코인 법제화에 맞춰 결제 자산과 항만·정산 범위를 단계적으로 넓힙니다.

<table>
  <thead>
    <tr>
      <th align="left" width="205" nowrap>단계</th>
      <th align="left">적용 범위 및 규제 대응</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td nowrap><strong>0단계 · 지금 (현행법)</strong></td>
      <td>거액 무역대금 송금·원화 환전 없이 비수탁 로컬 지갑으로 <strong>무료 공공 데이터 · 개방형 <code>x402</code> 소액 데이터 구매 · 내부 지출 통제 · ERP 전표 증빙</strong> 구현 완료</td>
    </tr>
    <tr>
      <td nowrap><strong>1단계 · 부산항 집중 (실증)</strong></td>
      <td><strong>부산항(<code>KRPUS</code>) 해운·포워더 실무자 파일럿</strong>과 민간 AIS·해양기상 파트너 입점(<code>did:web</code> 도메인 검증 · 10% 중계)으로 현장 검증(현행법 내 소액 API·통제 중심, 해외 지사·글로벌 선사는 USDC 즉시 활용)</td>
    </tr>
    <tr>
      <td nowrap><strong>2단계 · 외환 연계 · 항만 확장</strong></td>
      <td>외국환거래법 하위 법령·가상자산이전업 체계 정비에 맞춰 부두가 직접 수탁·환전하지 않고 <strong>인가 금융기관·라이선스 온/오프램프 파트너</strong>와 국내 법인 금고 충전·정산 연동 및 국내외 주요 항만(<code>SGSIN</code>·<code>NLRTM</code> 등) 확장</td>
    </tr>
    <tr>
      <td nowrap><strong>3단계 · 원화 스테이블코인</strong></td>
      <td>디지털자산기본법 및 규제형 원화 스테이블코인 도입 시, 이미 갖춘 <strong>SPL·Token-2022 토큰 처리 · <code>x402</code> 결제 자산 확장 구조 · 원화 환산 ERP 전표</strong>로 코어 재설계 없이 점진 전환</td>
    </tr>
  </tbody>
</table>

<p align="center">
  <img src=".github/readme/regulatory-roadmap.svg" width="100%" alt="부두 규제 대응 및 단계별 상용화" />
</p>

> 법령 근거·현재 경계 상세: [**규제 대응 및 단계별 상용화 (Wiki)**](https://github.com/dinggi5/budu/wiki/Roadmap#5-규제-대응-및-단계별-상용화)

<br />

### 주요 기능과 구현 현황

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
      <td>비수탁 솔라나 지갑(<code>Budu.app</code> · <code>budu-mcp</code> 분리) · 메인넷/테스트용 구분 UI · AI별 예산 위임장과 한도 · <strong>Squads v4 온체인 지출 한도 금고</strong> 메인넷 실충전 완료</td>
    </tr>
    <tr>
      <td nowrap><strong>부산항 게이트웨이</strong></td>
      <td><code>budu-port</code> Cloud Run 상시 HTTPS 운영 · 공공 원본 3종 무료 분리 · <strong>파고·조석·선박운항 융합 입항·체선 리스크 가공 브리핑</strong> · 공식 출처 고지 · <strong>장애 시 0원(성공 후 정산)</strong> · 중복 응답 캐시 · 수수료(10%) 원장</td>
    </tr>
    <tr>
      <td nowrap><strong>디렉터리 · 무역 ERP</strong></td>
      <td>항만·공급사 자동 승인 허용 · 외부 파트너 추가 및 도메인 확인 · 선박/항차/B/L 태그 · <strong>부두 표준 CSV · 더존 · QuickBooks · CargoWise 전표</strong> 및 인쇄용 정산서</td>
    </tr>
    <tr>
      <td nowrap><strong>감사 검증 · 배포 앱</strong></td>
      <td>원천 데이터 위변조 검증 영수증 · 선박명·B/L 기밀 암호화 첨부 · 웹 검증 페이지(9항목 · 기밀 첨부 복호화) · <strong>Apple 공증 macOS DMG</strong> · 자동 업데이트 · Windows 설치본</td>
    </tr>
  </tbody>
</table>

> 지원 범위·제약과 온체인 실행 증명: [**지원 범위 (Wiki)**](https://github.com/dinggi5/budu/wiki/Architecture#6-현재-지원-범위-및-구조적-제약) · [**남아 있는 한계 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Model#4-남아-있는-한계) · [**Mainnet · Devnet 기록 (Wiki)**](https://github.com/dinggi5/budu/wiki/Onchain-Proofs)

<br />

### 핵심 보안 요약

AI와 통신하는 프로그램과 개인키를 지키는 지갑을 아예 분리해, 예상되는 **공격 시나리오**를 구조적으로 원천 차단했습니다. 이 방어 규칙을 포함한 **562건의 자동 테스트**가 macOS·Windows에서 상시 검증되며, 세부 보안 설계와 암호화 명세는 공식 위키에 공개했습니다.

<table>
  <thead>
    <tr>
      <th align="left" width="205" nowrap>방어 계층</th>
      <th align="left">핵심 장치</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td nowrap><strong>역할 · 자금 분리</strong></td>
      <td>외부 통신(<code>budu-mcp</code>, 키 없음)과 지갑(<code>Budu.app</code>)을 아예 분리 · 미감사 자작 금고 대신 메인넷 다중 감사 표준 <strong>Squads v4 온체인 금고</strong>를 채택(PDA·Borsh·역파서 Rust 직접 구현)하고 정한 한도 안에서만 충전</td>
    </tr>
    <tr>
      <td nowrap><strong>결제 전 이중 확인</strong></td>
      <td>외부가 만든 결제 요청을 그대로 서명하지 않고 지갑이 직접 조립·재확인 · 서명 직전 실제 잔액 변화를 미리 시뮬레이션해 대조</td>
    </tr>
    <tr>
      <td nowrap><strong>변조 · 사기 차단</strong></td>
      <td>외부에서 한도·허용 목록을 몰래 바꾸면 자동 결제 즉시 중단 · 소액 연타 차단 · 판매자 주소 변경 감지 · 비슷한 가짜 주소 경고 · 외부 응답을 통한 연쇄 결제 차단</td>
    </tr>
    <tr>
      <td nowrap><strong>감사 · 기밀 보호</strong></td>
      <td>원천 데이터 위변조 검증 영수증 · 선박명·B/L 기밀 암호화 첨부(재무팀만 열람) · 웹 검증 페이지(9항목) · 회사 도메인 소유 증명</td>
    </tr>
  </tbody>
</table>

> 위협 모델·암호화 명세·공격 차단 상세: [**보안 모델 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Model) · [**공격 시나리오 검증 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Test-Matrix) · [**위임장 · 기밀 암호화 · 웹 검증기 (Wiki)**](https://github.com/dinggi5/budu/wiki/Identity-Verification-and-Privacy)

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

<br />

<p align="center">
  <a href="https://dinggi5.github.io/budu/demo/"><img src=".github/readme/btn-demo.svg" height="44" alt="앱 체험하기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-macos.svg" height="44" alt="macOS 받기" /></a>&nbsp;
  <a href="https://github.com/dinggi5/budu/releases/latest"><img src=".github/readme/btn-windows.svg" height="44" alt="Windows 받기" /></a>&nbsp;
  <a href="https://dinggi5.github.io/budu/"><img src=".github/readme/btn-verify.svg" height="44" alt="결제 검증해 보기" /></a>
</p>
