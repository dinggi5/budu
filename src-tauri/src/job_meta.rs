// 프로젝트 무역 참조 정보 — 선박명 · 항차(Voyage) · B/L 번호 · 프로젝트 코드.
//
// `job_names.rs` 와 같은 원칙: AI가 붙이는 작업 이름표(`job`)는 예산 판정(job.rs) 열쇠라 변경하지 않고,
// 체인별 보조 파일(`~/.budu/job_meta.<체인>.json`)에 선택 입력 무역 참조 정보만 따로 저장한다.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::chain::chain_file;
use crate::i18n::ts;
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

fn meta_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(chain_file("job_meta")))
}

fn read_checked() -> Result<BTreeMap<String, JobTradeMeta>, String> {
    let path = meta_path()?;
    let text = match fs::read_to_string(&path) {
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

pub(crate) fn read_all_meta() -> BTreeMap<String, JobTradeMeta> {
    read_checked().unwrap_or_default()
}

#[tauri::command]
pub(crate) fn get_job_meta() -> BTreeMap<String, JobTradeMeta> {
    read_all_meta()
}

#[tauri::command]
pub(crate) fn set_job_meta(
    job: String,
    vessel: String,
    voyage: String,
    bl_no: String,
    project_code: String,
) -> Result<BTreeMap<String, JobTradeMeta>, String> {
    let _g = META_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut map = read_checked()?;
    apply(&mut map, &job, &vessel, &voyage, &bl_no, &project_code)
        .map_err(|_| String::from(ts!("프로젝트 이름표가 비어 있습니다", "The project label is empty")))?;
    write_json(meta_path()?, &map)?;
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
    fn meta_roundtrip_and_refuses_corrupt_file() {
        let _d = crate::store::test_dir::use_temp("job-meta");
        assert!(get_job_meta().is_empty());
        let saved = set_job_meta(
            "부산 입항".into(),
            "HMM 오슬로호".into(),
            "009W".into(),
            "BL-9988".into(),
            "PRJ-101".into(),
        )
        .unwrap();
        assert_eq!(saved["부산 입항"].bl_no, "BL-9988");
        assert_eq!(get_job_meta()["부산 입항"].vessel, "HMM 오슬로호");

        fs::write(meta_path().unwrap(), "{corrupt").unwrap();
        assert!(set_job_meta("other".into(), "x".into(), "".into(), "".into(), "".into()).is_err());
        assert_eq!(fs::read_to_string(meta_path().unwrap()).unwrap(), "{corrupt");
    }
}
