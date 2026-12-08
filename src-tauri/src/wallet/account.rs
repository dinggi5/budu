// 계정 — 12단어에서 계정 키 파생, 활성 계정 고르기, 파일 주소와 맞는 서명자 만들기.

use super::*;

/// 니모닉 문구에서 계정 `index` 의 키쌍을 파생한다.
/// 경로는 솔라나 표준 m/44'/501'/{index}'/0' — 팬텀·솔플레어와 같은 순서라,
/// 이 12단어를 다른 지갑에 넣어도 같은 계정들이 같은 순서로 나온다(keys.rs 테스트가 팬텀 주소로 고정).
pub(crate) fn signer_for_account(phrase: &str, index: u32) -> Result<SolKeypair, String> {
    keys::keypair_for_account(phrase, index).map_err(|e| match e {
        KeyError::InvalidPhrase => ts!(
            "복구 문구가 올바르지 않아 키를 만들지 못했습니다",
            "Couldn't derive the key: the recovery phrase isn't valid"
        )
        .to_string(),
        KeyError::IndexTooLarge => ts!(
            "계정 번호가 너무 큽니다",
            "That account number is too large"
        )
        .to_string(),
    })
}

/// 니모닉 문구에서 계정 0 의 키쌍을 파생한다 (주소 파생·검증용).
pub(crate) fn signer_from_phrase(phrase: &str) -> Result<SolKeypair, String> {
    signer_for_account(phrase, 0)
}

/// 니모닉 문구에서 계정 0 의 솔라나 주소(base58)를 파생한다.
pub(super) fn derive_address(phrase: &str) -> Result<String, String> {
    Ok(signer_from_phrase(phrase)?.address())
}

tokio::task_local! {
    /// 한 작업(송금/서명/승인) 동안 고정된 계정 인덱스. chain.rs 의 PINNED_CHAIN 과
    /// 같은 처방 — 승인 도중 사용자가 계정을 바꿔도 **서명하는 키와 내역이 적히는 파일이
    /// 요청의 계정에 머문다**. 안 묶으면 「화면 계정 ≠ 돈 나가는 계정」이 된다.
    static PINNED_ACCOUNT: u32;
}

/// 작업 단위로 계정을 고정해 fut 를 실행한다. 이미 고정된 안쪽에서 다시 감싸면 안쪽 값이 이긴다 —
/// 호출자는 항상 `active_account_index()`(= 고정값 우선)를 넘기므로 실제로는 같은 값이다.
/// 안쪽 future 는 힙에 올린다 — 이유는 `chain::with_pinned_chain` 주석(층마다 4배 → 스택 넘침 크래시).
pub(crate) fn with_pinned_account<F: std::future::Future>(
    index: u32,
    fut: F,
) -> impl std::future::Future<Output = F::Output> {
    PINNED_ACCOUNT.scope(index, Box::pin(fut))
}

/// 지금 돈이 나가는 계정의 인덱스 — 작업이 고정했으면 그 값, 아니면 wallet.enc 의 활성 계정.
/// 파일을 못 읽으면 0(원래 계정) — 계정 0 은 어떤 wallet.enc 에도 있다.
pub(crate) fn active_account_index() -> u32 {
    if let Ok(i) = PINNED_ACCOUNT.try_with(|i| *i) {
        return i;
    }
    read_encrypted()
        .map(|w| w.active_account().index)
        .unwrap_or(0)
}

/// 활성 계정(고정값 우선)의 주소까지. 고정된 인덱스가 파일 목록에 없으면 오류 —
/// 요청이 가리키는 계정이 이 지갑에 없다는 뜻이라 조용히 다른 계정으로 갈 수 없다.
pub(crate) fn active_account() -> Result<Account, String> {
    let w = read_encrypted()?;
    let index = PINNED_ACCOUNT
        .try_with(|i| *i)
        .unwrap_or_else(|_| w.active_account().index);
    w.accounts()
        .into_iter()
        .find(|a| a.index == index)
        .ok_or_else(|| {
            ts!(
                "이 지갑에 없는 계정입니다",
                "That account doesn't exist in this wallet"
            )
            .to_string()
        })
}

