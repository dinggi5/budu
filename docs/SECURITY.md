# 부두 보안 모델과 공격 차단 기록

AI에게 지갑을 그대로 맡기면 프롬프트 인젝션이나 설정 변조 한 번으로 큰 금액이 빠져나갈 수 있습니다. 그래서 부두는 AI(`budu-mcp`)나 로컬 설정 파일이 밖에서 조작되더라도 **지갑 키 서명 없이는 개인키가 새거나 임의 명령(`Approve`·`SetAuthority`)이 서명되지 않고, 자율 한도와 Squads v4 금고 상한을 넘을 수 없도록** 구조를 나누고 자동 테스트로 검증했습니다.

아래 내용은 위협 모델과 공격 테스트 **B01–B17**(전체 CI 자동 테스트 **436건 통과**)를 정리한 문서입니다.

---

## 1. 신뢰 경계 (3개 프로세스 분리)

부두는 **판매자와 통신하는 프로세스**와 **개인키를 보관·서명하는 프로세스**를 아예 따로 둡니다.

```text
AI 에이전트 ──stdio MCP──▶ budu-mcp (키 없음) ──~/.budu 파일──▶ Budu.app (암호화 키 · 정책 · 서명)
                                │                                    │
                                ▼                                    ▼
                        x402 판매 서버 (HTTPS)               Solana RPC (정산 확인 · Squads 충전)
```

| 경계 | 원칙 |
| :--- | :--- |
| `budu-mcp` → `Budu.app` | 요청 파일(`payment_request.json`)은 **아무나 고칠 수 있다고 가정**합니다. 그래서 GUI가 체인, 계정, 금액, 받는 주소, 에이전트 키 서명, 위임장, 한도를 전부 다시 대조합니다. |
| `Budu.app` → 트랜잭션 서명 | 외부에서 내려준 바이트에 그대로 서명하지 않습니다. `svm_x402.rs`가 v0 메시지를 **직접 조립하고 독립 역파서로 다시 확인**한 뒤에만 서명합니다. |
| Squads v4 금고 → 부두 지갑 | 회사 본체 자금은 **Squads v4 온체인 Vault PDA**에 두고, 부두 지갑은 온체인 `SpendingLimit` 주기·상한 안에서만 충전해 씁니다. |

---

## 2. 주체별 위협 모델 (혼자 할 수 있는 최대 피해)

각 주체가 장악됐다고 가정했을 때 혼자 낼 수 있는 피해의 상한과, 구조적으로 막아 둔 범위입니다.

| 침해 주체 | 혼자 할 수 있는 최대 피해 | 구조적으로 못 하는 일 | 차단 장치 | 근거 |
|---|---|---|---|---|
| **프롬프트 인젝션된 AI 에이전트** | 사람이 미리 열어 둔 자율 한도·프로젝트 예산·위임장 범위 안에서 허용 판매자 호출 | 개인키/비밀번호 열람, 한도 초과, 미허용 판매자 결제, `Approve`/`SetAuthority` 서명 | 에이전트 키 서명 검증, 위임장(`mandates.jsonl`) 상한 강제, 승인 창 강제 | B01, B03, B05 |
| **장악된 `budu-mcp` 프로세스** | `~/.budu/payment_request.json` 에 위조 요청 작성 | 개인키·시드 접근, GUI 한도·잠금 우회, 승인 중인 요청 바꿔치기 | 키 미보유, GUI 조건 재대조, TOCTOU 요청 스왑 차단 | B02, B07, B08 |
| **로컬 파일 변조 (동일 PC 외부 프로세스)** | `settings.json`·`trusted.json`·`agents.json` 평문 수정 | 서명(`seal.json`) 없이 자율 결제 한도·화이트리스트·에이전트 등록부 완화 | 계정 0 서명 `seal.json` + `wallet.enc` v4 AES-GCM AAD 바인딩 | B02, B09 |
| **악성 x402 판매자 / 네트워크 MITM** | 거짓 402 조건, 302 리다이렉트, 가짜 정산 TX, 악성 메모 문자열 응답 | 임의 명령 서명 유도, 리다이렉트로 `PAYMENT-SIGNATURE` 탈취, 평문 HTTP 전송, `budu:` 위임장 메모 사칭 | 닫힌 TX 조립, 재요청 리다이렉트 금지, HTTPS 강제, BiDi/제어문자 제거, `signatures[1]` 대조, 연타 차단, 판매자 주소 고정, 유사 주소 경고 | B01, B10, B11, B12, B13, B15, B16, B17 |
| **부두 지갑(Hot Wallet) 단독 탈취** | 부두 지갑에 충전된 소액 운영 잔액 + Squads `SpendingLimit` 남은 주기 한도 | **Squads v4 회사 금고(Vault PDA) 본체 자금 인출**, 임의 Squads 명령 실행 | 온체인 Squads v4 멀티시그 + `SpendingLimit` 주기 상한, 독립 역파서 검증 | B04 |
| **위조 영수증/링크 제출자 (감사 단계)** | 변조된 `#` 검증 링크 제출 | 체인에 없는 결제·다른 지갑의 위임장·위조된 응답 해시·타사 도메인 통과 | 서버 없는 웹 검증기(`docs/verify.js`) + Rust 정답 벡터(`vector.json`) 교차 검증 | B14 |

