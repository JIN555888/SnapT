//! 화면(Svelte)에서 부르는 명령. 이름은 snake_case, 인자는 camelCase 로 넘어온다.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::capture::Rect;
use crate::config::AppConfig;
use crate::flow::{self, state};
use crate::history::{self, HistoryEntry};
use crate::ocr::{self, OcrOutput, OcrSettings};
use crate::translate::{self, TranslateOptions, TranslateOutput};
use crate::{app_info, debuglog, lang, ocr_install, update};

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        get_config,
        save_config,
        update_config,
        app_info,
        languages,
        translate_info,
        hotkey_check,
        ocr_status,
        can_read,
        paddle_download,
        paddle_cancel,
        install_ocr_language,
        overlay_ready,
        overlay_pick,
        overlay_cancel,
        overlay_current,
        result_job,
        result_place,
        result_close,
        recognize,
        translate_text,
        notice_ready,
        notice_click,
        notice_dismiss,
        open_settings,
        open_history,
        open_url,
        check_update,
        install_update,
        history_list,
        history_remove,
        history_clear,
        history_add,
        settings_open,
        log_read,
        log_clear,
        log_path,
        screen_access,
        screen_access_request,
    ]
}

// ---- 창 역할 확인 ----

/// 창 역할: 설정·기록·알림은 이름 그대로, 결과 창·선택 화면은 앞부분("result-", "overlay-")
const SETTINGS: &[&str] = &["settings"];
const HISTORY: &[&str] = &["history"];
const RESULT: &[&str] = &["result-*"];
const OVERLAY: &[&str] = &["overlay-*"];
const NOTICE: &[&str] = &["notice"];

/// 명령을 부른 창이 그 명령을 쓰는 창인지. 화면 코드가 잘못되거나 침해돼도 다른 창의 일(기록 지우기·설정 바꾸기 등)을 못 하게 한다
fn allowed(window: &WebviewWindow, roles: &[&str]) -> bool {
    let label = window.label();
    roles.iter().any(|role| match role.strip_suffix('*') {
        Some(prefix) => label.starts_with(prefix),
        None => label == *role,
    })
}

fn require(window: &WebviewWindow, roles: &[&str]) -> Result<(), String> {
    if allowed(window, roles) {
        Ok(())
    } else {
        debuglog::write(&format!("허용되지 않은 창의 요청 거절: {}", window.label()));
        Err("이 창에서는 할 수 없는 일입니다.".into())
    }
}

/// 결과 창이 바꿀 수 있는 설정(창 크기·위치·투명도·글자 크기·오른쪽 클릭 메뉴의 표시 항목)
const RESULT_CONFIG_KEYS: &[&str] = &[
    "WindowWidth",
    "OriginalHeight",
    "TranslatedHeight",
    "PositionX",
    "PositionY",
    "Opacity",
    "OriginalFontSize",
    "TranslatedFontSize",
    "ShowTitleBar",
    "ShowLanguageRow",
    "ShowBottomBar",
    "ShowCaptions",
    "ShowOriginal",
    "ShowTranslated",
    "ShowEngine",
    "ShowDragHandle",
];

// ---- 설정 ----

/// Gemini API 키는 설정 창에만 준다(결과 창 등 다른 창·이벤트에는 빈 값)
fn view_for(window: &WebviewWindow, mut cfg: AppConfig) -> AppConfig {
    if window.label() != "settings" {
        cfg.gemini_api_key.clear();
    }
    cfg
}

#[tauri::command]
fn get_config(app: AppHandle, window: WebviewWindow) -> AppConfig {
    view_for(&window, flow::config(&app))
}

