// 거래처 주소록 — 받는 주소에 별칭·회사(폴더)를 붙여 관리한다. 옛 «화이트리스트» 화면을 대신한다.
//
// 자동 승인 여부의 정본은 화이트리스트(`trusted.rs` — 설정 보호 서명 대상) 그대로다. 주소록의 «자동 승인» 은
// 그 목록에 넣고 빼는 일이고(`add_trusted_addr` · `remove_trusted_addr` — 잠겨 있으면 비밀번호부터), 이 파일
// (`contacts[-<체인>].json`)은 사람이 읽는 이름표만 담는다. 그래서 이 파일을 앱 밖에서 고쳐도 자율 결제가 통과하는
// 주소는 늘지 않고, 서명·비밀번호가 필요 없다(작업 별명 `job_names` 와 같은 결).
//
// 화면에 보이는 목록 = 이 파일의 항목 + 화이트리스트에만 있는 주소(별칭·회사 없음, 자동 승인 켜짐).
// 옛 화이트리스트와 «승인 시 자동 추가» 로 들어온 주소가 옮기는 절차 없이 그대로 보인다.
//
// 별칭·회사는 설정 화면에서만 쓴다 — 서명으로 보호되지 않는 글자라, 결제 승인 창의 판단 근거로 보이면 안 된다.
// 같은 이유로 화면은 자동 승인을 켤 때 주소 전체를 보여 주고 한 번 더 묻는다(별칭이 앱 밖에서 다른 주소로 옮겨졌을 수 있다).
//
// 승인 때 자동 추가(`trusted::record_trusted`)는 주소록에 있는 주소를 건드리지 않는다(`listed`) —
// 사람이 꺼 둔 스위치가 결제 한 번으로 조용히 다시 켜지지 않게.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::{tf, ts};
use crate::store::{budu_dir, read_to_string_limited, write_json};
use crate::trusted::{add_trusted_addr, check_chain, normalize_addr, read_trusted_for, remove_trusted_addr};

/// 별칭·회사 이름 최대 글자 수 — 작업 별명과 같은 감각(목록 한 줄에 들어가게).
const LABEL_MAX_CHARS: usize = 40;
/// 주소록 항목 수 상한 — 파일이 끝없이 커지지 않게.
const MAX_ENTRIES: usize = 500;
/// 읽을 파일 크기 상한 — 상한까지 채운 주소록(항목당 200바이트 안팎)의 몇 배.
const MAX_FILE_BYTES: u64 = 1 << 20;

/// 파일에 담는 한 줄 — 주소와 이름표뿐이다. 자동 승인 여부는 담지 않는다(정본은 화이트리스트).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Entry {
    addr: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    company: String,
}

/// 화면에 보내는 한 줄.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Contact {
    addr: String,
    name: String,
    company: String,
    /// 화이트리스트에 있다 = 자율 결제가 비밀번호 없이 통과할 수 있는 주소.
    auto: bool,
}

/// 목록과 **그 목록을 읽은 체인**을 한 응답으로 — 화면은 고칠 때 이 체인을 실어 보낸다(`trusted::check_chain`).
/// `error` = 주소록이나 화이트리스트 파일을 못 읽었다. 그래도 읽힌 쪽은 보여 준다 — 주소록 파일이 깨졌다고
/// 자동 승인을 끄는 길까지 막히면 안 된다.
#[derive(Serialize)]
pub(crate) struct ContactList {
    chain_id: u64,
    entries: Vec<Contact>,
    error: Option<String>,
}

fn book_path_for(chain_id: u64) -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(crate::policy::chain_file_name(chain_id, "contacts")))
}

