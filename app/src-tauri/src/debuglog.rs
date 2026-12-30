//! 문제 신고용 진단 기록. 설정에서 켰을 때만 자료 폴더의 SnapTranslate-log.txt 에 쓴다.
//! 시각·걸린 시간·크기·오류 내용만 적고, 인식한 글·번역문·화면 그림·API 키는 적지 않는다.
//! 꺼져 있으면 파일을 만들지도 열지도 않는다(프로그램이 죽는 오류만 예외로 남긴다).

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::config::AppConfig;

pub const FILE_NAME: &str = "SnapTranslate-log.txt";

// 기록 파일이 이 크기를 넘으면 뒤쪽(최근)만 남긴다
const MAX_BYTES: u64 = 1024 * 1024;
const KEEP_BYTES: usize = 300 * 1024;

static ENABLED: AtomicBool = AtomicBool::new(false);
static GATE: Mutex<()> = Mutex::new(());

pub fn file_path() -> PathBuf {
    crate::config::data_dir().join(FILE_NAME)
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// 기록을 켜거나 끈다. 켤 때는 환경 정보(버전·OS·화면·설정 요약)를 먼저 적는다
pub fn set_enabled(on: bool, config: Option<&AppConfig>) {
    if ENABLED.swap(on, Ordering::Relaxed) == on || !on {
        return;
    }
    trim();
    append(&header(config));
}

fn now() -> String {
    chrono::Local::now().format("%H:%M:%S%.3f").to_string()
}

pub fn write(message: &str) {
    if !enabled() {
        return;
    }
    append(&format!("{} {}\r\n", now(), message));
}

/// 실패를 내용과 함께 적는다(기록이 켜져 있을 때만)
pub fn error(place: &str, err: &dyn std::fmt::Display) {
    if !enabled() {
        return;
    }
    append(&format!("{} [오류] {}: {}\r\n", now(), place, mask(&err.to_string())));
}

/// 처리하지 못한 오류(프로그램이 죽는 경우)는 기록이 꺼져 있어도 남긴다
pub fn crash(place: &str, message: &str) {
    let head = if enabled() {
        String::new()
    } else {
        format!(
            "=== {} SnapTranslate {} (진단 기록 꺼짐, 오류만 기록) ===\r\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            crate::app_info::VERSION
        )
    };
    append(&format!("{}{} [처리 못 한 오류] {}: {}\r\n", head, now(), place, mask(message)));
}

/// 기록 파일 내용(없으면 빈 글). 읽지 못하면(다른 프로그램이 잠금 등) 오류
pub fn read_all() -> Result<String, String> {
    let _guard = GATE.lock().unwrap_or_else(|e| e.into_inner());
    scrub_file_locked()
}

/// 기록 파일 안의 API 키 모양 글을 가린다(1.x 나 마스킹 전 판이 남긴 기록을 보이거나 첨부하기 전에).
/// 가릴 것이 있었으면 파일을 가린 내용으로 바꾼다(본인만 읽는 파일로)
pub fn scrub_file() -> Result<(), String> {
    let _guard = GATE.lock().unwrap_or_else(|e| e.into_inner());
    scrub_file_locked().map(|_| ())
}

fn scrub_file_locked() -> Result<String, String> {
    let path = file_path();
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(format!("기록 파일을 읽지 못했습니다: {e}")),
    };
    let text = String::from_utf8_lossy(&bytes);
    let scrubbed = scrub_keys(&text);
    if scrubbed != text {
        crate::config::write_atomic(&path, scrubbed.as_bytes()).map_err(|e| format!("기록 파일의 키를 가리지 못했습니다: {e}"))?;
    }
    Ok(scrubbed)
}

pub fn exists() -> bool {
    file_path().exists()
}

/// 기록 파일을 지운다. 켜져 있으면 환경 정보부터 다시 적는다. 지우지 못하면(잠금 등) 오류
pub fn clear(config: Option<&AppConfig>) -> Result<(), String> {
    {
        let _guard = GATE.lock().unwrap_or_else(|e| e.into_inner());
        match std::fs::remove_file(file_path()) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("기록 파일을 지우지 못했습니다: {e}")),
        }
    }
    if enabled() {
        append(&header(config));
    }
    Ok(())
}

