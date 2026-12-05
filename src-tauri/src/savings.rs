// 절약 기록 읽기 — 사이드카(budu-mcp/src/saving.rs)가 캐시로 답할 때마다 `savings[-체인].jsonl` 에 한 줄 남긴다.
// 화면은 «오늘 중복 n건 · x 절약» 만 보인다. 돈이 안 나간 기록이라 한도·예산·정산과 상관없다(표시용).
// 형식·파일 이름·읽기 규칙은 budu-shared/policy.rs(`SavingEntry` · `savings_file_name` · `read_savings_since`)가 정본이다.

use crate::chain::active_chain;
use crate::policy::{read_savings_since, savings_file_name, SavingEntry};
use crate::store::budu_dir;

/// `since`(유닉스 초 — 화면이 고른 «오늘» 의 시작) 이후 캐시가 아낀 결제들. 파일이 없거나 못 읽으면 빈 목록.
#[tauri::command]
pub(crate) fn get_savings(since: u64) -> Vec<SavingEntry> {
    let Ok(dir) = budu_dir() else { return Vec::new() };
    let path = dir.join(savings_file_name(active_chain().chain_id));
    std::fs::read_to_string(path)
        .map(|t| read_savings_since(&t, since))
        .unwrap_or_default()
}