/// 없으면 빈 주소록, **있는데 못 읽으면 Err** — 고치는 쪽이 깨진 파일을 한 줄짜리로 덮어 다른 거래처를 지우지 않게.
fn read_book_for(chain_id: u64) -> Result<Vec<Entry>, String> {
    let text = match read_to_string_limited(&book_path_for(chain_id)?, MAX_FILE_BYTES) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn read_error(e: String) -> String {
    tf!(
        "주소록 파일(contacts)을 읽지 못했습니다: {e}",
        "Couldn't read the address book file (contacts): {e}"
    )
}

/// 이름표 다듬기 — 앞뒤 공백과 눈에 안 보이는 문자(제어·폭 없는 문자·글 방향 서식)를 걷고 길이를 자른다.
fn clean(label: &str) -> String {
    label
        .chars()
        .filter(|c| !crate::policy::is_hidden_char(*c))
        .collect::<String>()
        .trim()
        .chars()
        .take(LABEL_MAX_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// 화면용 목록(순수 함수 — 테스트용 분리). 주소록 항목이 먼저(파일 순서), 화이트리스트에만 있는 주소가 뒤.
/// 손으로 고친 파일도 그대로 믿지 않는다: 주소는 공백을 걷고 같은 주소는 첫 항목만, 이름표는 다시 다듬는다.
fn merged(book: &[Entry], trusted: &[String]) -> Vec<Contact> {
    let mut out: Vec<Contact> = Vec::new();
    for e in book {
        let addr = normalize_addr(&e.addr);
        if addr.is_empty() || out.iter().any(|c| c.addr == addr) {
            continue;
        }
        out.push(Contact {
            auto: trusted.contains(&addr),
            addr,
            name: clean(&e.name),
            company: clean(&e.company),
        });
    }
    for t in trusted {
        if !out.iter().any(|c| &c.addr == t) {
            out.push(Contact {
                addr: t.clone(),
                name: String::new(),
                company: String::new(),
                auto: true,
            });
        }
    }
    out
}

fn position(book: &[Entry], addr: &str) -> Option<usize> {
    book.iter().position(|e| normalize_addr(&e.addr) == addr)
}

fn full() -> String {
    tf!(
        "주소록에는 {MAX_ENTRIES}개까지 넣을 수 있습니다",
        "The address book holds up to {MAX_ENTRIES} addresses"
    )
}

/// 항목을 넣거나 이름표를 고친다(순수 함수). 바뀌었으면 true, 새 항목인데 가득 찼으면 Err.
fn upsert(book: &mut Vec<Entry>, addr: &str, name: &str, company: &str) -> Result<bool, String> {
    let next = Entry {
        addr: addr.to_string(),
        name: clean(name),
        company: clean(company),
    };
    match position(book, addr) {
        Some(i) if book[i] == next => Ok(false),
        Some(i) => {
            book[i] = next;
            Ok(true)
        }
        None if book.len() >= MAX_ENTRIES => Err(full()),
        None => {
            book.push(next);
            Ok(true)
        }
    }
}

/// 이 주소가 주소록에 있나 — 있으면 자동 승인은 사람이 스위치로만 바꾼다(승인 때 자동 추가가 건너뛴다).
/// 주소록을 못 읽으면 true: 꺼 둔 주소인지 알 수 없으니 넣지 않는 쪽으로.
pub(crate) fn listed(chain_id: u64, addr: &str) -> bool {
    match read_book_for(chain_id) {
        Ok(book) => position(&book, &normalize_addr(addr)).is_some(),
        Err(_) => true,
    }
}

/// 주소록 파일의 읽기-수정-쓰기를 한 줄로 세운다(두 창이 동시에 고쳐도 한쪽이 다른 쪽을 되돌리지 않게).
/// 이 잠금을 쥔 채 화이트리스트를 고친다(순서는 늘 주소록 → 화이트리스트 — 반대로 잡는 곳이 없다).
static BOOK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn book_guard() -> std::sync::MutexGuard<'static, ()> {
    BOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// 설정 화면의 주소록. 받는 주소와 이름표 = 비밀 없음.
#[tauri::command]
pub(crate) fn get_contacts() -> ContactList {
    let chain_id = crate::chain::active_chain().chain_id;
    let (book, book_err) = match read_book_for(chain_id) {
        Ok(b) => (b, None),
        Err(e) => (Vec::new(), Some(read_error(e))),
    };
    let (trusted, trusted_err) = match read_trusted_for(chain_id) {
        Ok(t) => (t, None),
        Err(e) => (
            Vec::new(),
            Some(tf!(
                "화이트리스트 파일(trusted)을 읽지 못했습니다: {e}",
                "Couldn't read the whitelist file (trusted): {e}"
            )),
        ),
    };
    let error = match (book_err, trusted_err) {
        (Some(a), Some(b)) => Some(format!("{a} / {b}")),
        (a, b) => a.or(b),
    };
    ContactList {
        chain_id,
        entries: merged(&book, &trusted),
        error,
    }
}

/// 주소를 넣거나 이름표(별칭·회사)를 고친다. `auto` = 자동 승인을 함께 맞춘다(None 이면 그대로).
/// 순서: 주소록을 읽어 넣을 수 있는지 본다 → 자동 승인(화이트리스트 + 설정 보호 서명) → 주소록 쓰기.
/// 잠겨 있으면 둘째 걸음이 `SEAL_NEEDS_UNLOCK` 으로 돌아가고 아무것도 쓰지 않는다(화면이 잠금을 풀고 같은 일을 다시 한다).
#[tauri::command]
pub(crate) fn save_contact(
    addr: String,
    name: String,
    company: String,
    auto: Option<bool>,
    chain_id: Option<u64>,
) -> Result<(), String> {
    let chain = check_chain(chain_id)?;
    let a = normalize_addr(&addr);
    // 보내기·화이트리스트와 같은 규칙 — base58 32바이트 공개키.
    if crate::solana::parse_pubkey(&a).is_none() {
        return Err(ts!("솔라나 주소가 아닙니다", "That isn't a Solana address").to_string());
    }
    let _g = book_guard();
    let mut book = read_book_for(chain).map_err(read_error)?;
    let changed = upsert(&mut book, &a, &name, &company)?;
    match auto {
        Some(true) => add_trusted_addr(a, Some(chain))?,
        Some(false) => remove_trusted_addr(a, Some(chain))?,
        None => {}
    }
    if changed {
        write_json(book_path_for(chain)?, &book)?;
    }
    Ok(())
}

/// 자동 승인 스위치. 켜기 = 화이트리스트에 넣기, 끄기 = 빼기(이후 이 주소로의 자율 결제는 비밀번호 승인이 필요하다).
#[tauri::command]
pub(crate) fn set_contact_auto(addr: String, on: bool, chain_id: Option<u64>) -> Result<(), String> {
    let chain = check_chain(chain_id)?;
    let a = normalize_addr(&addr);
    let _g = book_guard();
    if on {
        return add_trusted_addr(a, Some(chain));
    }
    let was_on = read_trusted_for(chain).is_ok_and(|l| l.contains(&a));
    remove_trusted_addr(a.clone(), Some(chain))?;
    // 화이트리스트에만 있던 주소(옛 목록 · 승인 때 자동 추가)는 빼는 순간 목록에서 사라진다 — 주소록에 남겨 다시 켤 수 있게 한다.
    // 실제로 뺀 주소만 남긴다(목록에 없던 값으로 항목을 만들지 않는다). 남기지 못해도(파일 손상·가득 참) 끄기는 이미
    // 끝났다: 그 실패로 «꺼지지 않았다» 고 알리지 않는다.
    if was_on {
        if let Ok(mut book) = read_book_for(chain) {
            if position(&book, &a).is_none() && upsert(&mut book, &a, "", "").is_ok() {
                if let Ok(p) = book_path_for(chain) {
                    let _ = write_json(p, &book);
                }
            }
        }
    }
    Ok(())
}

/// 주소록에서 지운다 — 자동 승인도 함께 빠진다.
/// 화이트리스트부터 뺀다: 그게 실패하면(잠김·파일 손상) 항목도 그대로 둔다 — 목록에서는 사라졌는데 자율 결제는
/// 계속 통과하는 상태를 만들지 않는다.
#[tauri::command]
pub(crate) fn remove_contact(addr: String, chain_id: Option<u64>) -> Result<(), String> {
    let chain = check_chain(chain_id)?;
    let a = normalize_addr(&addr);
    let _g = book_guard();
    remove_trusted_addr(a.clone(), Some(chain))?;
    let mut book = read_book_for(chain).map_err(read_error)?;
    let before = book.len();
    book.retain(|e| normalize_addr(&e.addr) != a);
    if book.len() != before {
        write_json(book_path_for(chain)?, &book)?;
    }
    Ok(())
}

/// 회사(폴더) 이름을 바꾼다 — 그 회사에 묶인 주소를 모두 옮긴다. 이미 있는 이름으로 바꾸면 두 묶음이 합쳐지고,
/// 빈 이름이면 회사 지정이 풀린다. 이름표만 고치므로 자동 승인과 무관하다.
#[tauri::command]
pub(crate) fn rename_contact_company(from: String, to: String, chain_id: Option<u64>) -> Result<(), String> {
    let chain = check_chain(chain_id)?;
    let (from, to) = (clean(&from), clean(&to));
    if from.is_empty() || from == to {
        return Ok(());
    }
    let _g = book_guard();
    let mut book = read_book_for(chain).map_err(read_error)?;
    let mut changed = false;
    for e in book.iter_mut().filter(|e| clean(&e.company) == from) {
        e.company = to.clone();
        changed = true;
    }
    if changed {
        write_json(book_path_for(chain)?, &book)?;
    }
    Ok(())
}

/// 체인별 거래처 주소 → 표시 이름(`회사 · 별칭` 또는 `별칭`/`회사`) 맵. 정산서·ERP 전표 거래처 표기용.
pub(crate) fn vendor_names_for(chain_id: u64) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    let Ok(book) = read_book_for(chain_id) else {
        return map;
    };
    for e in book {
        let addr = normalize_addr(&e.addr);
        if addr.is_empty() {
            continue;
        }
        let name = clean(&e.name);
        let company = clean(&e.company);
        let label = match (company.is_empty(), name.is_empty()) {
            (false, false) => format!("{company} ({name})"),
            (false, true) => company,
            (true, false) => name,
            (true, true) => continue,
        };
        map.entry(addr).or_insert(label);
    }
    map
}

#[cfg(test)]
mod tests;