/// 설정을 바꿔 저장하고 모든 창에 알린다(단축키·진단 기록도 바로 적용).
/// 지금 설정을 잠근 채로 change 로 새 설정을 만들고 저장하므로, 그 사이 다른 곳(영역 기억 등)이 바꾼 값을 덮지 않는다
fn apply_config(app: &AppHandle, change: impl FnOnce(&AppConfig) -> Result<AppConfig, String>) -> Result<AppConfig, String> {
    let (previous, next) = {
        let st = state(app);
        let mut cfg = st.config.lock().unwrap();
        let mut next = change(&cfg)?;
        next.save()?;
        let previous = std::mem::replace(&mut *cfg, next.clone());
        // 저장한 순서대로 적용·알린다(잠금 안에서 해야 늦은 저장의 옛 설정이 최신 설정 뒤에 도착하지 않는다)
        if previous.debug_log != next.debug_log {
            debuglog::set_enabled(next.debug_log, Some(&next));
        }
        let mut public = next.clone();
        public.gemini_api_key.clear();
        let _ = app.emit("config-changed", public);
        (previous, next)
    };
    // 설정 창이 떠 있는 동안은 단축키를 풀어 두므로, 창이 닫힐 때 다시 건다
    let hotkeys_changed = previous.hotkey != next.hotkey || previous.repeat_hotkey != next.repeat_hotkey || previous.clipboard_hotkey != next.clipboard_hotkey;
    if hotkeys_changed && !state(app).settings_open.load(Ordering::SeqCst) {
        crate::register_hotkeys(app, true);
    } else {
        crate::update_menu_texts(app);
    }
    Ok(next)
}

/// 설정 전체를 저장한다. 마지막에 고른 영역(LastRegion)은 설정 창이 다루지 않으므로 지금 값을 지킨다.
/// 알림 창을 만들 수 있어 async(Windows 에서 동기 명령 안에서 창을 만들면 멈춘다)
#[tauri::command]
async fn save_config(app: AppHandle, window: WebviewWindow, config: AppConfig) -> Result<AppConfig, String> {
    require(&window, SETTINGS)?;
    debuglog::write("설정 저장");
    let is_settings = window.label() == "settings";
    let next = apply_config(&app, move |current| {
        let mut next = config;
        next.last_region = current.last_region.clone();
        if !is_settings {
            next.gemini_api_key = current.gemini_api_key.clone();
        }
        Ok(next)
    })?;
    Ok(view_for(&window, next))
}

