//! 번역 기록. 자료 폴더의 history.json 에 최근 것부터 MAX_ENTRIES 건까지 둔다(1.x 와 같은 파일·형식).
//! 설정의 "번역 기록 저장"이 꺼져 있으면 부르는 쪽에서 add 를 하지 않는다.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::debuglog;

pub const MAX_ENTRIES: usize = 200;

/// 번역 한 건의 기록. 시각은 1.x 가 쓴 ISO 8601 글 그대로 둔다
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HistoryEntry {
    pub time: String,
    pub original: String,
    pub translated: String,
    pub source_lang: String,
    pub target_lang: String,
    #[serde(default)]
    pub engine: String,
}

/// 최근 것이 앞. 처음 쓸 때 파일에서 읽는다
static ITEMS: Mutex<Option<Vec<HistoryEntry>>> = Mutex::new(None);

pub fn file_path() -> std::path::PathBuf {
    crate::config::data_dir().join("history.json")
}

/// 기록 파일을 읽지 못했거나, 읽지 못한 파일을 따로 남기지 못했을 때 true(그 파일을 덮어쓰거나 지우지 않는다)
static SAVE_BLOCKED: AtomicBool = AtomicBool::new(false);

fn load(slot: &mut Option<Vec<HistoryEntry>>) -> &mut Vec<HistoryEntry> {
    slot.get_or_insert_with(|| {
        let path = file_path();
        match std::fs::read(&path) {
            // 1.x 와 같이 UTF-8 과 BOM 이 붙은 UTF-16 을 읽는다
            Ok(bytes) => match crate::config::decode_text(&bytes).and_then(|t| {
                serde_json::from_str::<Vec<HistoryEntry>>(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
            }) {
                Ok(items) => items,
                Err(e) => {
                    // 깨진 파일은 따로 남긴 뒤 빈 기록으로 시작한다. 남기지 못했으면 이번 실행 동안 덮어쓰지 않는다
                    debuglog::error("번역 기록 읽기", &e);
                    // 복사하면 일반 권한 파일이 생기므로, 읽은 내용을 본인만 읽는 임시 파일을 거쳐 쓴다
                    if crate::config::write_atomic(&path.with_extension("json.bad"), &bytes).is_err() {
                        SAVE_BLOCKED.store(true, Ordering::SeqCst);
                    }
                    vec![]
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => {
                // 잠시 읽지 못한 것일 수 있으므로 원래 기록을 덮어쓰지 않는다
                debuglog::error("번역 기록 읽기", &e);
                SAVE_BLOCKED.store(true, Ordering::SeqCst);
                vec![]
            }
        }
    })
}

fn blocked() -> Result<(), String> {
    if SAVE_BLOCKED.load(Ordering::SeqCst) {
        return Err("시작한 뒤 history.json 을 읽지 못해, 원래 기록을 지키려고 바꾸지 않았습니다. 프로그램을 다시 시작하세요.".into());
    }
    Ok(())
}

/// 기록 목록. 기록 파일을 읽지 못한 상태면 빈 목록 대신 오류를 돌려준다(기록 창이 "기록 없음"으로 보이지 않게)
pub fn items() -> Result<Vec<HistoryEntry>, String> {
    let mut slot = ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    let items = load(&mut slot).clone();
    blocked()?;
    Ok(items)
}

pub fn now_text() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

pub fn add(entry: HistoryEntry) {
    let mut slot = ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    let items = load(&mut slot);
    // "다시 번역"처럼 같은 원문·같은 언어를 연달아 번역하면 앞의 것을 바꿔 넣는다
    if items.first().is_some_and(|f| f.original == entry.original && f.target_lang == entry.target_lang) {
        items.remove(0);
    }
    items.insert(0, entry);
    items.truncate(MAX_ENTRIES);
    // 저장하지 못해도 번역은 계속되어야 한다
    if let Err(e) = save(items) {
        debuglog::error("번역 기록 저장", &e);
    }
}

/// 기록 하나를 지운다. 파일에 저장하지 못하면 지우지 않고 오류를 돌려준다(다시 켜면 되살아나지 않게)
pub fn remove(entry: &HistoryEntry) -> Result<bool, String> {
    let mut slot = ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    let items = load(&mut slot);
    let Some(index) = items.iter().position(|e| e == entry) else { return Ok(false) };
    blocked()?;
    let mut next = items.clone();
    next.remove(index);
    save(&next).map_err(|e| format!("번역 기록을 저장하지 못했습니다: {e}"))?;
    *items = next;
    Ok(true)
}

/// 기록을 모두 지운다. 파일을 지우지 못하면 그대로 두고 오류를 돌려준다
pub fn clear() -> Result<(), String> {
    let mut slot = ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    let items = load(&mut slot);
    blocked()?;
    if let Err(e) = std::fs::remove_file(file_path()) {
        if e.kind() != std::io::ErrorKind::NotFound {
            debuglog::error("번역 기록 지우기", &e);
            return Err(format!("번역 기록 파일을 지우지 못했습니다: {e}"));
        }
    }
    items.clear();
    Ok(())
}

fn save(items: &[HistoryEntry]) -> Result<(), String> {
    blocked()?;
    let text = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    // 다 쓴 뒤 바꿔 넣는다(쓰다 실패해도 원래 기록이 깨지지 않게)
    crate::config::write_atomic(&file_path(), text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::HistoryEntry;

    #[test]
    fn reads_v1_entries() {
        let text = r#"[{"Time":"2026-11-30T10:00:00.1234567+09:00","Original":"a","Translated":"가","SourceLang":"en","TargetLang":"ko","Engine":"google"}]"#;
        let items: Vec<HistoryEntry> = serde_json::from_str(text).unwrap();
        assert_eq!(items[0].translated, "가");
        assert_eq!(items[0].time, "2026-11-30T10:00:00.1234567+09:00");
    }
}
