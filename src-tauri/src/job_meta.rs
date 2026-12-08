// 프로젝트 무역 참조 정보 — 선박명 · 항차(Voyage) · B/L 번호 · 프로젝트 코드.
//
// `job_names.rs` 와 같은 원칙: AI가 붙이는 작업 이름표(`job`)는 예산 판정(job/mod.rs) 열쇠라 변경하지 않고,
// 체인별 보조 파일(`~/.budu/job_meta.<체인>.json`)에 선택 입력 무역 참조 정보만 따로 저장한다.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::{tf, ts};
use crate::store::{budu_dir, write_json};

const VESSEL_MAX: usize = 60;
const VOYAGE_MAX: usize = 32;
const BL_MAX: usize = 48;
const CODE_MAX: usize = 48;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct JobTradeMeta {
    #[serde(default)]
    pub(crate) vessel: String,
    #[serde(default)]
    pub(crate) voyage: String,
    #[serde(default)]
    pub(crate) bl_no: String,
    #[serde(default)]
    pub(crate) project_code: String,
}

impl JobTradeMeta {
    pub(crate) fn is_empty(&self) -> bool {
        self.vessel.is_empty()
            && self.voyage.is_empty()
            && self.bl_no.is_empty()
            && self.project_code.is_empty()
    }
}

fn resolve_chain_id(chain_id: Option<u64>) -> Result<u64, String> {
    let cid = chain_id.unwrap_or_else(|| crate::chain::active_chain().chain_id);
    if !crate::policy::SUPPORTED_CHAIN_IDS.contains(&cid) {
        return Err(tf!("지원하지 않는 체인 ID 입니다: {cid}", "Unsupported chain ID: {cid}"));
    }
    Ok(cid)
}

fn meta_path_for(chain_id: u64) -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(crate::policy::chain_file_name(chain_id, "job_meta")))
}

fn read_checked_at(path: &Path) -> Result<BTreeMap<String, JobTradeMeta>, String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(e.to_string()),
    };
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn clean(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && !crate::policy::is_hidden_char(*c))
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn apply(
    map: &mut BTreeMap<String, JobTradeMeta>,
    job: &str,
    vessel: &str,
    voyage: &str,
    bl_no: &str,
    project_code: &str,
) -> Result<(), &'static str> {
    let key = job.trim();
    if key.is_empty() {
        return Err("empty job");
    }
    let next = JobTradeMeta {
        vessel: clean(vessel, VESSEL_MAX),
        voyage: clean(voyage, VOYAGE_MAX),
        bl_no: clean(bl_no, BL_MAX),
        project_code: clean(project_code, CODE_MAX),
    };
    if next.is_empty() {
        map.remove(key);
    } else {
        map.insert(key.to_string(), next);
    }
    Ok(())
}

static META_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 지정 체인의 무역 참조 메타데이터를 읽는다. 파일이 없으면 빈 맵, 파싱·권한 오류면 `Err`.
pub(crate) fn read_all_meta_for(chain_id: u64) -> Result<BTreeMap<String, JobTradeMeta>, String> {
    let cid = resolve_chain_id(Some(chain_id))?;
    let path = meta_path_for(cid)?;
    read_checked_at(&path).map_err(|e| {
        tf!(
            "무역 참조 메타데이터 파일(job_meta)을 읽지 못했습니다: {e}",
            "Couldn't read trade metadata file (job_meta): {e}"
        )
    })
}

#[tauri::command]
pub(crate) fn get_job_meta(chain_id: Option<u64>) -> Result<BTreeMap<String, JobTradeMeta>, String> {
    let cid = resolve_chain_id(chain_id)?;
    read_all_meta_for(cid)
}

#[tauri::command]
pub(crate) fn set_job_meta(
    job: String,
    vessel: String,
    voyage: String,
    bl_no: String,
    project_code: String,
    chain_id: Option<u64>,
) -> Result<BTreeMap<String, JobTradeMeta>, String> {
    let cid = resolve_chain_id(chain_id)?;
    let _g = META_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = meta_path_for(cid)?;
    let mut map = read_checked_at(&path)?;
    apply(&mut map, &job, &vessel, &voyage, &bl_no, &project_code)
        .map_err(|_| String::from(ts!("프로젝트 이름표가 비어 있습니다", "The project label is empty")))?;
    write_json(path, &map)?;
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_cleans_saves_and_clears_when_empty() {
        let mut m = BTreeMap::new();
        apply(&mut m, " 입항-01 ", "  HMM 가온호\n ", " 014E ", " HDMU2026001 ", " PUS-041 ").unwrap();
        let v = &m["입항-01"];
        assert_eq!(v.vessel, "HMM 가온호");
        assert_eq!(v.voyage, "014E");
        assert_eq!(v.bl_no, "HDMU2026001");
        assert_eq!(v.project_code, "PUS-041");

        apply(&mut m, "입항-01", " ", "", "", "").unwrap();
        assert!(m.is_empty());
        assert!(apply(&mut m, "  ", "v", "", "", "").is_err());
    }

    #[test]
    fn meta_roundtrip_chain_isolation_and_refuses_corrupt_file() {
        let _d = crate::store::test_dir::use_temp("job-meta");
        let dev = crate::policy::SOLANA_DEVNET_ID;
        let main = crate::policy::SOLANA_MAINNET_ID;
        assert!(get_job_meta(Some(dev)).unwrap().is_empty());
        let saved = set_job_meta(
            "부산 입항".into(),
            "HMM 오슬로호".into(),
            "009W".into(),
            "BL-9988".into(),
            "PRJ-101".into(),
            Some(dev),
        )
        .unwrap();
        assert_eq!(saved["부산 입항"].bl_no, "BL-9988");
        assert_eq!(get_job_meta(Some(dev)).unwrap()["부산 입항"].vessel, "HMM 오슬로호");
        assert!(get_job_meta(Some(main)).unwrap().is_empty());

        fs::write(meta_path_for(dev).unwrap(), "{corrupt").unwrap();
        assert!(get_job_meta(Some(dev)).is_err());
        assert!(read_all_meta_for(dev).is_err());
        assert!(set_job_meta("other".into(), "x".into(), "".into(), "".into(), "".into(), Some(dev)).is_err());
        assert_eq!(fs::read_to_string(meta_path_for(dev).unwrap()).unwrap(), "{corrupt");
    }
}
