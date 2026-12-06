// 지갑 생성·가져오기 검증, 라벨 정규화, 계정 전환 가드.

use super::*;

/// 계정 라벨 최대 글자 수(사람이 붙이는 이름 — 화면 한 줄).
pub(super) const LABEL_MAX_CHARS: usize = 24;
/// 새 지갑 생성·가져오기 비밀번호 최소 글자 수(SetupScreen.tsx 와 같은 하한 — 기존 지갑 잠금 해제에는 적용하지 않음).
pub(super) const MIN_PASSWORD_CHARS: usize = 8;

pub(super) fn validate_new_password(password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(tf!(
            "비밀번호는 {MIN_PASSWORD_CHARS}자 이상이어야 합니다",
            "Password must be at least {MIN_PASSWORD_CHARS} characters"
        ));
    }
    Ok(())
}

/// 새 지갑을 만들거나 가져올 때 이전 지갑에 남아 있던 자율 결제 한도·에이전트 등록부를 초기화한다.
/// 무인 지출 권한이 새 지갑에 그대로 승계되어 곧바로 서명·봉인되는 것을 막는다.
pub(super) fn reset_stale_autopay_authority() -> Result<(), String> {
    let mut s = crate::settings::read_settings();
    if s.limits.values().any(|l| l.auto_approve_usdc.trim() != "0") {
        for l in s.limits.values_mut() {
            l.auto_approve_usdc = "0".into();
        }
        crate::settings::save_settings(&s.normalize())?;
    }
    crate::agents::restore_registry(&std::collections::BTreeMap::new())?;
    Ok(())
}

/// 승인 대기 중인 AI 결제가 있으면 계정을 못 바꾼다. 요청은 그 순간의 계정으로
/// 각인돼 있어(MCP 가 `from` 을 적는다) 바꾼 뒤 승인하면 어차피 거절된다 — 거절될 전환을
/// 허용해 「승인 창엔 계정 1, 화면엔 계정 2」를 잠깐이라도 만들 이유가 없다. 먼저 처리(또는
/// 거부)하고 바꾸면 된다. 만료된 요청은 막지 않는다(live_request).
///
/// 예외 = **요청이 각인한 바로 그 계정으로 가는 전환**. 이 검사와 파일
/// 쓰기 사이에 MCP 가 요청을 만들 수 있다(프로세스가 달라 잠글 수 없다) — 그러면 요청은 옛
/// 계정으로 각인된 채 활성은 새 계정이라 승인마다 거절되고, 전환도 막혀 거부밖에 못 한다.
/// 각인 계정으로 돌아가는 건 그 어긋남을 **푸는** 전환이라 허용한다(그러면 승인이 된다).
/// 각인 없는 옛 요청의 계정은 0 이다(ipc::request_account_index).
pub(super) fn ensure_no_pending_payment(target: Option<u32>) -> Result<(), String> {
    if let Some(req) = crate::ipc::live_request() {
        if target != Some(crate::ipc::request_account_index(&req)) {
            return Err(ts!(
                "승인 대기 중인 결제가 있습니다. 먼저 처리한 뒤 계정을 바꾸십시오.",
                "A payment is waiting for approval. Handle it first, then switch accounts."
            )
            .into());
        }
    }
    Ok(())
}

/// 라벨을 다듬는다: 앞뒤 공백 제거, 제어 문자 제거, 최대 글자 수로 자른다 (순수 함수).
pub(super) fn clean_label(label: &str) -> String {
    label
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(LABEL_MAX_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// 복구 문구 정규화: 앞뒤·중간 공백과 줄바꿈을 단일 공백으로 모으고 영문 소문자로 바꾼다.
/// (붙여넣을 때 섞여 들어오는 줄바꿈·중복 공백·대문자를 흡수한다. BIP-39 영문 단어는 전부
/// 소문자 ASCII라 소문자화는 유효한 문구를 절대 깨지 않는다 — 비-ASCII 입력은 그대로 두되
/// 어차피 파생 검증에서 거부된다.)
///
/// 결과를 처음부터 `Zeroizing<String>` 버퍼에 직접 쌓는다 — split/join/to_lowercase 가 만드는
/// 중간 String 사본(니모닉 평문이 든)이 제로화 안 된 채 드랍되는 걸 피하기 위함. 용량을 입력
/// 길이로 잡아두면(정규화 결과는 항상 더 짧다) 재할당이 없어 이 버퍼가 유일한 힙 사본이 된다.
pub(super) fn normalize_mnemonic(phrase: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(phrase.len()));
    for word in phrase.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        for c in word.chars() {
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

/// 가져온 복구 문구를 검증·정규화해 암호화 지갑(backed_up=true)으로 만든다.
/// 순수 함수(디스크 미접근) — 명령은 파일 존재 검사·쓰기만 감싼다. 테스트가 직접 호출한다.
/// 사용자가 12단어를 직접 입력했다는 건 이미 시드를 보유했다는 뜻 → 백업 플로우가 불필요하다.
pub(super) fn build_imported_wallet(phrase: &str, password: &str) -> Result<EncryptedWallet, String> {
    let normalized = normalize_mnemonic(phrase);
    let count = normalized.split_whitespace().count();
    if !matches!(count, 12 | 15 | 18 | 21 | 24) {
        return Err(tf!(
            "복구 문구는 12·15·18·21·24단어 중 하나여야 합니다 (지금 {count}개)",
            "A recovery phrase has 12, 15, 18, 21, or 24 words (this one has {count})"
        ));
    }
    // BIP-39 체크섬·단어 검증 + 주소 파생. 잘못된 단어·순서·체크섬이면 여기서 거부된다.
    // (원시 파생 에러는 내부 정보라 노출하지 않고 사람 말 메시지로 바꾼다.)
    let address = derive_address(&normalized).map_err(|_| {
        ts!(
            "복구 문구가 올바르지 않습니다. 단어와 순서를 다시 확인해 주십시오.",
            "That recovery phrase isn't valid. Check the words and their order."
        )
        .to_string()
    })?;

    let mut w = encrypt_wallet(&normalized, &address, password)?;
    w.backed_up = true;
    Ok(w)
}

/// 가져온 지갑도 처음부터 설정 보호를 세운다(`create_wallet` 과 같은 순서 — 기록 먼저, 표시는 그다음).
pub(super) fn protect_imported(
    w: EncryptedWallet,
    phrase: &str,
    password: &str,
) -> EncryptedWallet {
    let normalized = normalize_mnemonic(phrase);
    if crate::seal_store::seal_now(&normalized).is_err() {
        return w;
    }
    match encrypt_protected(&normalized, &w.address, password) {
        Ok(mut nw) => {
            nw.backed_up = w.backed_up;
            nw
        }
        Err(_) => w,
    }
}

/// 기존 비밀번호를 확인한 뒤 새 비밀번호로 키스토어를 재암호화한다(순수 함수 — 디스크 미접근).
/// v4 설정 보호 표시(AAD), 백업 여부, 계정 목록, 활성 계정 인덱스를 그대로 보존한다.
pub(super) fn reencrypt_wallet(
    w: &EncryptedWallet,
    current_password: &str,
    new_password: &str,
) -> Result<EncryptedWallet, String> {
    validate_new_password(new_password)?;
    let (phrase, marked_v4) = decrypt_wallet_marked(w, current_password)?;
    let mut next = if marked_v4 {
        encrypt_protected(&phrase, &w.address, new_password)?
    } else {
        encrypt_wallet(&phrase, &w.address, new_password)?
    };
    next.backed_up = w.backed_up;
    next.accounts = w.accounts.clone();
    next.active = w.active;
    Ok(next)
}
