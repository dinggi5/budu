// 이 사이드카의 에이전트 키 — 요청과 조달 영수증에 서명한다(형식은 `budu-shared/agent_shared.rs`).
//
// 어느 AI 의 사이드카인지는 MCP 등록이 넣어 준 `BUDU_AGENT` 로 안다. 키는 부두가 등록할 때 만든
// `~/.budu/agents/<id>.key` 이고, **요청마다 다시 읽는다** — 사람이 «키 회수» 를 누르면 떠 있는 사이드카도 바로
// 키 없는 연결이 된다. 키가 없거나 못 읽으면 서명 없이 요청한다(GUI 가 «키 없는 연결» 로 사람에게 묻는다).
// 이 키는 돈을 못 옮긴다 — 결제 서명은 GUI 의 지갑 키만 한다.

use crate::agent_shared as a;
use crate::wallet::budu_dir;
use ed25519_dalek::{Signer as _, SigningKey};
use zeroize::Zeroizing;

/// 등록이 넣어 준 에이전트 이름. 없거나 목록 밖이면 None.
pub fn agent_id() -> Option<String> {
    std::env::var(a::AGENT_ENV).ok().map(|s| s.trim().to_string()).filter(|s| a::agent_id_ok(s))
}

fn load_key(id: &str) -> Option<SigningKey> {
    let path = a::key_path(&budu_dir().ok()?, id)?;
    let text = Zeroizing::new(std::fs::read_to_string(path).ok()?);
    let kf: a::KeyFile = serde_json::from_str(&text).ok()?;
    if kf.id != id {
        return None;
    }
    let seed = Zeroizing::new(bs58::decode(kf.secret.trim()).into_vec().ok()?);
    let seed: [u8; 32] = seed.as_slice().try_into().ok()?;
    Some(SigningKey::from_bytes(&seed))
}

/// 지금 이 사이드카의 (이름, 키). 둘 다 있어야 서명한다.
pub fn current() -> Option<(String, SigningKey)> {
    let id = agent_id()?;
    let key = load_key(&id)?;
    Some((id, key))
}

fn pubkey(k: &SigningKey) -> String {
    bs58::encode(k.verifying_key().to_bytes()).into_string()
}

/// 요청 서명. 키가 없으면 None(= 키 없는 요청).
pub fn sign_request(f: &a::ReqFields) -> Option<a::AgentSig> {
    let (id, k) = current()?;
    let msg = a::request_signing_bytes(f)?;
    Some(a::AgentSig {
        id,
        pubkey: pubkey(&k),
        sig: bs58::encode(k.sign(&msg).to_bytes()).into_string(),
    })
}

/// 문서 한 장(영수증)에 서명 — 요청 서명 때 쓴 공개키가 지금 키와 일치할 때만 서명한다(도중 키 교체 차단).
pub fn sign_note_for_pubkey(body: &str, expected_pubkey: &str) -> Option<a::SignedNote> {
    let (_, k) = current()?;
    let pk = pubkey(&k);
    if pk != expected_pubkey {
        return None;
    }
    let msg = a::offchain_message(body.as_bytes())?;
    Some(a::SignedNote {
        message: body.to_string(),
        signer: pk,
        sig: bs58::encode(k.sign(&msg).to_bytes()).into_string(),
    })
}

/// 문서 한 장(영수증)에 서명. 키가 없으면 None.
#[cfg(test)]
pub fn sign_note(body: &str) -> Option<a::SignedNote> {
    let (_, k) = current()?;
    let msg = a::offchain_message(body.as_bytes())?;
    Some(a::SignedNote {
        message: body.to_string(),
        signer: pubkey(&k),
        sig: bs58::encode(k.sign(&msg).to_bytes()).into_string(),
    })
}

/// 이 에이전트의 하트비트 — AI 연결 화면이 AI 마다 «지금 연결됨» 점을 찍는다. 이름이 없으면 안 쓴다.
pub fn write_alive(client: &str) {
    let Some(id) = agent_id() else { return };
    let Some(path) = budu_dir().ok().and_then(|d| a::alive_path(&d, &id)) else { return };
    let body = serde_json::json!({ "ts": crate::payment::now_secs(), "client": client, "keyed": load_key(&id).is_some() });
    let _ = crate::payment::write_atomic_pub(&path, body.to_string().as_bytes());
}

pub fn clear_alive() {
    let Some(id) = agent_id() else { return };
    if let Some(path) = budu_dir().ok().and_then(|d| a::alive_path(&d, &id)) {
        let _ = std::fs::remove_file(path);
    }
}
