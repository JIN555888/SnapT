//! 설정(config.json). 1.x(.NET 판)와 같은 이름·형식을 써서 업데이트 뒤에도 설정이 그대로 이어진다.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::{ocr, translate};

/// 결과 창 가로와 원문·번역 칸 세로의 최소 크기(100% 배율 기준 픽셀)
pub const MIN_WIDTH: i32 = 120;
pub const MIN_PANE_HEIGHT: i32 = 20;

/// 기본 글꼴(운영체제에 들어 있는 한글 글꼴). 화면 쪽 defaults.ts 와 같은 값이어야 한다
const DEFAULT_FONT: &str = if cfg!(windows) {
    "맑은 고딕"
} else if cfg!(target_os = "macos") {
    "Apple SD Gothic Neo"
} else {
    "Noto Sans CJK KR"
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppConfig {
    /// 캡처 단축키. 예: Ctrl+Alt+T, Win+Shift+Z, Ctrl+F9
    pub hotkey: String,
    /// 같은 영역 다시 번역 단축키(빈 글이면 사용 안 함)
    pub repeat_hotkey: String,
    /// 복사한 글 번역 단축키(빈 글이면 사용 안 함)
    pub clipboard_hotkey: String,
    /// 지난번 고른 영역 "x,y,w,h"(화면 좌표. Windows·Linux 는 물리 픽셀, macOS 는 포인트)
    pub last_region: String,
    pub target_lang: String,
    /// 원문이 번역 언어와 같을 때 대신 쓸 번역 언어
    pub alt_target_lang: String,
    /// 번역기 우선순위(google, mymemory, gemini, 빈 글 = 사용 안 함)
    pub translate_order: Vec<String>,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub save_history: bool,
    /// 용어집. 한 줄에 "원문=번역"
    pub glossary: Vec<String>,
    pub copy_translation: bool,
    pub reuse_window: bool,
    pub keep_focus_on_app: bool,
    pub close_on_esc: bool,
    pub debug_log: bool,
    pub show_startup_notice: bool,
    pub check_update_on_start: bool,
    /// 원문 언어 기본값. auto 면 자동 감지
    pub source_lang: String,
    /// 글자 인식 엔진: windows(시스템 내장), paddle, gemini
    pub ocr_engine: String,
    /// 여러 언어 읽는 법: best, priority, all
    pub ocr_mode: String,
    /// 자동 감지일 때 읽을 언어(앞이 우선순위가 높다). 비어 있으면 읽을 수 있는 모든 언어
    pub ocr_languages: Vec<String>,
    pub opacity: i32,
    pub window_width: i32,
    pub original_height: i32,
    pub translated_height: i32,
    /// Selection, TopLeft, TopRight, BottomLeft, BottomRight, Custom
    pub position_mode: String,
    /// 직접 지정한 창 위치(화면 좌표, last_region 과 같은 단위)
    pub position_x: i32,
    pub position_y: i32,
    pub auto_close_seconds: i32,
    pub original_font_size: f64,
    pub translated_font_size: f64,
    pub original_color: String,
    pub translated_color: String,
    pub font_name: String,
    pub background_color: String,
    pub card_color: String,
    pub accent_color: String,
    pub label_color: String,
    pub field_color: String,
    pub engine_badge_color: String,
    pub drag_handle_color: String,
    pub selection_color: String,
    pub selection_line_width: i32,
    pub selection_dim: i32,
    pub engine_badge_font_size: f64,
    pub drag_handle_size: i32,
    pub show_title_bar: bool,
    pub show_language_row: bool,
    pub show_bottom_bar: bool,
    pub show_captions: bool,
    pub show_original: bool,
    pub show_translated: bool,
    pub show_settings_preview: bool,
    pub show_engine: bool,
    pub show_drag_handle: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            // macOS 의 ⌘⇧Q 는 로그아웃이므로 화면 캡처 단축키(⌘⇧3·4·5) 옆의 ⌘⇧2 를 쓴다
            hotkey: if cfg!(target_os = "macos") { "Cmd+Shift+2".into() } else { "Win+Shift+Q".into() },
            repeat_hotkey: String::new(),
            clipboard_hotkey: String::new(),
            last_region: String::new(),
            target_lang: "ko".into(),
            alt_target_lang: "en".into(),
            translate_order: vec![translate::GOOGLE.into(), translate::MYMEMORY.into(), translate::GEMINI.into()],
            gemini_api_key: String::new(),
            gemini_model: translate::DEFAULT_GEMINI_MODEL.into(),
            save_history: false,
            glossary: vec![],
            copy_translation: false,
            reuse_window: true,
            keep_focus_on_app: true,
            close_on_esc: true,
            debug_log: false,
            show_startup_notice: false,
            check_update_on_start: true,
            source_lang: "auto".into(),
            ocr_engine: ocr::default_engine().into(),
            ocr_mode: ocr::MODE_BEST.into(),
            ocr_languages: vec![],
            opacity: 95,
            window_width: 560,
            original_height: 100,
            translated_height: 170,
            position_mode: "Selection".into(),
            position_x: 100,
            position_y: 100,
            auto_close_seconds: 60,
            original_font_size: 9.5,
            translated_font_size: 12.0,
            original_color: "#969BA8".into(),
            translated_color: "#ECEEF2".into(),
            font_name: DEFAULT_FONT.into(),
            background_color: "#1E1F24".into(),
            card_color: "#2A2C33".into(),
            accent_color: "#4F8CFF".into(),
            label_color: "#969BA8".into(),
            field_color: "#363942".into(),
            engine_badge_color: "#4F8CFF".into(),
            drag_handle_color: "#FFCC40".into(),
            selection_color: "#00AEFF".into(),
            selection_line_width: 2,
            selection_dim: 43,
            engine_badge_font_size: 8.5,
            drag_handle_size: 17,
            show_title_bar: true,
            show_language_row: true,
            show_bottom_bar: true,
            show_captions: true,
            show_original: true,
            show_translated: true,
            show_settings_preview: true,
            show_engine: true,
            show_drag_handle: true,
        }
    }
}