---

## 3. 공격 시나리오별 차단 테스트 결과표 (B01–B17)

모든 항목은 `npm run check` (CI macOS 러너)에서 매 커밋 자동으로 검증합니다.

| ID | 공격 시나리오 | 기대 결과 | 구현 파일 | 검증 테스트 (통과) |
|---|---|---|---|---|
| **B01** | 블라인드 서명 / `Approve`·`SetAuthority` 등 임의 솔라나 명령 주입 또는 바이트 변조 | 닫힌 4명령(`ComputeBudget`×2 + `TransferChecked` + `Memo`) 외 전면 거절, 공식 `@x402/svm` 바이트 100% 일치 | `src-tauri/src/svm_x402.rs` | `svm_x402::tests::verify_rejects_any_tampering`, `matches_official_client_byte_for_byte`, `refuses_overlapping_accounts_and_bad_inputs` |
| **B02** | 앱 외부에서 설정 파일(자율 한도·화이트리스트·AI 키 등록부)을 몰래 완화하거나 `seal.json` 삭제 | 자율이 꺼져 있어도 변조 팝업 표시 및 자율 결제 즉시 차단, 중복 에이전트 삽입 시 첫 항목 고정 | `src-tauri/src/seal.rs`, `src-tauri/src/seal_store/` | `seal::tests::loosening_is_per_field`, `verify_checks_signer_kind_and_bytes`, `seal_store::tests::danger_regardless_of_autopay`, `protection_round_trip`, `duplicate_agent_uses_first_entry` |
| **B03** | 건당/일일 한도 초과, 음수·정수 오버플로·초과 소수점 절사, 중복 환불, 미래 날짜 조작으로 한도 우회 | 승인 창 진입 전 즉시 차단, 선예약 장부 기록당 환불 1회 제한, 손상·미래 날짜 장부 fail-closed | `src-tauri/src/limits/` | `limits::tests::enforce_caps_rejects_over_single`, `enforce_caps_rejects_over_daily`, `huge_amounts_are_refused_not_wrapped`, `excess_decimals_rejected_not_truncated`, `refund_once_per_record`, `future_day_spend_ledger_is_rejected_not_reset` |
| **B04** | Squads v4 온체인 비즈니스 금고 충전 TX 변조 또는 잘못된 PDA/주기 상한 해석 | Squads v4 공식 PDA·Borsh 구조 대조, `spending_limit_use` 독립 역파서 검증 실패 시 서명 거부 | `src-tauri/src/vault/` | `vault::tests::pdas_match_live_squads_v4_onchain_addresses`, `spending_limit_use_build_verify_and_tamper_detection`, `decode_spending_limit_and_period_reset` |
| **B05** | 미등록·변조 에이전트 키 사칭, 종료/만료/재전송(replay) 위임장으로 예산 우회 | 키 상태 4분류(없음/등록/미등록/위조) 후 위조 즉시 거절, 위임장 체인 재전송 무시·파일 손상 fail-closed | `src-tauri/src/agents/` | `agents::tests::verdict_separates_keyless_registered_unregistered_and_tampered`, `mandate_fence`, `mandate_chain_links_edits_breaks_on_end_and_ignores_replays`, `mandate_file_damage_fails_closed_but_forgives_a_torn_tail` |
| **B06** | `wallet.enc` 버전 다운그레이드(v4 보호 표식 제거), 평문 `wallet.json` 주입, 과도한 KDF 파라미터로 OOM DoS | AES-GCM AAD 인증 실패, 평문 지갑 무시, 비정상 KDF 비용 메모리 할당 전 거부 | `src-tauri/src/wallet/` | `wallet::tests::protected_mark_survives_version_edits`, `plaintext_wallet_json_is_ignored`, `absurd_kdf_cost_is_refused_before_allocating`, `wrong_password_fails` |
| **B07** | 사람이 승인 창을 보고 있는 사이 같은 요청 ID로 금액·수취 주소를 바꿔치기 (TOCTOU 스왑) | 승인 시점 원문 스냅샷과 불일치 시 즉시 거절, 동시 승인 겹침 차단 | `src-tauri/src/ipc/` | `ipc::tests::approval_refuses_a_request_swapped_under_the_same_id`, `admit_approval_refuses_overlap`, `over_limit_request_is_refused_before_the_prompt` |
| **B08** | 정산 완료된 결제를 거절/취소로 덮어써 한도 환불 유도 | 정산 시도 기록(`approvals/<id>.json`) 불변성 유지, 완료된 결제 덮어쓰기 차단 | `src-tauri/src/ipc/` | `ipc::tests::reject_never_overwrites_a_settled_payment`, `settled_attempt_result_reads_the_record` |
| **B09** | 직접 송금(SOL/USDC) 시 자기 자신·0원·PDA 주소 송금 또는 서명 전 바이트 변조 | 주소/금액 규칙 검증 및 직렬화 바이트 비트 플립 감지 후 서명 거부 | `src-tauri/src/send/` | `send::tests::usdc_message_layout_and_byte_flips`, `usdc_refuses_self_zero_and_pda`, `refuses_self_system_and_zero` |
| **B10** | 악성 판매자가 302 리다이렉트로 `PAYMENT-SIGNATURE` 헤더를 제3자 서버로 탈취 | 결제 재요청 시 리다이렉트 전면 금지, 비암호화 평문 HTTP(루프백 제외) 전송 차단 | `packages/budu-mcp/src/flow/` | `flow::tests::paid_retry_does_not_follow_redirects`, `payment_only_over_https_or_loopback`, `cleartext_http_with_headers_or_body_is_blocked_before_probe` |
| **B11** | 판매자가 `budu:` 위임장 메모 접두사를 사칭하거나 x402 V1·허용 범위 밖 조건 제시 | `budu:` 예약 메모 제안 자동 스킵, x402 V2 Solana USDC `exact` 외 모든 제안 거절 | `packages/budu-mcp/src/x402/` | `x402::tests::skips_budu_memo_offer_for_valid_later_offer`, `rejects_everything_outside_the_fence`, `v1_is_refused` |
| **B12** | 판매자 설명/메모에 유니코드 BiDi·제어문자를 넣어 승인 창 금액·URL 시각 스푸핑 | 제어문자·BiDi 방향 전환 문자 전부 제거 후 길이 제한 | `packages/budu-mcp/src/x402/` | `x402::tests::clip_strips_controls_and_bidi_and_counts_after_filtering`, `flow::tests::display_safe_url_strips_query_fragment_and_userinfo` |
| **B13** | 판매자가 가짜 정산 TX를 돌려주거나 응답을 중간에 끊어 AI 중복 재결제 유도 | 온체인 `signatures[1]` 일치 검증, 블록해시 finalized 전 만료 금지, 3상태(`안 나감/나감/나갔을 수 있음`) 안내 | `src-tauri/src/confirm/`, `packages/budu-mcp/src/flow/` | `confirm::tests::second_signature_and_failure_are_read`, `expiry_needs_ledger_coverage`, `flow::tests::seller_settlement_link_only_for_clean_success`, `paid_response_cut_short_is_not_plain_success`, `payment_state_table` |
| **B14** | 웹 검증기에서 변조된 위임장·메모 해시 불일치·추가 명령 포함 TX·내부망 SSRF 도메인(`169.254.169.254` 등) 통과 시도 | Rust 정답 벡터(`docs/test/vector.json`)와 100% 동일 판정, 7항목 중 1개라도 어긋나면 실패 | `docs/verify.js` | `docs/test/verify.test.mjs` 21건 전체 (`vector`, `memo-hash-mismatch`, `extra-instructions-break-shape`, `signer-and-tamper`, `scope`, `org-normalize`) |
| **B15** | 판매자가 부르는 값을 조금씩 바꿔(`0.09 → 0.08 → 0.07`) «같은 결제 10분» 검사를 피하거나, 경로를 바꿔 가며 소액 결제를 연달아 유도 | 같은 결제 대상(출처 + 경로, 쿼리 제외)에 금액만 다른 결제가 10분 안에 있었으면 자율 결제·프로젝트 예산을 멈추고 사람에게 묻습니다. 같은 판매자에게 10분 안에 4번 나간 뒤의 자율 결제도 사람에게 묻습니다. 경로가 다른 정상 멀티콜(`/wave`·`/tide`·`/congestion`)은 이 장치에 걸리지 않습니다. | `src-tauri/src/history/guard.rs`, `src-tauri/src/ipc/risk.rs` | `history::tests::amount_only_changes_trip_but_normal_multicall_passes`, `ipc::tests::standing_guards_hold_the_no_password_paths`, `session::tests::job_path_stops_before_approval_on_standing_guard`, `standing_guards_sit_in_both_pre_sign_gates` |
| **B16** | 전에 결제한 판매자 도메인이 다른 받는 주소를 내밀어(서버 침해·중간자) 결제를 가로챔 | 판매자 출처(`scheme://host[:port]`)별로 전에 결제한 주소와 다르면 자율 결제·프로젝트 예산을 멈추고, 승인 창에 주소 변경 경고와 전에 결제한 주소를 보여 줍니다. 대소문자·기본 포트·끝의 점으로 출처를 다르게 적어도 같은 판매자로 봅니다. | `src-tauri/src/history/guard.rs`, `src-tauri/src/ipc/risk.rs` | `history::tests::origin_is_normalized_and_closed`, `pay_to_pin_reads_past_payments_per_origin`, `other_accounts_broken_history_does_not_stall_the_pin`, `ipc::tests::standing_guards_hold_the_no_password_paths` |
| **B17** | 아는 주소와 앞뒤 글자만 같은 주소를 만들어(주소 포이즈닝) 판매자의 받는 주소 자리에 내밀거나, 사람이 내역에서 잘못 복사해 보내도록 유도 | 화이트리스트·결제한 주소·보낸 주소·내 계정 주소·연결한 금고 주소와 앞 4자 또는 뒤 4자가 같거나 앞뒤로 합쳐 5자 이상(각각 2자 이상) 같은 **다른** 주소면 자율 결제·프로젝트 예산을 멈춥니다. 승인 창·보내기 확인 단계·화이트리스트 등록에서 경고와 함께 두 주소의 다른 글자를 표시합니다. 화이트리스트 등록은 닮은 주소면 비교를 띄우고 멈춘 뒤 다시 눌러야 들어갑니다. 자동 학습을 켜 두어도 닮은 주소, 받는 주소가 바뀐 판매자의 주소, 확인하지 못한 주소는 승인해도 화이트리스트에 넣지 않습니다(그 주소로 결제한 뒤에도 같습니다. 넣으려면 설정에서 직접 넣습니다). 대소문자만 다른 주소도 닮은 주소로 봅니다. | `src-tauri/src/lookalike.rs`, `src-tauri/src/ipc/risk.rs` | `lookalike::tests::resemblance_needs_four_on_one_side_or_five_across_both`, `closest_skips_known_and_picks_the_most_similar`, `lookalike_reads_whitelist_and_past_payments`, `ipc::tests::lookalike_pay_to_holds_both_paths` |

