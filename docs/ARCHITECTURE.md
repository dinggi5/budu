# 부두 구조 — 처음 읽는 사람을 위한 지도

> **문서 안내:** 최신 기술·아키텍처 문서는 GitHub Wiki의 [**시스템 아키텍처 & 신뢰 경계**](https://github.com/dinggi5/budu/wiki/Architecture), [**x402 결제 · 시뮬레이션 · 정산**](https://github.com/dinggi5/budu/wiki/x402-Payment-and-Settlement), [**Squads v4 온체인 금고**](https://github.com/dinggi5/budu/wiki/Squads-v4-Vault), [**위임장 · 원천 증빙 · X25519 · 웹 검증기**](https://github.com/dinggi5/budu/wiki/Identity-Verification-and-Privacy)에서 주제별로 정리해 두고 있습니다.

부두는 **AI 에이전트가 쓰는 로컬 솔라나 지갑**이다. 에이전트(Antigravity · Claude Code · Codex 등)가 x402 유료 API 를 부르면
402 응답의 결제 조건을 지갑에 넘기고, 지갑은 사람의 승인(또는 사람이 미리 연 예산) 안에서만 USDC 결제에 서명한다.
**키는 사용자 기기 밖으로 안 나가고, 키를 만지는 프로세스는 GUI 하나뿐이다.**


---

## 1. 세 프로세스와 신뢰 경계

```
 AI 에이전트 ──stdio MCP──▶ budu-mcp (Rust)          ~/.budu/ (파일)            Budu.app (Tauri: Rust + React)
                           · HTTP·402 파싱·재요청  ──payment_request.json──▶  · 키 보관(암호화)·서명
                           · 키 없음, 비번 없음    ◀──payment_result.json───  · 한도·잠금·프로젝트 예산
                           · 요청만 한다           ──x402_settlements──────▶  · 승인 창(사람)·내역·정산 확정
                                                   ◀──app_alive.json────────
```

| 프로세스 | 폴더 | 하는 일 | 못 하는 일 |
|---|---|---|---|
| **GUI** (Tauri) | `src-tauri/` + `src/` | 키 파생·암호화 저장, 한도 판정, 트랜잭션 조립·자체 검증·서명, 승인 창, 내역, 정산 확인 | 판매자에게 HTTP 를 보내지 않는다 |
| **MCP 어댑터** | `packages/budu-mcp/` | 판매자 HTTP, 402 의 요구를 **닫힌 쪽으로** 고르기, 결제 헤더 조립·재요청, 받은 응답 저장 | 키·비번을 본 적이 없다. 한도도 GUI 가 건다 |
| **데모 판매자** | `packages/budu-port/` (Node) | 부산항 데이터(파고·조석·혼잡)를 x402 로 건당 판다. 공식 `@x402/express` | — |

두 Rust 크레이트는 공유 크레이트 `packages/budu-shared`(~/.budu 파일을 읽는 규칙·내역 형식 `policy`, 에이전트 키 `agent_shared`,
주소·ATA·잔액 RPC `solana`)를 path 의존성으로 같이 쓴다. 같은 파일을 두 곳에서 다르게 읽으면 돈이 딴 체인·딴 계정으로 가므로 정본을 하나로 둔다.

**요청 파일은 아무나 쓸 수 있다**고 가정한다. 그래서 GUI 는 요청의 체인·계정·금액·받는 주소를 자기 설정과 다시 대조하고,
작업 이름표(`job`)는 권한이 아니라 이름일 뿐이며, 예산은 사람이 승인 창에서만 연다.

**설정 보호(1.3.2):** 비밀번호 없이 돈이 나가는 문을 넓히는 설정 — 체인별 한도 · 자율 결제(`auto_trusted_only`·`auto_learn_trusted`) ·
화이트리스트 · AI 키 등록부 — 를 지갑 키(계정 0)로 서명해 `seal.json` 에 둔다(`seal.rs` 규칙 · `seal_store/mod.rs` 쓰기·문).
파일 값은 언제나 그대로 쓰고, **자율 결제만** 서명된 값보다 느슨한 파일로는 돌지 않는다 — 승인 창으로 가고 큰 창에
«앱 외부에서 앱 설정을 강제로 바꿨습니다» 팝업(되돌리기 / 바뀐 값 사용 — 비밀번호)이 뜬다. 자율이 꺼져 있어도 똑같이 띄운다
(꺼 둔 채 주소를 넣고 사람이 나중에 자율을 켜게 만드는 길). 앱 밖에서 조이기만 했으면 다음 잠금 해제가 받아들인다.
- 서명 검증의 계정 0 은 **니모닉에서 파생**한다(평문 `address` 를 바꿔 제 키로 지은 기록은 안 맞는다).
- 새 지갑은 만들 때, 옛 지갑은 1.3.2 의 첫 잠금 해제 때 지금 값으로 서명하고 `wallet.enc` 를 v4 로 다시 쓴다 —
  v4 는 암호문이 AES-GCM 추가 인증 데이터에 묶여 «보호를 세웠다» 를 비밀번호 없이 떼거나 붙일 수 없다.
  그래서 나중에 기록이 없어지면 «처음» 이 아니라 «지워짐» 으로 본다(그렇게 알리고 지금 값을 보여 준다 — [닫기] 하나, 닫으면 지금 값을 새 기준으로 서명. 잠겨 있으면 비밀번호부터).
  옛 빌드(1.3.1 이하)는 v4 를 못 연다(복구 문구로는 복원).
- 앱 안의 변경은 **언제나** 그 자리에서 다시 서명한다 — 잠긴 채면 방향과 무관하게 `SEAL_NEEDS_UNLOCK`, 화면이 비밀번호로
  세션을 풀고 다시 한다. 서명 없이 둔 조임(주소 빼기·키 회수)은 앱 밖에서 조용히 되돌려도 서명과 같아 보이기 때문이다.
  승인 창의 자동 학습은 방금 넣은 비밀번호로 다시 서명한다.
- 자율 결제 한 건은 검사 때 읽은 서명 값을 끝까지 들고 간다 — 자율 금액·화이트리스트·AI 키·결제당/하루 한도를 그 값과
  엄격한 쪽으로 다시 판정한다(검사 뒤 파일 바꿔치기 차단). 등록부에 같은 이름이 둘이면 양쪽 다 첫 항목을 본다.
- **늘 켜져 있는 안전장치(1.4.2, 설정 없음 — `ipc/risk.rs` · `history/guard.rs`):** 비밀번호 없이 나가는 두 길(자율 한도 · 프로젝트 예산)은
  서명 전에 요청을 결제 내역과 대조한다. ① 연타 차단 — 같은 결제 대상(402 를 낸 최종 URL 의 출처 + 경로, 쿼리 제외)에 금액만 다른 결제가 10분 안에 있었으면 두 길 모두,
  같은 판매자(받는 주소 또는 출처)에게 10분 안에 4번 나갔으면 자율 한도 길을 멈춘다. ② 판매자 주소 고정 — 판매자 출처
  (`scheme://host[:port]`)에 전에 결제한 받는 주소와 다르면 두 길 모두 멈춘다. 멈춘 결제는 승인 창으로 가고, 창은 같은 판정을
  `payment_risks` 로 받아 기본 영역에 경고로 보인다. 사람이 바뀐 주소로 결제하면 그 주소도 아는 주소가 된다.
  근거는 내역 파일이라 설정 보호(서명) 대상이 아니다.
- 남은 틈:
  - **되감기는 프로세스 안에서만 막는다.** 본 것보다 오래된 `seal.json` 은 «지워짐» 이지만, 앱을 다시 켜면 그 기억이 없다.
    같은 이유로 1.3.2 이전의 `wallet.enc`(v3) 사본을 되돌려 놓고 기록을 지우면 «처음» 으로 보인다. 둘 다 되돌릴 수 없는
    저장소(Keychain 등)에 마지막 기록을 남겨야 닫힌다.
  - `auto_lock_mins`·`lock_on_blur` 는 보호 대상이 아니다 — 앱 밖에서 자동 잠금을 끄면 풀린 세션이 오래 간다.
  - `spend.json` 을 지우면 하루 사용액이 0 부터 다시 센다.
  - 프로젝트 예산 경로는 보호를 보지 않는다 — 판매자 목록과 예산이 메모리에만 있어 넓힐 수 있는 폭이 그 예산 안이다.

### 1½. 에이전트 키 · AI 예산(위임장) · 조달 영수증 (1.1)

화면 이름은 «AI 예산», 코드·파일·헤더 이름은 mandate(이 문서의 «위임장»). AI 에게 가는 거절 표시는 «[AI 예산 밖]» / «[Outside mandate]».

AI 마다 등록할 때 다른 **에이전트 키**(ed25519)를 준다 — Antigravity 는 `antigravity`, Claude Code 는 `claude-code`, Codex 는 `codex`.
Antigravity 는 CLI 를 부르지 않고 `~/.gemini/config/mcp_config.json` 의 `mcpServers.budu` 를 직접 고치고(다른 항목은 그대로), Claude Code·Codex 는 CLI 등록을 대행한다.
GUI 가 키를 만들어 `~/.budu/agents/<이름>.key`(0600)에 두고 공개키를 `agents.json` 에 적고, MCP 등록에 `BUDU_AGENT=<이름>` 을 싣는다.
다른 MCP 서버는 설치하지도 지우지도 않는다. 이 키는 돈을 못 옮긴다 — 결제 서명은 여전히 GUI 의 지갑 키만 한다.

| 문서 | 누가 서명 | 무엇 |
|---|---|---|
| **요청 서명** | 에이전트 키 | 요청의 모든 필드(임대 빼고)를 길이 접두로 이은 바이트(`budu-shared/agent_shared.rs request_message`). GUI 가 등록부와 대조해 «키 없음 / 등록됨 / 등록 안 됨 / 틀림» 으로 가른다. 틀리면 거절, 자동 결제와 프로젝트 예산은 **등록된 키**에만 묶인다 |
| **위임장** | 지갑 키 | 이 AI 의 몫 — 예산·하루 한도·허용 판매자·기간. **상한만**이다: 밖이면 승인 창 없이 거절하고 macOS 알림 + 내역 «막힘» + AI 에게 이유를 돌려준다. 사용액은 따로 장부를 두지 않고 내역에서 센다(만료·되돌림은 저절로 빠진다). `mandates[-<체인>].jsonl` 에 덧붙이기만, 마지막 유효한 줄이 지금 판 |
| **조달 영수증** | 에이전트 키 | 응답을 다 받은 뒤 사이드카가 서명 — 결제 서명·정산 tx·판매자·금액·URL·받은 시각·**응답 SHA-256**·바이트 수·위임장 id. 정산 기록에 실려 GUI 가 내역 줄에 붙인다(결제·AI·위임장·등록된 키가 다 맞을 때만). 영수증 CSV 에 원문 그대로 나간다 |

서명 형식은 **Solana offchain message v0**(`\xffsolana offchain` ‖ 0 ‖ 형식 ‖ 길이 ‖ 본문) — 제3자가 `solana-offchain-message` 로
그대로 검증할 수 있다(공식 테스트 벡터를 고정). 위임장·영수증은 서명한 JSON 원문을 그대로 들고 다녀 정규화가 필요 없다.
위임장 원문은 구매자의 총 예산·하루 한도·다른 허용 판매자 목록을 담고 있으므로 결제 재요청 HTTP 헤더(`X-Budu-Mandate`)로
판매자에게 보내지 않는다(호출자가 임의로 붙이는 것도 차단). 사후 감사와 제3자 검증은 온체인 SPL Memo(`budu:<해시>:<난수>`),
로컬 조달 영수증, 그리고 사용자가 직접 공유하는 검증 링크로 연결한다. 영수증이 위임장 안인지 보는 검증 로직은
`budu-shared/agent_shared.rs receipt_within`. 검증 페이지와 회사 신원은 아래 1⅞.

**한 버전 유예:** 키 없는 옛 등록의 요청은 막지 않되 늘 승인 창으로 가고(자동 결제 없음), 키 없이 연 프로젝트 예산만 덮는다.

**알려진 한계:** 에이전트 키 파일은 같은 사용자 권한이면 읽힌다(요청 파일·설정 파일과 같은 경계). 위임장이 막는 것은
«이 AI 가 정해진 몫 밖으로 쓰기» 이지, 같은 사용자 권한의 악성 코드가 아니다 — 그건 여전히 지갑 비밀번호가 막는다.

### 1⅞. 신원 — 메모의 AI 예산 해시 · 웹 검증 페이지 · 회사 도메인 (1.3)

- **메모에 AI 예산 해시**: 판매자가 `extra.memo` 를 정하지 않은 결제가 위임장 아래면 메모를 `budu:<위임장 원문 SHA-256 앞 16바이트 hex>:<16바이트 난수 hex>` 로 쓴다
  (`x402/terms.rs commit_mandate`, 규칙은 `budu-shared/agent_shared.rs` 결제 메모 절). 메모는 지갑이 서명하는 tx 안이라 **영수증 없이 체인만으로** «그 위임장 아래서 낸 결제» 가 묶인다.
  판매자 메모가 있으면 그대로 쓰고(판매자가 글자를 대조한다), 그때 끈은 조달 영수증(`payment_sig` + 위임장 id)이 대신한다. 공식 퍼실리테이터는 `extra.memo` 가 없을 때 메모 내용을 보지 않는다.
- **웹 검증 페이지**(`docs/index.html` · `docs/verifier/` (`app.js` · `verify.js` · `codec.js` · `biz.js` · `biz_ui.js` · `source.js`) → GitHub Pages `https://dinggi5.github.io/budu/`): 서버 없이 브라우저가 솔라나 RPC(제네시스로 네트워크부터 확인)와 회사 도메인을 직접 읽는다.
  외부 스크립트 없음(CSP `script-src 'self'`). 입력은 정산 tx 또는 **검증 링크** — 앱이 위임장·영수증·도메인·암호문 번들을 `#` 뒤 base64url 로 담는다(서버로 안 간다).
  판정 9항목: 정산 · 결제 모양 · AI 예산 서명(서명자 = 결제한 지갑) · 영수증 · 결제↔AI 예산 끈(메모 해시 또는 영수증) · 범위(판매자·기간·건당 금액 — 누적은 한 건으로 알 수 없다) · 회사 도메인 · 원천 API 증빙(`source_hash`·`verify_url`) · 비즈니스 기밀 데이터 보호(솔트 SHA-256 또는 WebCrypto X25519 로컬 복호화).
  판정 규칙은 `verify.js judge` 한 곳이고, Rust 와 같은 결론인지는 `docs/test/vector.json`(Rust 가 뜬 정답)을 양쪽 테스트가 함께 읽어 고정한다(교차 테스트 23건).
  메인넷 공식 RPC 는 브라우저 요청을 403 으로 막아 기본값은 PublicNode(CORS 열림).
- **회사 신원 = 도메인 증명**(did:web 방식, `identity.rs`): 회사가 `https://<도메인>/.well-known/budu.json` 에 `{v:1, name, wallets[]}` 를 올리면 페이지가 결제 지갑이 그 목록에 있는지 본다.
  방향은 «도메인 → 지갑» 하나라 위임장 형식은 그대로다(도메인은 서명 밖 힌트). 브라우저가 읽으므로 그 도메인이 CORS 를 열어야 하고, 설정 «회사 신원»(«비즈니스 모드» 로 한 번 전환하면 열린다, 되돌리기 없음)의 확인 버튼이 그것까지 본다.
  국세청·LEI 등록부 배지는 예선 뒤.

### 1.9. 솔라나 스마트 계정 — Squads 비즈니스 금고 (1.4)

`src-tauri/src/vault/` (`protocol.rs` · `msg.rs` · `build.rs` · `rpc.rs` · `store.rs` · `exec.rs` · `create.rs`).

- **왜 «금고 → 부두 지갑 충전» 구조인가 (페이실리테이터 실측)**:
  메인넷 기본 페이실리테이터(`facilitator.payai.network/supported`)는 Path 1(최상위 `TransferChecked` 만 허용)만 지원하고 `smartWalletSupported` 를 열지 않는다(`x402.org/facilitator` 만 데브넷 한정 Path 2 지원). Squads 금고에서 바로 x402 를 쏘면 송금이 Squads CPI 안쪽이라 메인넷 페이실리테이터에서 거절된다.
  따라서 회사 자금은 **Squads v4 금고 PDA(Vault PDA — 설정 «금고 입금 주소»)** 의 USDC 계좌에 보관하고(멀티시그 PDA 자체가 아님), 부두 지갑을 **온체인 지출 한도(SpendingLimit) 서명자**로 등록해 정해진 주기·한도 안에서만 부두 지갑으로 USDC 를 충전한다. x402 결제는 부두 지갑이 기존 Path 1 그대로 처리한다.
- **손 직렬화 · 자체 검증**: 결제·송금 코어와 마찬가지로 Anza SDK 없이 `SQDS4ep65T869zMMBKyuUq6aD6EgTu8psMjkvj52pCf` 의 PDA·Borsh 계정(`ProgramConfig`·`Multisig`·`SpendingLimit`)과 명령(`spending_limit_use`, 데브넷 전용 `multisig_create_v2`+`multisig_add_spending_limit`)을 직접 직렬화하고, 독립 역파서로 자체 검증한 뒤 서명한다.
- **저장·안전장치**: 연결 정보는 체인별 `~/.budu/vault(-체인번호).json`, 충전 기록은 계정·체인별 `vault_topups` 에 `write_atomic_durable` 로 선기록한다. 긴급 잠금·잠금 세대·중복 충전 방지·네트워크/계정 대조를 송금 코어와 동일하게 적용하며, 테스트 금고 즉시 생성은 데브넷으로만 제한한다.

### 1¾. 절약 — 응답 캐시 · 판매자별 빈도 한도 (1.2)

`budu-mcp/src/saving.rs`. 돈의 경계(한도·예산·승인)는 그대로 GUI 가 건다 — 이건 같은 데이터를 두 번 사지 않게 하는 쪽이다.

- **응답 캐시**: 인자 없는 GET 을 결제하고 내용을 끝까지 받았고(글자 응답만) 판매자가 `Cache-Control: max-age` 를 줬으면 그 시간(최대 24시간) 동안 보관한다.
  열쇠는 체인 · 지갑 계정 · AI · 정규화한 URL이고, 리다이렉트를 거쳐 다른 주소가 판 내용은 보관하지 않는다. 같은 AI 면 다른 프로젝트가 산 것도 돌려주지만(프로젝트 영수증엔 처음 산 프로젝트의 결제만 남는다) 다른 AI 가 산 것은 돌려주지 않는다 — 내역(`get_history`)도 그 AI 의 결제만 보인다. 만료 파일은 다음 보관 때 지운다.
  같은 체인·계정·AI·URL 을 다시 부르면 **판매자에게 묻지 않고** `status: "cached"`·`saved` 로 돌려준다(`payment: "none"`). 헤더가 없거나 `no-store`·`no-cache` 면 보관하지 않는다 — 신선도는 판매자가 정한다. AI 가 `fresh: true` 로 부르면 건너뛴다.
- **절약 기록**: 캐시가 답할 때마다 `savings[-체인].jsonl` 에 한 줄(형식은 `budu-shared/policy.rs SavingEntry`). 결제 내역 «전체 결제 내역» 머리에 «오늘 결제 n건 · 중복 n건 · x USDC 절약».
- **판매자별 빈도 한도**: 같은 판매자에게 1분에 10건(내역 기준)을 넘게 내려 하면 승인 창 전에 멈춘다.
- **판매자 토큰 계정 확인**: «있음» 만 사이드카 메모리에 10분 기억한다(`(체인, 받는 주소, 민트)`). «없음»·RPC 오류는 매번 다시 본다.
- 데모 판매자 budu-port 는 응답마다 신선도를 단다(파고 30분 · 물때 12시간 · 혼잡 15분), 묶음 `/busan-arrival-brief`(세 데이터를 한 번 결제로), 무료 `/stats`(엔드포인트별 판매 건수).

### 1.10. 서명 전 시뮬레이션 · 성공 후 정산 · 기밀 첨부 · 자동 업데이트 (1.5.x)

- **서명 전 시뮬레이션 (`packages/budu-shared/src/solana/simulate.rs` · `src-tauri/src/simulate/`)**: x402 결제 · Squads 금고 충전 · 직접 송금 모두 서명 직전 `getMultipleAccounts`(전)와 `simulateTransaction(..., accounts)`(후)를 raw base64 로 파싱해 SPL Token / Token-2022 계좌 상태와 잔액 변화(delta)를 대조하고, 어긋나거나 실패하면 서명을 차단(fail-closed)하며 승인 창에 미리보기를 표시한다.
- **성공 후 정산 & 메타 영수증 (`packages/budu-port/lib/pay-on-success.mjs` · `meta-receipt.mjs` · `packages/budu-shared/src/agent_shared/source.rs`)**: `budu-port` 는 결제 서명 사전 `verify` → 9.5초 마감 시간 안 원천 공공 API 호출 및 엔드포인트 스키마 검증 → 성공 시에만 `facilitator.settle()` 을 호출해 장애 시 0 USDC 를 보장하고, 응답에 원천 바이트 SHA-256(`source_hash`)과 공식 `verify_url` 을 실어 보낸다.
- **유사 주소 경고 & 외부 응답 출처 추적 (`src-tauri/src/similar/mod.rs` · `packages/budu-mcp/src/taint.rs`)**: 주소 오염(앞 3자·뒤 3자 일치 또는 1~2글자 변조)과 최근 16건·15분 외부 응답·리다이렉트 교차 출처 URL/주소를 상시 추적해 자율 결제·프로젝트 예산·자동 학습을 차단한다.
- **기밀 비즈니스 데이터 첨부 (`packages/budu-shared/src/biz_memo.rs` · `src-tauri/src/biz_privacy.rs` · `docs/verifier/biz.js`)**: `biz_meta`(최대 2,048B)를 에이전트 서명에 묶고 온체인에는 난수 솔트 SHA-256(`:h:`) 또는 X25519+HKDF-SHA256+AES-256-GCM 암호문(`:x:` / 256B 초과 시 `:xh:` + 검증 링크 번들 `b`)만 기록한다. 감사 개인키는 기기에 저장하지 않고 1회만 표시한다.
- **앱 내 자동 업데이트 (`src-tauri/src/updater.rs`)**: `tauri-plugin-updater` Ed25519 서명·버전 바인딩 검증과 금융 작업 상호 배제 잠금(`FINANCE_GATE`)으로 안전한 업데이트 설치·재시작을 보장한다.

### 1.11. 게이트웨이 수수료 원장 · 데이터 디렉터리 · 무역 경비 ERP 전표 (1.6)

- **x402 게이트웨이 거래 수수료 원장 및 공급사 정산 (`packages/budu-port/lib/ledger.mjs` · `payout.mjs` · `payout-chain.mjs` · `settlement-routes.mjs`)**: `budu-port` 는 `Pay-on-Success` 정산이 확정된 건만 `fee-ledger.jsonl` 에 원자적 잠금(`money.mjs`)으로 기록하고, 공공 원천(`/wave`·`/tide`·`/congestion`)은 중개 수수료 0%, 가공 브리핑(`/busan-arrival-brief`)은 부두 100%, 외부 민간 파트너 API는 기본 10%(1000 bps · 도메인 인증 시 첫 100 USDC·최대 90일 0% 프로모션)를 정수 micro-USDC 로 계산한다. 공급사 수익 정산(`payout.mjs`)은 `reserve → transfer → finalize` 2단계 영속 예약과 온체인 `TransferChecked` 확인(`payout-chain.mjs`)으로 중복 송금을 막는다.
- **무역·항만 데이터 디렉터리 (`src-tauri/src/directory/mod.rs` · `directory/validate.rs` · `src/data/directory.ts` · `src/screens/ledger/SellersPage.tsx`)**: 화면을 열 때 외부 판매자 서버로 자동 요청을 보내지 않는 로컬 우선 구조. 내장 부산항(`KRPUS`) 카탈로그와 사용자가 가져온 외부 파트너 JSON(v1, `~/.budu/directory_partners.json`)을 표시하며, 수동 «도메인 확인» 은 리다이렉트·프록시·비전역 IP(IANA 특수 대역 포함)를 차단하고 DNS 결과를 고정한 뒤 `/.well-known/budu.json` 을 조회한다. 원클릭 화이트리스트 허용·해제는 기존 거래처 별칭·회사명을 보존하고 `seal_store` 체인 대조·잠금 해제를 그대로 거친다.
- **무역 경비 정산서 & 회계·ERP 전표 (`src-tauri/src/job_meta.rs` · `receipt/mod.rs` · `receipt/csv.rs` · `receipt/erp.rs` · `receipt/statement_html.rs`)**: 프로젝트마다 선박·항차·B/L·프로젝트 코드(`job_meta[-<체인>].json`)와 회사 사업자등록번호·LEI(`identity.rs`)를 붙이고, 정산 완료 내역을 부두 표준 CSV · 더존 Smart A/WEHAGO 분개 CSV · QuickBooks Online CSV · CargoWise AP Charges JSON · 인쇄용 무역 경비 정산서 HTML 5종으로 내보낸다. 환율 환산은 `f64` 없이 정수 스케일 10진수(`parse_decimal_rate`)만 사용하며 CSV 수식 주입 방어(`csv_cell`)를 모든 형식에 일괄 적용한다.
- **도움말 4개 아코디언 개편 (`src/screens/HelpScreen.tsx` · `src/lib/helpContent.tsx` · `helpSafety.tsx` · `helpBusiness.tsx`)**: 시작·비용·안전·비즈니스 4개 카테고리로 재편하고 디렉터리·수수료·ERP 전표·X25519·Squads 금고·9항목 웹 검증기 최신 안내를 반영했다.

---

## 2. 결제 한 건의 순서

원칙: **승인 → 블록해시 → 조립 → 자체 검증 → 서명.** 402 를 받자마자 조립하면 사람이 1분 고민하는 사이
블록해시(60~90초)가 죽는다.

```mermaid
sequenceDiagram
    participant A as AI 에이전트
    participant M as budu-mcp
    participant F as ~/.budu
    participant G as Budu.app (GUI)
    participant S as 판매자 + 페이실리테이터
    participant C as 솔라나

    A->>M: x402_fetch(url, memo, job)
    M->>S: GET url
    S-->>M: 402 + PAYMENT-REQUIRED (accepts[])
    M->>M: 솔라나 USDC exact 요구만 고름 (x402.rs pick_requirement_for)
    M->>F: payment_request.json (조건·체인·계정·작업·임대)
    G->>F: 1초 폴링 / 감시 스레드 (ipc/mod.rs, ipc/watchdog.rs)
    G->>G: 창 전 한도 검사 — 넘으면 창 없이 거절 (refuse_over_limit)
    alt 프로젝트 예산·자율 결제 안
        G->>G: 메모리 키로 자동 승인 (job/mod.rs / session/mod.rs)
    else
        G->>G: 승인 시트 — 사람이 비번 (PaymentApprovalModal → approve_payment)
    end
    G->>G: 조건 재대조 → 잠금 → 한도 예약 (x402/mod.rs do_sign_x402)
    G->>C: getLatestBlockhash
    G->>G: v0 메시지 조립 → 자체 검증 → 부분 서명 (svm_x402/mod.rs)
    G->>F: 내역 "signed" 먼저 기록 → payment_result.json
    M->>S: 같은 요청 + PAYMENT-SIGNATURE
    S->>C: 수수료 서명 더해 제출
    S-->>M: 200 + PAYMENT-RESPONSE (정산 tx) + 본문
    M->>F: x402_settlements (delivered 여부)
    M-->>A: 본문 (또는 «돈이 나갔을 수 있음» 경고)
    G->>C: 우리 서명이 든 tx 찾기 (confirm/mod.rs)
    G->>G: settled / reverted / expired — 안 나갔으면 한도·예산 환불
```

핵심 불변식 몇 개:

- **서명 = 돈이 나간 것으로 센다.** 부분 서명된 tx 도 «내 USDC 를 빼갈 권한» 이라 서명하는 순간 일일 한도에 적는다.
  정산 확인에서 «안 나감»(만료·체인 실패)일 때만 기록 하나당 한 번 돌려준다(`limits::refund_once`).
- **「없음」은 확정된 뒤에만 말한다.** 블록해시의 마지막 유효 높이가 finalized 된 뒤 목록을 끝까지 봤을 때만 expired.
  끝까지 못 봤으면 판정을 미룬다 — 나간 돈을 안 나갔다고 적는 쪽이 위험한 실패다(`confirm/mod.rs` 머리).
- **판매자가 준 tx id 를 믿지 않는다.** 그 tx 의 `signatures[1]` 이 우리 서명인지 본다.
- **돈의 행방 세 갈래**(`flow.rs payment_state`): 안 나감 / 나감 / 나갔을 수 있음. 마지막 둘이면 AI 에게 «다시 내지 마라» 를 붙인다.

---

## 3. 어디부터 읽을까

결제 코어 → 정책 → 승인 → 어댑터 순서가 의존 방향과 같다.

| 순서 | 파일 | 무엇을 보면 되나 |
|---|---|---|
| 1 | `src-tauri/src/svm_x402/mod.rs` · `svm_x402/tests.rs` | 트랜잭션 4명령 손 직렬화, `verify_message` 의 자체 검증 규칙, 정답지 테스트 `matches_official_client_byte_for_byte` |
| 2 | `src-tauri/src/x402/mod.rs` | 정책 껍데기: 조건 대조 → 잠금 → 한도 예약 → 블록해시 → 서명 → 먼저 적기. 실패 시 환불 |
| 3 | `src-tauri/src/limits/mod.rs` · `job/mod.rs` · `session/mod.rs` | 한도 장부, 프로젝트 예산(사람이 연 «이 프로젝트 N USDC 까지»), 자율 결제 세션. 키는 메모리에만(zeroize) |
| 4 | `src-tauri/src/ipc/mod.rs` · `ipc/watchdog.rs` | 요청·결과 파일, 승인 중재(동시에 한 건), 웹뷰가 잠들어도 창을 깨우는 감시 스레드 |
| 5 | `src-tauri/src/confirm/mod.rs` · `history/mod.rs` | 정산 확정, 감사 로그(내역) |
| 6 | `packages/budu-mcp/src/flow.rs` · `x402.rs` · `payment.rs` | 402 고르기, 리다이렉트 가드, 한 번에 한 결제, 승인 대기, 결과 JSON |
| 6½ | `src-tauri/src/send/mod.rs` | 사람이 하는 «보내기»(SOL: System Transfer · USDC: ATA CreateIdempotent + TransferChecked). AI 길과 따로, 늘 비밀번호. rent 는 보낼 때 실측 |
| 7 | `src-tauri/src/keys.rs` · `wallet/mod.rs` | BIP-39 → SLIP-0010 ed25519(팬텀과 같은 경로), Argon2id + AES-256-GCM |
| — | `packages/budu-shared/src/policy.rs` | 두 크레이트가 같이 읽는 파일 규칙 |
| — | `packages/budu-shared/src/agent_shared.rs` · `src-tauri/src/agents/mod.rs` · `packages/budu-mcp/src/agent.rs` | 에이전트 키·요청 서명·위임장·조달 영수증 형식 / GUI 쪽 판정·위임장 서명·화면 / 사이드카 쪽 서명 |

프론트(`src/`)는 표시와 입력만 한다. 금액·상태 판정은 `src/lib/ledger.ts` 한 곳, 승인 시트는
`src/components/PaymentApprovalModal.tsx`, 큰 창의 뿌리는 `src/screens/WalletScreen.tsx`.

---

## 4. 직접 짠 것과 기댄 것

| | 무엇 | 왜 |
|---|---|---|
| 직접 | 솔라나 v0 메시지·명령 직렬화, SLIP-0010, compact-u16, 주소 정렬 | Anza 인터페이스 크레이트는 버전이 두 벌로 갈려 Tauri 의존성과 부딪힌다. 대신 **공식 클라이언트 바이트와 한 바이트도 다르지 않음**을 테스트로 고정 |
| 직접 | 솔라나 JSON-RPC (reqwest) | 같은 이유. 부르는 메서드가 몇 개 안 된다 |
| 기댐 | ed25519-dalek, argon2, aes-gcm, bip39 계열, rmcp(MCP SDK), Tauri 2 | 암호 기본 요소와 플랫폼은 직접 짜지 않는다 |

정답지는 `packages/budu-port/golden.mjs` 가 공식 `@x402/svm` ExactSvmScheme 으로 고정 입력의 tx 를 만들어
`src-tauri/src/svm_x402_golden.json` 에 남긴 것이다(네트워크 없이, 가짜 RPC 로).

---

## 5. 데이터 (`~/.budu/`)

| 파일 | 쓰는 쪽 → 읽는 쪽 | 내용 |
|---|---|---|
| `wallet.enc` | GUI | 암호화된 시드 + 평문 계정 주소 목록(MCP 도 비번 없이 주소를 읽는다) |
| `seal.json` | GUI | 설정 보호 — 한도·자율 결제·화이트리스트·AI 키 등록부를 지갑 키(계정 0)로 서명한 오프체인 메시지 |
| `settings.json` | GUI → MCP | 체인·체인별 한도(`limits`)·RPC·언어 |
| `payment_request.json` / `payment_result.json` | MCP ↔ GUI | 결제 요청 한 건 / 그 결과 |
| `app_alive.json` / `mcp_alive.json` | 서로 | 하트비트(앱이 꺼져 있으면 MCP 가 즉시 안내) |
| `history[-<체인>][-a<계정>].json` | GUI → MCP | 감사 로그. 넘친 기록은 옆의 `.archive.jsonl` |
| `sol_sends[-<체인>][-a<계정>].json` | GUI | 사람이 직접 한 «보내기»(USDC·SOL, 줄마다 `token`) 기록 — AI 결제 내역·한도와 따로. 파일 이름은 SOL 만 보내던 때 그대로. «보내는 중» 은 체인 확인·블록해시 만료로 결말 |
| `x402_settlements[-<체인>].json` | MCP → GUI | 판매자가 준 정산 결과와 «본문 받음» 신호 |
| `spend` · `trusted` · `job_names` `[-<체인>].json` | GUI | 오늘 사용액 · 화이트리스트(주소록에서 자동 승인을 켠 주소, 승인 때 자동 학습은 옵션) · 프로젝트 별명 |
| `contacts[-<체인>].json` | GUI | 거래처 주소록 — 주소의 별칭·회사(이름표만). 자동 승인 여부는 담지 않는다(정본은 `trusted`, 설정 보호 대상) |
| `directory_partners.json` | GUI | 사용자가 가져온 외부 무역·항만 파트너 디렉터리(JSON v1, 최대 100곳 · 1 MiB) |
| `job_meta[-<체인>].json` | GUI | 프로젝트별 무역 참조 정보(선박·항차·B/L 번호·프로젝트 코드) — 정산서·ERP 전표 내보내기에 결합 |
| `lock.json` | GUI | 긴급 잠금 |
| `agents.json` · `agents/<이름>.key` · `agents/<이름>.alive.json` | GUI → MCP | 에이전트 등록부(공개키) · 에이전트 키(0600, 사이드카가 요청마다 다시 읽는다 — 회수하면 바로 키 없는 연결) · AI 마다 하트비트 |
| `mandates[-<체인>].jsonl` | GUI | 지갑 키로 서명한 위임장(덧붙이기만) |
| `cache/<sha256>.json` · `savings[-<체인>].jsonl` | MCP → GUI | 응답 캐시(결제하고 끝까지 받은 글자 응답, 판매자의 `Cache-Control: max-age` 동안) · 캐시가 대신 답한 중복 결제 기록(화면 «오늘 중복 n건 · x 절약») |
| `tokens[-<체인>].json` | GUI | 사용자 지정 SPL · Token-2022 토큰 목록 |
| `vault[-<체인>].json` · `vault_topups` | GUI | 연결된 Squads v4 금고 설정 및 충전 기록 |
| `taint/` | MCP (파일 잠금) | 최근 16건·15분 외부 응답 교차 출처 URL·주소 오염 추적 저장소 |
| `approvals/<id>.json` | GUI → MCP | 결제 시도 기록(sending → done/failed/handed). 요청이 사라져도 MCP 가 결말을 읽는 자리. 경합은 순서로 닫는다: **GUI 는 기록을 먼저 쓰고 요청을 확인, MCP 는 시간 초과면 요청을 먼저 지우고 기록을 읽는다**(`budu-shared/policy.rs` 결제 시도 기록 절) |

데브넷은 접미 없이, 메인넷은 `-101` 접미, 계정 1 이상은 `-a<n>` 접미(`budu-shared/policy.rs chain_file_name·account_file_name`).
연습 기록이 실돈 장부에 섞이지 않게 이름부터 가른다.

---

## 6. 검사

```bash
npm run check
```

`scripts/check.mjs` 한 줄: 디자인 규칙(글자 3단계 · 색 2가지) → `tsc` → `budu-shared` clippy·test → `budu-mcp` clippy(`-D warnings`)·test → 사이드카 빌드(없으면) → `src-tauri` clippy·test → `budu-port` 단위 테스트 → 웹 검증 페이지 테스트(`docs/test/verify.test.mjs`). GitHub Actions(`.github/workflows/check.yml`)가 PR·main 푸시마다 같은 한 줄을 macOS · Windows 매트릭스 러너에서 돌린다.
`npm run lint` / `npm run test` 는 각각 그 반쪽.

- 단위 테스트는 큰 모듈만 옆 파일 `<모듈>/tests.rs` 로 뺐고(`ipc`·`history`·`wallet`·`settings`·`connect`·`limits`·`tray`, MCP 의 `payment`·`flow`·`x402`·`taint`), 나머지는 파일 안 `mod tests` 다.
- 네트워크가 필요한 테스트(데브넷 실결제·실 RPC)는 `#[ignore]` — `cargo test -- --ignored` 로 따로 돈다.
- 아직 `cargo fmt` 를 맞추지 않았다(맞추면 diff 가 저장소 전체라 따로 한 번에 한다).

---

## 7. 알려진 한계 (현재 범위)

- 결제 방식은 x402 V2 · 솔라나 `exact` · USDC 하나(직접 송금은 SOL · SPL · Token-2022 지원). EVM·V1 은 범위 밖.
- 한 번에 결제 한 건, 열린 프로젝트 예산 하나.
- macOS(Apple Silicon · Developer ID 서명·애플 공증, `docs/RELEASE.md`) 및 Windows(x64 · NSIS 설치본, 코드 서명 승인 대기 중 · `docs/CODE-SIGNING-POLICY.md`)를 지원한다.
- 정산 확인(`confirm/mod.rs`)은 **지금 활성 체인**의 내역(본 파일 + 보관 파일)만 본다. 다른 체인의 기록은 그 체인으로 돌아올 때까지
  «정산 대기» 로 남는다(보수 쪽 실패 — 나간 돈을 안 나갔다고 적지는 않는다). 보관 파일은 고른 목록을 (길이·수정 시각)과 함께 기억해 바뀔 때까지 다시 읽지 않고,
  거기서는 일주일 안의 기록만 체인에 묻는다(판정이 영영 안 나는 옛 기록이 10초마다 RPC 를 부르지 않게 — 돌려줄 표시는 끝까지).
- 요청·결과를 파일로 주고받는다(소켓 아님) — 두 프로세스가 따로 죽고 살아도 상태가 남고, 사람이 `~/.budu` 를 열어 볼 수 있어서.
  대신 임대(lease)·하트비트·한 건 중재 같은 장치가 그만큼 붙었다(`ipc/mod.rs`).
