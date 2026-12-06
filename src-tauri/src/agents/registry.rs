// 에이전트 등록부와 키 파일 — 등록·복원·공개키 읽기.

use super::*;

pub(super) fn reg_lock() -> std::sync::MutexGuard<'static, ()> {
    REG.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn registry() -> a::Registry {
    budu_dir().map(|d| a::read_registry(&d)).unwrap_or_default()
}

/// 이 AI의 에이전트 키를 준비한다 — 키 파일과 등록부가 맞으면 그대로, 아니면 새로 만든다. 돌려주는 값 = 공개키.
/// 등록(«연결»·«다시 등록»)이 부른다. 이미 있으면 바꾸지 않는다 — 다시 등록할 때마다 키가 바뀌면 위임장이 풀린다.
pub(crate) fn ensure_key(id: &str) -> Result<String, String> {
    if !a::agent_id_ok(id) {
        return Err(tf!("모르는 AI 이름입니다: {id}", "Unknown AI name: {id}"));
    }
    let dir = budu_dir()?;
    let path = a::key_path(&dir, id).expect("id 확인함");
    // 등록부가 바뀌는 경우(새 키·등록부 바로잡기)는 설정 보호를 거친다 — 잠긴 채면 잠금을 풀고 다시.
    // 판정에 쓰는 키는 키 파일의 것, 없으면 «새 키»(서명된 어떤 키와도 다르다).
    let existing = read_pubkey(&path, id);
    let change = if existing.is_some() && registry().key_of(id) == existing.as_deref() {
        None
    } else {
        let probe = existing.clone().unwrap_or_else(|| "(new)".into());
        Some(crate::seal_store::Change::begin(
            |v| {
                v.agents.insert(id.to_string(), probe);
            },
            None,
        )?)
    };
    let _g = reg_lock();
    let mut reg = read_registry_strict(&dir)?;
    // 키 파일이 멀쩡하면 그 키를 쓴다 — 등록부만 어긋났으면(쓰다 실패 등) 등록부를 바로잡는다. 새 키를 만들면 위임장이 풀린다.
    if let Some(pk) = read_pubkey(&path, id) {
        if reg.key_of(id) != Some(pk.as_str()) {
            reg.agents.retain(|e| e.id != id);
            reg.agents.push(a::RegEntry { id: id.into(), pubkey: pk.clone(), registered_at: now_secs() });
            write_json(a::registry_path(&dir), &reg)?;
            drop(_g);
            if let Some(c) = change {
                c.done_for_agent(id, &pk);
            }
        }
        return Ok(pk);
    }
    let mut seed = Zeroizing::new([0u8; 32]);
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, seed.as_mut());
    let sk = ed25519_dalek::SigningKey::from_bytes(&seed);
    let pubkey = bs58::encode(sk.verifying_key().to_bytes()).into_string();
    let secret = Zeroizing::new(bs58::encode(seed.as_ref()).into_string());
    {
        use zeroize::Zeroize as _;
        let mut kf = a::KeyFile { id: id.into(), secret: secret.to_string() };
        let json = Zeroizing::new(
            serde_json::to_string_pretty(&kf)
                .map_err(|e| tf!("직렬화 실패: {e}", "Couldn't serialize the data: {e}"))?,
        );
        kf.secret.zeroize();
        crate::store::write_atomic(&path, json.as_bytes())?;
    }
    reg.agents.retain(|e| e.id != id);
    reg.agents.push(a::RegEntry { id: id.into(), pubkey: pubkey.clone(), registered_at: now_secs() });
    write_json(a::registry_path(&dir), &reg)?;
    drop(_g);
    if let Some(c) = change {
        c.done_for_agent(id, &pubkey);
    }
    Ok(pubkey)
}

/// [되돌리기] — 등록부를 서명된 이름 → 키로 되돌린다(`seal_store::seal_revert`). 같은 키의 항목은 등록 시각을 지킨다.
/// 키 파일은 건드리지 않는다 — 키 파일과 등록부가 어긋난 AI 는 그 키로 서명한 요청이 «등록 안 된 키» 가 되어 사람에게 간다.
pub(crate) fn restore_registry(sealed: &std::collections::BTreeMap<String, String>) -> Result<(), String> {
    let _g = reg_lock();
    let dir = budu_dir()?;
    let cur = read_registry_strict(&dir).unwrap_or_default();
    let mut agents: Vec<a::RegEntry> = Vec::new();
    for (id, pk) in sealed {
        let at = cur
            .agents
            .iter()
            .find(|e| &e.id == id && &e.pubkey == pk)
            .map_or_else(now_secs, |e| e.registered_at);
        agents.push(a::RegEntry { id: id.clone(), pubkey: pk.clone(), registered_at: at });
    }
    let next = a::Registry { agents };
    if next == cur {
        return Ok(());
    }
    write_json(a::registry_path(&dir), &next)
}

const REGISTRY_MAX_BYTES: u64 = 256 * 1024;
const KEY_FILE_MAX_BYTES: u64 = 4 * 1024;

/// 등록부 — 없으면 빈 것, **있는데 못 읽으면 오류**. 깨진 등록부를 빈 것으로 읽고 한 AI만 적어 쓰면 다른 AI의 등록이 지워진다.
pub(super) fn read_registry_strict(dir: &std::path::Path) -> Result<a::Registry, String> {
    match crate::store::read_to_string_limited(&a::registry_path(dir), REGISTRY_MAX_BYTES) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| {
            tf!("에이전트 등록부(agents.json)가 깨져 있습니다 — 고치거나 지운 뒤 다시 등록하십시오: {e}", "The agent registry (agents.json) is damaged — fix or delete it, then register again: {e}")
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(a::Registry::default()),
        Err(e) => Err(tf!("에이전트 등록부를 읽지 못했습니다: {e}", "Couldn't read the agent registry: {e}")),
    }
}

fn read_pubkey(path: &std::path::Path, id: &str) -> Option<String> {
    use zeroize::Zeroize as _;
    let text = Zeroizing::new(crate::store::read_to_string_limited(path, KEY_FILE_MAX_BYTES).ok()?);
    let mut kf: a::KeyFile = serde_json::from_str(&text).ok()?;
    let decoded = bs58::decode(kf.secret.trim()).into_vec().ok();
    kf.secret.zeroize();
    let seed = Zeroizing::new(decoded?);
    let seed: [u8; 32] = seed.as_slice().try_into().ok()?;
    (kf.id == id).then(|| {
        bs58::encode(ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes()).into_string()
    })
}