---

## 4. 남아 있는 한계

보안 범위를 부풀리지 않기 위해 현재 v1.4.0에 남아 있는 한계와 보완 계획을 그대로 적어 둡니다.

1. **`seal.json` 되감기는 앱이 켜져 있는 동안만 잡습니다.** 실행 중에 봤던 기록보다 오래된 `seal.json`은 변조로 잡아내지만, 앱을 껐다 켜면 이전 기억이 남지 않습니다. 같은 이유로 `wallet.enc` v3 백업으로 되돌린 뒤 `seal.json`을 지우면 처음 설정하는 상태로 인식합니다. 이 부분은 macOS Keychain 같은 외부 저장소에 마지막 세대 해시를 남겨 닫을 예정입니다.
2. **같은 OS 사용자 권한의 악성 코드는 경계 밖입니다.** `~/.budu/agents/<이름>.key`와 `spend.json`은 현재 로그인한 사용자 권한으로 읽고 쓸 수 있습니다. 에이전트 키와 위임장이 막으려는 대상은 프롬프트 인젝션에 걸린 AI가 정해진 몫 밖으로 돈을 쓰는 상황이지, PC 자체를 장악한 악성 코드가 아닙니다. 다만 그런 상황에서도 지갑 개인키는 Argon2id + AES-256-GCM 비밀번호로 잠겨 있고, 회사 본체 자금은 온체인 **Squads v4 `SpendingLimit`**으로 한 번 더 분리됩니다.
3. **자동 잠금 설정은 보호 대상이 아닙니다.** `auto_lock_mins`와 `lock_on_blur`는 `seal.json` 서명 대상에 들어가 있지 않습니다.
4. **로컬 강제와 온체인 강제의 역할이 다릅니다.** AI별 위임장(`mandates.jsonl`)과 일일 한도는 로컬 앱에서 강제하고, 온체인 메모 해시와 위임장 서명으로 제3자가 검증할 수 있게 했습니다. 온체인 자금 상한 강제는 **Squads v4 비즈니스 금고(`SpendingLimit`)** 계층에서 맡습니다.
5. **연타 차단과 판매자 주소 고정은 로컬 결제 내역을 근거로 판정합니다.** 내역 파일(`history-*.json`)은 `seal.json` 서명 대상이 아니라서, 같은 PC의 다른 프로세스가 내역을 고치거나 지우면 이 두 장치는 «처음 보는 판매자» 로 판단합니다(2번과 같은 경계). 그 경우에도 서명으로 보호되는 자율 한도·화이트리스트는 그대로 적용됩니다. 판매자 주소 고정은 처음 결제할 때의 주소를 기준으로 삼으므로(처음 본 것을 신뢰), 첫 결제부터 가짜 주소를 내미는 판매자는 화이트리스트와 사람 승인이 막습니다. 판매자 출처와 결제 대상은 AI 쪽 프로그램(`budu-mcp`)이 요청에 적은 URL, 곧 402 를 실제로 낸 최종 주소(리다이렉트를 따라간 뒤)로 가릅니다. 따라서 판매자 서버가 다른 도메인·서브도메인·포트로 리다이렉트한 뒤 결제를 요구하면 처음 보는 판매자로 판단하고, 판매자가 경로를 매번 바꾸면 «같은 결제 대상» 으로 묶이지 않습니다. 경로만 바꾸는 경우는 판매자별 건수 상한(자율 한도)과 사람이 정한 총액(프로젝트 예산)이 상한이지만, 출처와 받는 주소까지 매번 바꾸면 건수 상한도 묶이지 않습니다. 그때 남는 상한은 결제당·하루 한도와 화이트리스트(등록한 주소로만 자율 결제)입니다. 또 깨진 내역 파일을 앱이 옆으로 치우고 새로 시작한 뒤에는, 보관 파일로 넘어가지 않은 최근 결제의 판매자를 처음 보는 판매자로 판단합니다. 반대로 호출마다 값이 달라지는 판매자(쿼리·본문에 따른 종량 과금)는 같은 경로를 10분 안에 다시 부르면 프로젝트 예산 안에서도 승인 창이 뜹니다.
6. **유사 주소 경고는 이 PC가 아는 주소와만 비교합니다.** 비교 대상은 화이트리스트, 결제하거나 보낸 적 있는 주소(보낸 주소는 계정별 최근 200건), 내 계정과 연결한 금고 주소입니다. 모두 지금 네트워크의 것만 봅니다(데브넷에서 쓰던 주소와 닮은 주소는 메인넷에서 잡지 않습니다). 이 가운데 읽지 못한 목록은 비교에서 빠집니다. 처음 쓰는 주소가 다른 곳의 진짜 주소와 닮았는지는 알 수 없고, 한쪽만 3자 이하로 같거나 앞뒤를 합쳐 5자에 못 미치게 같은 주소는 잡지 않습니다(우연히 겹치는 경우가 많아 뺐습니다). 경고는 막는 장치가 아니라 사람에게 묻는 장치입니다. 사람이 경고를 보고도 그 주소로 결제·송금하거나 화이트리스트에 넣으면, 그 뒤로는 아는 주소로 보아 경고하지 않습니다(화이트리스트 자동 학습에서만 계속 뺍니다). 받는 주소들에 같은 머리글자·끝 글자를 일부러 맞춰 쓰는 판매자는 새 주소마다 경고가 뜹니다. 결제·송금 내역이 근거인 부분은 5번과 같은 경계를 가집니다.

---

## 5. 직접 재현하기

저장소 루트에서 아래 명령 한 줄로 타입 검사, 린트(`clippy -D warnings`), 전체 자동 테스트 **436건**을 돌려 볼 수 있습니다.

```bash
npm run check
```

| 스위트 | 통과 | 비고 |
|---|---:|---|
| `packages/budu-shared` | 39 | + 1 `#[ignore]` (`write_web_vector` 정답 생성기) |
| `packages/budu-mcp` | 104 | + 1 `#[ignore]` (실 네트워크) |
| `src-tauri` | 272 | + 12 `#[ignore]` (실 devnet/RPC 통합 테스트) |
| `docs/test/verify.test.mjs` | 21 | Rust `vector.json` 교차 검증 포함 |
| **합계 (오프라인 CI)** | **436** | **0 failed** |