fn append(text: &str) {
    // 어느 경로(write·error·crash·header)로 들어와도 API 키 모양 문자열은 파일에 남기지 않는다
    let text = scrub_keys(text);
    let _guard = GATE.lock().unwrap_or_else(|e| e.into_inner());
    // 기록 실패가 프로그램 동작을 막으면 안 된다
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(file_path()) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// 파일이 너무 커졌으면 최근 부분만 남긴다
fn trim() {
    let _guard = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let path = file_path();
    let Ok(meta) = std::fs::metadata(&path) else { return };
    if meta.len() <= MAX_BYTES {
        return;
    }
    let Ok(all) = std::fs::read(&path) else { return };
    let mut start = all.len().saturating_sub(KEEP_BYTES);
    // 줄 중간에서 시작하지 않게 다음 줄 처음으로 옮긴다
    while start < all.len() && all[start] != b'\n' {
        start += 1;
    }
    start = (start + 1).min(all.len());
    let mut text = "(앞부분은 파일이 커져서 지움)\r\n".to_string();
    text.push_str(&String::from_utf8_lossy(&all[start..]));
    let _ = std::fs::write(&path, text);
}

/// 신고받은 사람이 환경을 알 수 있게 적는 머리말. 개인 정보(계정 이름·경로·API 키)는 넣지 않는다
fn header(config: Option<&AppConfig>) -> String {
    let mut s = format!(
        "=== {} SnapTranslate {} 진단 기록 시작 ===\r\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        crate::app_info::VERSION
    );
    s.push_str(&format!("OS: {} {}\r\n", std::env::consts::OS, std::env::consts::ARCH));
    if let Ok(monitors) = xcap::Monitor::all() {
        let list: Vec<String> = monitors
            .iter()
            .map(|m| {
                format!(
                    "{}x{}@({},{}){}",
                    m.width().unwrap_or(0),
                    m.height().unwrap_or(0),
                    m.x().unwrap_or(0),
                    m.y().unwrap_or(0),
                    if m.is_primary().unwrap_or(false) { " 주" } else { "" }
                )
            })
            .collect();
        s.push_str(&format!("화면: {}\r\n", list.join(", ")));
    }
    s.push_str(&format!("읽을 수 있는 언어(시스템): {}\r\n", crate::ocr::system_language_names().join(", ")));
    if let Some(c) = config {
        let order: Vec<&str> = c.translate_order.iter().map(|e| if e.is_empty() { "-" } else { e.as_str() }).collect();
        s.push_str(&format!(
            "설정: 단축키={} 원문={} 번역={}/{} 번역기={} Gemini키={} 모델={}\r\n",
            c.hotkey,
            c.source_lang,
            c.target_lang,
            c.alt_target_lang,
            order.join(">"),
            if c.gemini_api_key.is_empty() { "없음" } else { "있음" },
            c.gemini_model
        ));
        s.push_str(&format!(
            "설정: 인식={}/{} 언어={} 포커스유지={} 창재사용={} 자동닫힘={}초 위치={} 불투명도={} 크기={}x{}+{} 기록저장={} 용어={}개\r\n",
            c.ocr_engine,
            c.ocr_mode,
            c.ocr_languages.join(","),
            c.keep_focus_on_app,
            c.reuse_window,
            c.auto_close_seconds,
            c.position_mode,
            c.opacity,
            c.window_width,
            c.original_height,
            c.translated_height,
            c.save_history,
            c.glossary.len()
        ));
    }
    s
}

/// 오류 글에 섞인 계정 이름(경로)을 가린다
fn mask(text: &str) -> String {
    let text = scrub_keys(text);
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    if user.chars().count() > 1 {
        return mask_word(&text, &user);
    }
    text
}

/// Google API 키 모양(AIza + 35자)을 "<API 키>"로 가린다(서버가 오류 글에 키를 되돌려 줘도 기록·화면에 남지 않게)
pub fn scrub_keys(text: &str) -> String {
    const PREFIX: &str = "AIza";
    const REST: usize = 35;
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(PREFIX) {
        let after = &rest[at + PREFIX.len()..];
        let tail = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-').count();
        out.push_str(&rest[..at]);
        if tail >= REST {
            out.push_str("<API 키>");
            rest = &after[tail..];
        } else {
            out.push_str(PREFIX);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// text 안의 word 를 대소문자를 무시하고 "<사용자>"로 바꾼다.
/// 소문자로 바꾸면 길이가 달라지는 글자(İ 등)가 있으므로, 원문 글자 단위로 비교해 원문 위치로 자른다
fn mask_word(text: &str, word: &str) -> String {
    let needle: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        // i 에서 시작해 원문 글자를 소문자로 펼친 것이 needle 과 정확히 맞으면 그 글자들을 가린다
        let mut matched = 0;
        let mut end = i;
        while end < chars.len() && matched < needle.len() {
            let lower: Vec<char> = chars[end].to_lowercase().collect();
            if matched + lower.len() > needle.len() || needle[matched..matched + lower.len()] != lower[..] {
                break;
            }
            matched += lower.len();
            end += 1;
        }
        if matched == needle.len() && end > i {
            out.push_str("<사용자>");
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{mask_word, scrub_keys};

    #[test]
    fn scrubs_api_keys() {
        let key = format!("AIza{}", "x".repeat(35));
        assert_eq!(scrub_keys(&format!("bad key {key}.")), "bad key <API 키>.");
        assert_eq!(scrub_keys("AIza short"), "AIza short");
    }

    #[test]
    fn masks_ignoring_case() {
        assert_eq!(mask_word(r"C:\Users\Kim\a.txt", "kim"), r"C:\Users\<사용자>\a.txt");
        assert_eq!(mask_word("KIM kim", "Kim"), "<사용자> <사용자>");
        assert_eq!(mask_word("nothing", "kim"), "nothing");
    }

    /// 소문자로 바꾸면 길이가 달라지는 글자가 앞에 있어도 패닉 없이 원문 위치로 가린다
    #[test]
    fn length_changing_lowercase() {
        assert_eq!(mask_word("İab", "ab"), "İ<사용자>");
        assert_eq!(mask_word("İİab", "ab"), "İİ<사용자>");
    }
}