impl AppConfig {
    /// 값이 허용 범위를 벗어나면 범위 안으로 맞춘다
    pub fn normalize(&mut self) {
        if !self.show_original && !self.show_translated {
            self.show_translated = true;
        }
        // 1.x 는 언어 코드를 대소문자 없이 골랐다("AUTO", "ZH-cn"). 아는 코드는 정식 표기로 맞추고 모르는 코드는 그대로 둔다
        let canonical_lang = |code: &str| {
            let code = code.trim();
            if code.eq_ignore_ascii_case("auto") {
                return "auto".to_string();
            }
            crate::lang::LANGUAGES.iter().find(|(c, _)| c.eq_ignore_ascii_case(code)).map(|(c, _)| c.to_string()).unwrap_or_else(|| code.to_string())
        };
        self.source_lang = canonical_lang(&self.source_lang);
        self.target_lang = canonical_lang(&self.target_lang);
        self.alt_target_lang = canonical_lang(&self.alt_target_lang);
        self.translate_order = translate::normalize_slots(&self.translate_order);
        self.glossary = self.glossary.iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        self.gemini_api_key = self.gemini_api_key.trim().to_string();
        if !ocr::ENGINES.contains(&self.ocr_engine.as_str()) || !ocr::engine_supported(&self.ocr_engine) {
            self.ocr_engine = ocr::default_engine().into();
        }
        if !ocr::MODES.contains(&self.ocr_mode.as_str()) {
            self.ocr_mode = ocr::MODE_BEST.into();
        }
        let mut seen = Vec::new();
        for code in &self.ocr_languages {
            if crate::lang::is_known(code) && !seen.contains(code) {
                seen.push(code.clone());
            }
        }
        self.ocr_languages = seen;
        if self.gemini_model.trim().is_empty() {
            self.gemini_model = translate::DEFAULT_GEMINI_MODEL.into();
        }
        self.auto_close_seconds = self.auto_close_seconds.clamp(0, 600);
        self.original_font_size = self.original_font_size.clamp(6.0, 40.0);
        self.translated_font_size = self.translated_font_size.clamp(6.0, 40.0);
        self.opacity = self.opacity.clamp(30, 100);
        self.window_width = self.window_width.clamp(MIN_WIDTH, 2000);
        self.original_height = self.original_height.clamp(MIN_PANE_HEIGHT, 1000);
        self.translated_height = self.translated_height.clamp(MIN_PANE_HEIGHT, 1200);
        self.engine_badge_font_size = self.engine_badge_font_size.clamp(6.0, 20.0);
        self.drag_handle_size = self.drag_handle_size.clamp(8, 40);
        self.selection_line_width = self.selection_line_width.clamp(1, 10);
        self.selection_dim = self.selection_dim.clamp(0, 90);
        // 1.x 는 대소문자를 가리지 않고 읽었다. 정식 이름으로 맞춘다(모르는 값은 선택 영역 근처)
        const MODES: [&str; 6] = ["Selection", "TopLeft", "TopRight", "BottomLeft", "BottomRight", "Custom"];
        self.position_mode = MODES.iter().find(|m| m.eq_ignore_ascii_case(self.position_mode.trim())).unwrap_or(&"Selection").to_string();
    }