/// 일부 값만 바꾼다(예: 결과 창에서 크기·불투명도를 바꿨을 때 {"WindowWidth": 600})
#[tauri::command]
async fn update_config(app: AppHandle, window: WebviewWindow, patch: serde_json::Map<String, serde_json::Value>) -> Result<AppConfig, String> {
    let mut patch = patch;
    let is_settings = allowed(&window, SETTINGS);
    if !is_settings {
        require(&window, RESULT)?;
        flow::window_patch_to_screen(&window, &mut patch);
    }
    let next = apply_config(&app, move |current| {
        let mut value = serde_json::to_value(current).map_err(|e| e.to_string())?;
        if let Some(object) = value.as_object_mut() {
            for (key, v) in patch {
                // 모르는 이름은 무시한다. 결과 창은 자기가 바꾸는 값만 바꾼다(API 키·OCR 엔진·기록 저장 등은 설정 창에서만)
                if object.contains_key(&key) && (is_settings || RESULT_CONFIG_KEYS.contains(&key.as_str())) {
                    object.insert(key, v);
                }
            }
        }
        serde_json::from_value(value).map_err(|e| e.to_string())
    })?;
    Ok(view_for(&window, next))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfoView {
    name: &'static str,
    version: &'static str,
    description: &'static str,
    copyright: &'static str,
    license: &'static str,
    repo_url: String,
    releases_url: String,
    blog_url: &'static str,
    os: &'static str,
    config_path: String,
}

#[tauri::command]
fn app_info() -> AppInfoView {
    AppInfoView {
        name: app_info::NAME,
        version: app_info::VERSION,
        description: app_info::DESCRIPTION,
        copyright: app_info::COPYRIGHT,
        license: app_info::LICENSE,
        repo_url: app_info::repo_url(),
        releases_url: app_info::releases_url(),
        blog_url: app_info::BLOG_URL,
        os: std::env::consts::OS,
        config_path: crate::config::file_path().display().to_string(),
    }
}

#[derive(Serialize)]
struct LanguageView {
    code: &'static str,
    name: &'static str,
}

#[tauri::command]
fn languages() -> Vec<LanguageView> {
    lang::LANGUAGES.iter().map(|(code, name)| LanguageView { code, name }).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineView {
    code: &'static str,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslateInfo {
    engines: Vec<EngineView>,
    default_gemini_model: &'static str,
    gemini_key_url: &'static str,
}

#[tauri::command]
fn translate_info() -> TranslateInfo {
    TranslateInfo {
        engines: [translate::GOOGLE, translate::MYMEMORY, translate::GEMINI]
            .into_iter()
            .map(|code| EngineView { code, name: translate::engine_name(code) })
            .collect(),
        default_gemini_model: translate::DEFAULT_GEMINI_MODEL,
        gemini_key_url: translate::GEMINI_KEY_URL,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HotkeyCheck {
    valid: bool,
    /// 지금 걸 수 있는지(다른 프로그램이 쓰고 있으면 false). 설정 창이 떠 있는 동안은 이 프로그램의 단축키를 풀어 두므로 그것과는 부딪히지 않는다
    available: bool,
    canonical: String,
}

/// 단축키 글이 올바른지, 실제로 걸 수 있는지, 정리한 모양(설정 창에서 같은 조합인지 비교할 때)
#[tauri::command]
fn hotkey_check(app: AppHandle, window: WebviewWindow, text: String) -> HotkeyCheck {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    if !allowed(&window, SETTINGS) {
        return HotkeyCheck { valid: false, available: false, canonical: String::new() };
    }
    let shortcut = crate::hotkey::to_shortcut(&text);
    // 1.x 처럼 잠깐 걸어 보고 바로 푼다
    let available = shortcut.is_some_and(|s| {
        let gs = app.global_shortcut();
        if gs.is_registered(s) {
            return true;
        }
        let ok = gs.on_shortcut(s, |_, _, _| {}).is_ok();
        if ok {
            let _ = gs.unregister(s);
        }
        ok
    });
    HotkeyCheck { valid: shortcut.is_some(), available, canonical: crate::hotkey::canonical(&text) }
}

// ---- 글자 인식 ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemLanguageView {
    tag: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OcrStatus {
    /// 운영체제 내장 OCR 이 있는지(Windows: 있음, Linux: 없음)
    system_supported: bool,
    /// 내장 OCR 이름(Windows, macOS)
    system_name: &'static str,
    system_languages: Vec<SystemLanguageView>,
    /// 언어 코드마다 내장 OCR 로 읽을 수 있는지
    system_can_read: Vec<(String, bool)>,
    paddle_installed: bool,
    paddle_size: &'static str,
    paddle_folder: String,
    /// Windows 에서 설치할 수 있는 OCR 언어
    installable: Vec<ocr_install::InstallLanguage>,
}

#[tauri::command]
async fn ocr_status() -> OcrStatus {
    tauri::async_runtime::spawn_blocking(|| OcrStatus {
        system_supported: ocr::system::SUPPORTED,
        system_name: ocr::system::NAME,
        system_languages: ocr::system::languages().into_iter().map(|l| SystemLanguageView { tag: l.tag, name: l.display_name }).collect(),
        system_can_read: lang::LANGUAGES.iter().map(|(code, _)| (code.to_string(), ocr::can_read_system(code))).collect(),
        paddle_installed: ocr::paddle::is_installed(),
        paddle_size: ocr::paddle::APPROXIMATE_SIZE,
        paddle_folder: ocr::paddle::models_folder().display().to_string(),
        installable: if cfg!(windows) { ocr_install::LANGUAGES.to_vec() } else { vec![] },
    })
    .await
    .unwrap_or_else(|_| OcrStatus {
        system_supported: false,
        system_name: ocr::system::NAME,
        system_languages: vec![],
        system_can_read: vec![],
        paddle_installed: false,
        paddle_size: ocr::paddle::APPROXIMATE_SIZE,
        paddle_folder: String::new(),
        installable: vec![],
    })
}

/// 지금 설정한 엔진으로 그 언어의 글을 읽을 수 있는지
#[tauri::command]
async fn can_read(app: AppHandle, language: String) -> bool {
    let settings = OcrSettings::from_config(&flow::config(&app));
    tauri::async_runtime::spawn_blocking(move || ocr::can_read(&language, &settings)).await.unwrap_or(false)
}

/// PaddleOCR 모델을 내려받는다. 진행 글은 "paddle-progress" 이벤트로 보낸다. 이미 받는 중이면 오류
#[tauri::command]
async fn paddle_download(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    require(&window, SETTINGS)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let st = state(&app);
        let mut slot = st.paddle_cancel.lock().unwrap();
        if slot.is_some() {
            return Err("이미 모델을 내려받는 중입니다.".into());
        }
        *slot = Some(cancel.clone());
    }
    let progress = {
        let app = app.clone();
        move |text: String| {
            let _ = app.emit("paddle-progress", text);
        }
    };
    let result = ocr::paddle::download(progress, cancel).await;
    *state(&app).paddle_cancel.lock().unwrap() = None;
    if let Err(e) = &result {
        debuglog::error("PaddleOCR 모델 내려받기", e);
    }
    let _ = app.emit("ocr-changed", ());
    result
}

#[tauri::command]
fn paddle_cancel(app: AppHandle, window: WebviewWindow) {
    if !allowed(&window, SETTINGS) {
        return;
    }
    if let Some(cancel) = state(&app).paddle_cancel.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

/// Windows 글자 인식 언어를 설치한다(관리자 권한 창이 닫힐 때까지 기다린다). 사용자가 권한 상승을 거절하면 false
#[tauri::command]
async fn install_ocr_language(app: AppHandle, window: WebviewWindow, capability: String) -> Result<bool, String> {
    require(&window, SETTINGS)?;
    let result = tauri::async_runtime::spawn_blocking(move || ocr_install::run(&capability)).await.map_err(|e| e.to_string())?;
    let _ = app.emit("ocr-changed", ());
    result
}

// ---- 영역 선택 화면 ----

#[tauri::command]
fn overlay_ready(app: AppHandle, window: WebviewWindow, token: u64) {
    // 모니터 번호는 부른 창의 이름에서 정한다(다른 모니터의 창을 보이게 하지 않게)
    if let Some(index) = flow::overlay_index(window.label()) {
        flow::overlay_ready(&app, index, token);
    }
}

/// 고른 영역(그 모니터 그림 기준 물리 픽셀). 이번 선택(token)의 선택 화면이 보낸 것만 받는다
#[tauri::command]
fn overlay_pick(app: AppHandle, window: WebviewWindow, token: u64, x: i32, y: i32, width: i32, height: i32) {
    if let Some(index) = flow::overlay_index(window.label()) {
        flow::finish_pick(&app, Some(token), Some((index, Rect { x, y, width, height })));
    }
}

#[tauri::command]
fn overlay_current(app: AppHandle, window: WebviewWindow) -> Option<flow::OverlayStart> {
    flow::overlay_current(&app, window.label())
}

#[tauri::command]
fn overlay_cancel(app: AppHandle, window: WebviewWindow, token: u64) {
    if allowed(&window, OVERLAY) {
        flow::finish_pick(&app, Some(token), None);
    }
}

// ---- 결과 창 ----

/// 이 결과 창이 지금 맡은 일(새 일은 "result-job" 이벤트로도 온다)
#[tauri::command]
fn result_job(app: AppHandle, window: WebviewWindow) -> Option<flow::JobInfo> {
    flow::current_job(&app, window.label())
}

/// 결과 창이 크기를 정한 뒤 부른다: 설정한 자리에 놓고 보인다.
/// 그 사이 일이 바뀌었으면 하지 않고 false(결과 창은 그 일을 그만둔다)
#[tauri::command]
async fn result_place(app: AppHandle, window: WebviewWindow, job_id: u64) -> Option<Vec<[i32; 2]>> {
    flow::place_result(&app, &window, job_id)
}

/// 결과 창을 닫는다(같은 창에 계속 표시면 숨긴다). 그 사이 새 일이 들어왔으면 하지 않고 false
#[tauri::command]
async fn result_close(app: AppHandle, window: WebviewWindow, job_id: Option<u64>) -> bool {
    // 결과 창만 자기 자신을 닫는다(다른 창이 부르면 그 창을 닫게 되므로 거절)
    if require(&window, RESULT).is_err() {
        return false;
    }
    flow::close_result(&app, &window, job_id, false)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecognizeResult {
    output: OcrOutput,
    elapsed_ms: u128,
}

/// 이 결과 창의 그림을 읽는다. languages 가 비어 있으면 설정의 언어 목록(우선순위 순서)을 쓴다.
/// 그 사이 새 캡처가 들어와 일이 바뀌었으면 오류 "superseded"
#[tauri::command]
async fn recognize(app: AppHandle, window: WebviewWindow, job_id: u64, languages: Vec<String>) -> Result<RecognizeResult, String> {
    require(&window, RESULT)?;
    let crop = flow::job_crop(&app, window.label(), job_id).ok_or_else(|| "superseded".to_string())?;
    let cfg = flow::config(&app);
    let settings = OcrSettings::from_config(&cfg);
    let languages = if languages.is_empty() { cfg.ocr_languages.clone() } else { languages };
    let timer = std::time::Instant::now();
    let (w, h) = (crop.width(), crop.height());
    let output = ocr::recognize((*crop).clone(), languages, settings.clone()).await?;
    let elapsed_ms = timer.elapsed().as_millis();
    debuglog::write(&format!(
        "글자 인식 {w}x{h} {elapsed_ms}ms 글자수={} 엔진={} 방식={settings:?}",
        output.text.chars().count(),
        output.language
    ));
    Ok(RecognizeResult { output, elapsed_ms })
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslateTry {
    request_id: u64,
    engine: String,
    engine_name: String,
    failed: Option<String>,
    failed_name: Option<String>,
}

/// 글을 번역한다. 어느 번역기에 묻는 중인지는 부른 창에 "translate-try" 이벤트로 알린다.
/// 기록은 결과 창이 그 결과를 실제로 보인 뒤 history_add 로 남긴다(1.x 와 같이 버린 결과는 남기지 않는다)
#[tauri::command]
async fn translate_text(
    app: AppHandle,
    window: WebviewWindow,
    request_id: u64,
    text: String,
    source: String,
    target: String,
    alt_target: Option<String>,
) -> Result<TranslateOutput, String> {
    require(&window, RESULT)?;
    let cfg = flow::config(&app);
    let options = TranslateOptions::from_config(&cfg);
    let label = window.label().to_string();
    let on_try = {
        let window = window.clone();
        move |engine: &str, failed: Option<&str>| {
            let _ = window.emit_to(
                label.as_str(),
                "translate-try",
                TranslateTry {
                    request_id,
                    engine: engine.to_string(),
                    engine_name: translate::engine_name(engine),
                    failed: failed.map(str::to_string),
                    failed_name: failed.map(translate::engine_name),
                },
            );
        }
    };
    let timer = std::time::Instant::now();
    let text = text.trim().to_string();
    let result = translate::translate(&text, &source, &target, alt_target.as_deref(), &options, &on_try)
        .await
        .map_err(|e| e.message)?;
    debuglog::write(&format!("번역 {}ms 글자수={} 번역기={}", timer.elapsed().as_millis(), result.text.chars().count(), result.engine));
    Ok(result)
}

/// 결과 창이 보인 번역을 기록에 남긴다. 저장 여부는 지금 설정으로 정한다
#[tauri::command]
fn history_add(app: AppHandle, window: WebviewWindow, original: String, translated: String, source_lang: String, target_lang: String, engine: String) {
    if !allowed(&window, RESULT) || !flow::config(&app).save_history || translated.is_empty() {
        return;
    }
    history::add(HistoryEntry { time: history::now_text(), original: original.trim().to_string(), translated, source_lang, target_lang, engine });
    let _ = app.emit("history-changed", ());
}

/// 설정 창이 떠 있는지(결과 창 자동 닫기를 미룰 때)
#[tauri::command]
fn settings_open(app: AppHandle) -> bool {
    state(&app).settings_open.load(Ordering::SeqCst)
}

// ---- 알림 ----

/// 알림 창이 준비됐다: 마지막 알림 내용을 돌려준다
#[tauri::command]
fn notice_ready(app: AppHandle) -> Option<flow::NoticeShow> {
    flow::last_notice(&app)
}

#[tauri::command]
async fn notice_click(app: AppHandle, window: WebviewWindow, id: u64) {
    if !allowed(&window, NOTICE) {
        return;
    }
    flow::notice_click(&app, id);
}

#[tauri::command]
fn notice_dismiss(app: AppHandle, window: WebviewWindow, id: u64) {
    if !allowed(&window, NOTICE) {
        return;
    }
    flow::dismiss_notice(&app, id);
}

// ---- 창·주소 ----

// 창을 만드는 명령은 async 로 둔다(Windows 에서 동기 명령 안에서 창을 만들면 멈춘다)
#[tauri::command]
async fn open_settings(app: AppHandle) {
    flow::open_settings(&app);
}

#[tauri::command]
async fn open_history(app: AppHandle) {
    flow::open_history(&app);
}

/// 웹 주소만 연다(검사는 flow::open_url)
#[tauri::command]
fn open_url(app: AppHandle, window: WebviewWindow, url: String) {
    if !allowed(&window, SETTINGS) {
        return;
    }
    flow::open_url(&app, &url);
}

// ---- 업데이트 ----

/// 새 버전을 확인한다. 있으면 설치할 정보로 기억해 둔다(설치는 화면이 보낸 값이 아니라 이 값으로 한다)
#[tauri::command]
async fn check_update(app: AppHandle, window: WebviewWindow) -> update::UpdateResult {
    if !allowed(&window, SETTINGS) {
        return update::UpdateResult { message: "이 창에서는 할 수 없는 일입니다.".into(), ..Default::default() };
    }
    flow::check_update(&app).await
}

/// 내려받아 설치한 뒤 다시 시작한다(진행 글은 "update-progress" 이벤트). 자동 설치 파일이 없으면 내려받기 화면을 연다.
/// 화면이 보낸 정보는 쓰지 않고, 앱이 직접 확인해 기억해 둔 새 버전으로 한다
#[tauri::command]
async fn install_update(app: AppHandle, window: WebviewWindow, update: update::UpdateResult) -> Result<(), String> {
    require(&window, SETTINGS)?;
    flow::install_pending(&app, &update.latest_version)
}

// ---- 화면 기록 권한 ----

#[derive(Serialize)]
struct ScreenAccess {
    /// 이 운영체제가 화면을 찍는 데 권한을 요구하는지(macOS)
    needed: bool,
    granted: bool,
}

#[tauri::command]
fn screen_access(window: WebviewWindow) -> Result<ScreenAccess, String> {
    require(&window, SETTINGS)?;
    Ok(ScreenAccess { needed: cfg!(target_os = "macos"), granted: flow::screen_access_granted() })
}

/// 처음이면 운영체제의 허용 창을 띄우고, 시스템 설정의 화면 기록 항목을 연다
#[tauri::command]
fn screen_access_request(window: WebviewWindow) -> Result<(), String> {
    require(&window, SETTINGS)?;
    flow::request_screen_access();
    Ok(())
}

// ---- 번역 기록 ----

#[tauri::command]
fn history_list(window: WebviewWindow) -> Result<Vec<HistoryEntry>, String> {
    require(&window, HISTORY)?;
    history::items()
}

#[tauri::command]
fn history_remove(app: AppHandle, window: WebviewWindow, entry: HistoryEntry) -> Result<(), String> {
    require(&window, HISTORY)?;
    if history::remove(&entry)? {
        let _ = app.emit("history-changed", ());
    }
    Ok(())
}

#[tauri::command]
fn history_clear(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    require(&window, HISTORY)?;
    history::clear()?;
    let _ = app.emit("history-changed", ());
    Ok(())
}

// ---- 진단 기록 ----

#[tauri::command]
fn log_read(window: WebviewWindow) -> Result<String, String> {
    require(&window, SETTINGS)?;
    debuglog::read_all()
}

#[tauri::command]
fn log_clear(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    require(&window, SETTINGS)?;
    debuglog::clear(Some(&flow::config(&app)))
}

#[tauri::command]
fn log_path(window: WebviewWindow) -> String {
    if !allowed(&window, SETTINGS) {
        return String::new();
    }
    // 파일을 열어 첨부하기 전에 남아 있는 키를 가린다. 가리지 못했으면 위치를 알려 주지 않는다
    if let Err(e) = debuglog::scrub_file() {
        debuglog::error("기록 파일 키 가리기", &e);
        return String::new();
    }
    debuglog::file_path().display().to_string()
}