/// **계정별로도** 분리하는 데이터 파일 이름 — 지금은 내역(history)만.
/// 체인 접미(chain_file)에 계정 접미를 덧붙인다: 계정 0 은 **기존 이름 그대로**(무손실),
/// 그 외는 `-a{n}`("history-a2.json", "history-8453-a2.json"). 한도 장부·신뢰 주소는 일부러
/// 계정 공용이다 — 계정을 하나 더 만드는 것으로 일일 한도가 두 배가 되면 가드레일이 아니다.
/// (이름 규칙은 budu-mcp 와 같은 함수 budu-shared/policy.rs — 어긋나면 GUI 가 적은 내역을 AI가 못 본다.)
pub(crate) fn account_file(stem: &str) -> String {
    account_file_name(&chain_file(stem), active_account_index())
}

/// 비번으로 저장된 키를 복호화해 **활성 계정**(작업이 고정했으면 그 계정)의 서명자를 만든다
/// (송금·서명 공용). 비번이 틀리면 복호화 단계에서 거부된다. 성공 시 옛 KDF 파일은 v3로 업그레이드.
#[cfg(test)]
pub(crate) fn unlock_signer(password: &str) -> Result<SolKeypair, String> {
    unlock_signer_keep(password).map(|(s, _)| s)
}

/// `unlock_signer` + 복호화한 12단어를 돌려준다 — 사람이 승인 창에서 작업 예산을 열면 그 키를 작업이 끝날 때까지
/// **메모리에만** 든다(`job/mod.rs`). 비번을 두 번 풀지 않으려고 같은 복호화에서 꺼낸다.
pub(crate) fn unlock_signer_keep(password: &str) -> Result<(SolKeypair, Zeroizing<String>), String> {
    let w = read_encrypted()?;
    let (phrase, marked) = decrypt_wallet_marked(&w, password)?;
    if marked {
        crate::seal_store::note_protected(&phrase);
    }
    maybe_upgrade_kdf(&w, &phrase, password, marked, marked);
    let signer = signer_matching_file(&w, &phrase)?;
    Ok((signer, phrase))
}

/// 활성 계정(고정값 우선)의 서명자 — **파일에 적힌 그 계정의 주소와 파생 주소가 같을 때만**.
/// 받기 QR·잔액·MCP 상태·요청의 `from` 각인은 전부 파일의 평문 주소를 쓰고, 서명 키는 니모닉에서 다시 파생한다.
/// 둘이 갈리면(EVM 시절 파일·다른 빌드가 쓴 파일·평문 칸 변조) 사용자는 A 로 입금하는데 서명은 B 키로 나간다 → 닫는다.
fn signer_matching_file(w: &EncryptedWallet, phrase: &str) -> Result<SolKeypair, String> {
    let index = PINNED_ACCOUNT
        .try_with(|i| *i)
        .unwrap_or_else(|_| w.active_account().index);
    let signer = signer_for_account(phrase, index)?;
    let listed = w.accounts().into_iter().find(|a| a.index == index);
    match listed {
        Some(a) if a.address.trim() == signer.address() => Ok(signer),
        _ => Err(ts!(
            "지갑 파일의 주소와 키가 맞지 않습니다. 아무것도 서명하지 않았습니다.",
            "The wallet file's address doesn't match its key. Nothing was signed."
        )
        .into()),
    }
}

/// 세션(메모리의 니모닉)용 — 지갑 파일을 읽어 `signer_matching_file` 과 같은 대조를 한다.
pub(crate) fn session_signer_for(phrase: &str) -> Result<SolKeypair, String> {
    signer_matching_file(&read_encrypted()?, phrase)
}