    /// 설정 파일을 읽는다. 없으면 기본값으로 만들어 두고, 읽지 못하면 기본값과 오류 글을 돌려준다
    pub fn load() -> (AppConfig, Option<String>) {
        let path = file_path();
        let (mut config, error) = match std::fs::read(&path) {
            Ok(bytes) => match decode_text(&bytes).and_then(|text| parse(&text)) {
                Ok(c) => (c, None),
                Err(e) => {
                    // 기본값으로 실행하다 저장하면 원래 파일이 덮이므로, 읽지 못한 파일을 먼저 따로 남긴다.
                    // 남기지 못했으면 이번 실행 동안은 설정 파일을 쓰지 않는다(단축키·API 키를 잃지 않게)
                    // 복사하면 일반 권한 파일이 생기므로, 읽은 내용을 본인만 읽는 임시 파일을 거쳐 쓴다(API 키가 들어 있을 수 있다)
                    if write_atomic(&path.with_extension("json.bad"), &bytes).is_err() {
                        SAVE_BLOCKED.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    (AppConfig::default(), Some(e))
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let created = AppConfig::default();
                let _ = created.write();
                (created, None)
            }
            Err(e) => {
                // 다른 프로그램이 잡고 있는 등 읽지 못했으면 원래 파일이 멀쩡할 수 있으므로 이번 실행 동안 덮어쓰지 않는다
                SAVE_BLOCKED.store(true, std::sync::atomic::Ordering::SeqCst);
                (AppConfig::default(), Some(e.to_string()))
            }
        };
        config.normalize();
        (config, error)
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.normalize();
        self.write()
    }

    fn write(&self) -> Result<(), String> {
        if SAVE_BLOCKED.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("시작할 때 config.json 을 읽지 못해(또는 따로 남기지 못해), 원래 설정을 덮어쓰지 않으려고 저장하지 않았습니다. 프로그램을 다시 시작하세요.".into());
        }
        let path = file_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&path, text.as_bytes())
    }
}

/// 설정 파일을 읽지 못했거나, 읽지 못한 파일을 따로 남기지 못했을 때 true(그 파일을 덮어쓰지 않는다)
static SAVE_BLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 같은 폴더의 임시 파일에 다 쓴 뒤 바꿔 넣는다(쓰는 도중 디스크가 차도 원래 파일이 깨지지 않게).
/// 임시 파일은 이번 호출이 새로 만든 고유한 이름만 쓰고, 그 파일만 지운다(같은 이름의 다른 파일을 건드리지 않게).
/// macOS·Linux 에서는 API 키가 다른 계정에 보이지 않게 본인만 읽을 수 있는 권한(0600)으로 만든다
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut tries = 0;
    let (temp, mut file) = loop {
        tries += 1;
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let temp = path.with_file_name(format!("{name}.{}.{n}.tmp", std::process::id()));
        match create_temp(path, &temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 100 => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| replace_file(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(|e| e.to_string())
}

/// 임시 파일을 새로 만든다(이미 있으면 AlreadyExists). 내용을 쓰기 전부터 본인만 읽을 수 있게 만든다:
/// macOS·Linux 는 0600, Windows 는 지금 사용자와 SYSTEM 만 접근하는 권한(DACL, 상속 없음)을 붙여 만든다.
/// 공유 폴더에 둔 휴대용 설치본이어도 API 키가 든 설정을 다른 계정이 읽지 못하게 한다(처음 만드는 파일 포함).
/// 권한을 만들지 못하면 파일을 만들지 않고 오류
fn create_temp(_target: &std::path::Path, temp: &std::path::Path) -> std::io::Result<std::fs::File> {
    #[cfg(windows)]
    {
        use std::os::windows::io::FromRawHandle;
        use windows::Win32::Security::SECURITY_ATTRIBUTES;
        use windows::Win32::Storage::FileSystem::{CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_MODE};
        use windows::core::HSTRING;
        let descriptor = private_descriptor()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let handle = unsafe {
            CreateFileW(&HSTRING::from(temp.as_os_str()), FILE_GENERIC_WRITE.0, FILE_SHARE_MODE(0), Some(&attributes), CREATE_NEW, FILE_ATTRIBUTE_NORMAL, None)
        }
        .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        Ok(unsafe { std::fs::File::from_raw_handle(handle.0) })
    }
    #[cfg(not(windows))]
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(temp)
    }
}

/// LocalAlloc 으로 받은 메모리(보안 설명자·SID 글). 다 쓰면 놓아준다
#[cfg(windows)]
struct LocalMem(*mut core::ffi::c_void);

#[cfg(windows)]
impl Drop for LocalMem {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{HLOCAL, LocalFree};
        if !self.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0)));
            }
        }
    }
}

/// 지금 사용자와 SYSTEM 만 모든 권한을 갖고, 폴더 권한을 물려받지 않는 보안 설명자
#[cfg(windows)]
fn private_descriptor() -> std::io::Result<LocalMem> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows::Win32::Security::{GetTokenInformation, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::{HSTRING, PWSTR};
    let os = |e: windows::core::Error| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF);
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(os)?;
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        // TOKEN_USER 는 포인터를 담으므로 정렬이 맞는 u64 단위로 잡는다
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8).max(1)];
        let info = GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr().cast()), needed, &mut needed);
        let _ = CloseHandle(token);
        info.map_err(os)?;
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        let mut sid_text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut sid_text).map_err(os)?;
        let sid_mem = LocalMem(sid_text.0.cast());
        let sid = sid_text.to_string().map_err(|_| std::io::Error::other("SID 를 읽지 못했습니다"))?;
        drop(sid_mem);
        // D:P = 물려받지 않음, FA = 모든 권한, SY = SYSTEM
        let sddl = HSTRING::from(format!("D:P(A;;FA;;;{sid})(A;;FA;;;SY)"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut descriptor, None).map_err(os)?;
        Ok(LocalMem(descriptor.0))
    }
}

/// 다 쓴 임시 파일로 대상 파일을 바꿔 넣는다(rename 은 같은 폴더 안에서 한 번에 바뀐다).
/// 임시 파일의 권한(본인만)이 그대로 남으므로, 전에 넓은 권한으로 만들어진 설정 파일도 저장하면 본인만 읽게 된다
fn replace_file(temp: &std::path::Path, path: &std::path::Path) -> std::io::Result<()> {
    std::fs::rename(temp, path)
}

/// 파일 내용을 글로 읽는다(UTF-8, BOM 이 붙은 UTF-16 LE/BE)
pub fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let utf16 = |pairs: Vec<u16>| String::from_utf16(&pairs).map_err(|e| e.to_string());
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()),
        [0xFE, 0xFF, rest @ ..] => utf16(rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect()),
        _ => String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string()),
    }
}

/// 1.x 는 주석·끝 쉼표를 허용했으므로 지우고 읽는다(이름은 대소문자를 가리지 않는다)
fn parse(text: &str) -> Result<AppConfig, String> {
    let cleaned = strip_json_extras(text.trim_start_matches('\u{feff}'));
    let value: serde_json::Value = serde_json::from_str(&cleaned).map_err(|e| e.to_string())?;
    // 이름 대소문자를 맞춘다: 기본값을 JSON 으로 바꿔 정식 이름 목록을 얻는다
    let canonical = serde_json::to_value(AppConfig::default()).map_err(|e| e.to_string())?;
    let names: Vec<String> = canonical.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    // 설정은 객체여야 한다(배열 등으로 잘못 감싼 파일을 빈 설정으로 읽어 기본값으로 덮지 않게, 읽기 실패로 다룬다)
    let Some(object) = value.as_object() else {
        return Err("config.json 의 최상위가 객체({ ... })가 아닙니다.".into());
    };
    let mut fixed = serde_json::Map::new();
    for (key, v) in object {
        // 1.x 는 null 을 빈 값으로 읽었다. 그 항목만 기본값을 쓴다(파일 전체를 버리지 않게)
        if v.is_null() {
            continue;
        }
        let name = names.iter().find(|n| n.eq_ignore_ascii_case(key)).cloned().unwrap_or_else(|| key.clone());
        fixed.insert(name, v.clone());
    }
    serde_json::from_value(serde_json::Value::Object(fixed)).map_err(|e| e.to_string())
}

/// // 주석, /* */ 주석, 닫는 괄호 앞 쉼표를 지운다(문자열 안은 그대로 둔다).
/// 주석을 먼저 지워야 "값, // 주석 \n }" 처럼 쉼표와 괄호 사이에 주석이 있어도 쉼표를 찾는다
fn strip_json_extras(text: &str) -> String {
    strip_pass(&strip_pass(text, true, false), false, true)
}

fn strip_pass(text: &str, comments: bool, commas: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
            i += 1;
        } else if comments && c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if comments && c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if commas && c == ',' {
            // 다음 의미 있는 글자가 닫는 괄호면 쉼표를 버린다
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if !(j < chars.len() && (chars[j] == '}' || chars[j] == ']')) {
                out.push(c);
            }
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// 프로그램 자료를 두는 폴더.
/// Windows 는 1.x 처럼 실행 파일 옆(압축만 풀어 쓰는 방식, 업데이트 뒤에도 설정 유지),
/// macOS·Linux 는 앱 묶음 안에 쓸 수 없으므로 사용자 설정 폴더를 쓴다.
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.to_path_buf();
            }
        }
        PathBuf::from(".")
    }
    #[cfg(not(windows))]
    {
        // 빈 값·상대 경로는 실행한 폴더에 따라 설정 위치가 바뀌므로 쓰지 않는다(XDG 규격도 절대 경로만 인정한다)
        let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let base = if cfg!(target_os = "macos") {
            absolute("HOME").map(|home| home.join("Library").join("Application Support"))
        } else {
            absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|home| home.join(".config")))
        };
        // HOME 도 없으면 사용자 폴더를 알 수 없다. 여럿이 같이 쓰는 임시 폴더에 API 키를 두지 않도록 실행 파일 옆을 쓴다
        // (설치 폴더라 쓸 수 없으면 저장이 실패로 알려진다)
        match base {
            Some(base) => base.join("SnapTranslate"),
            None => std::env::current_exe()
                .ok()
                // macOS 묶음에서는 실행 파일 이름이 SnapTranslate 이므로 겹치지 않는 이름을 쓴다
                .and_then(|exe| exe.parent().map(|dir| dir.join("SnapTranslate-data")))
                .unwrap_or_else(|| PathBuf::from("/nonexistent/SnapTranslate-data")),
        }
    }
}

pub fn file_path() -> PathBuf {
    data_dir().join("config.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_v1_config_with_comments_and_case() {
        let text = "\u{feff}{\n // 주석\n \"hotkey\": \"Ctrl+F9\",\n \"Opacity\": 500,\n \"OcrLanguages\": [\"ja\", \"xx\", \"ja\"],\n \"Glossary\": [\"a=b\",],\n}";
        let mut c = parse(text).unwrap();
        c.normalize();
        assert_eq!(c.hotkey, "Ctrl+F9");
        assert_eq!(c.opacity, 100);
        assert_eq!(c.ocr_languages, vec!["ja".to_string()]);
        assert_eq!(c.glossary, vec!["a=b".to_string()]);
        assert_eq!(c.target_lang, "ko");
    }

    #[test]
    fn comment_between_comma_and_brace_and_nulls() {
        let text = "{\n \"Hotkey\": \"Ctrl+F9\",\n \"GeminiApiKey\": null,\n \"OcrLanguages\": null, // 끝\n}";
        let mut c = parse(text).unwrap();
        c.normalize();
        assert_eq!(c.hotkey, "Ctrl+F9");
        assert_eq!(c.gemini_api_key, "");
    }

    #[test]
    fn reads_utf16_with_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend("{\"Hotkey\": \"Ctrl+F9\", \"PositionMode\": \"bottomright\"}".encode_utf16().flat_map(|u| u.to_le_bytes()));
        let mut c = parse(&decode_text(&bytes).unwrap()).unwrap();
        c.normalize();
        assert_eq!(c.hotkey, "Ctrl+F9");
        assert_eq!(c.position_mode, "BottomRight");
    }

    /// 언어 코드 대소문자를 정식 표기로, 객체가 아닌 설정 파일은 읽기 실패로
    #[test]
    fn normalizes_language_case_and_rejects_non_object() {
        let mut c = parse("{\"SourceLang\": \"AUTO\", \"TargetLang\": \"ZH-cn\", \"AltTargetLang\": \"xx-YY\"}").unwrap();
        c.normalize();
        assert_eq!(c.source_lang, "auto");
        assert_eq!(c.target_lang, "zh-CN");
        assert_eq!(c.alt_target_lang, "xx-YY");
        assert!(parse("[{\"Hotkey\": \"Ctrl+F9\"}]").is_err());
        assert!(parse("null").is_err());
    }

    #[test]
    fn keeps_slashes_inside_strings() {
        let c = parse("{\"GeminiModel\": \"a//b\"}").unwrap();
        assert_eq!(c.gemini_model, "a//b");
    }

    /// 바꿔 넣기 저장은 같은 폴더의 다른 파일(config.tmp 등)을 건드리지 않고, 임시 파일을 남기지 않는다
    #[test]
    fn write_atomic_keeps_other_files() {
        let dir = std::env::temp_dir().join(format!("snaptranslate-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("config.json");
        let other = dir.join("config.tmp");
        std::fs::write(&other, "keep").unwrap();
        write_atomic(&target, b"one").unwrap();
        write_atomic(&target, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
