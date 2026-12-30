//! 캡처 흐름과 창 관리: 영역 고르기 → 잘라 낸 그림을 결과 창에 넘기기, 알림 창, 설정·기록 창.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use image::RgbaImage;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;

use crate::capture::{self, MonitorShot, Rect};
use crate::config::AppConfig;
use crate::debuglog;
use crate::update::UpdateResult;

/// 결과 창 하나가 맡은 일
pub struct Job {
    pub id: u64,
    /// 화면에서 잘라 낸 그림(복사한 글 번역이면 없음)
    pub crop: Option<Arc<RgbaImage>>,
    /// 복사한 글
    pub text: Option<String>,
    /// 창을 놓을 기준 자리(선택 영역, 화면 좌표)
    pub anchor: Rect,
    /// 결과 창이 이 일을 받아 화면에 놓았는지(놓기 전에 창이 없어지면 새 창으로 다시 보낸다)
    pub placed: bool,
    /// 닫힌 창에서 넘겨받은 일인지(한 번만 다시 보낸다. 창이 계속 없어져도 끝없이 되풀이하지 않게)
    pub resent: bool,
}

/// 알림을 누르면 할 일
#[derive(Clone)]
pub enum NoticeAction {
    OpenUrl(String),
    /// 새 버전 번호. 누를 때 앱이 기억한 최신 확인 결과와 같을 때만 설치한다
    InstallUpdate(String),
    /// 화면 기록 권한을 요청하고 시스템 설정을 연다
    #[cfg(target_os = "macos")]
    RequestScreenAccess,
}

#[derive(Default)]
pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub capturing: AtomicBool,
    /// 설정 창이 떠 있는 동안은 단축키를 풀고 캡처하지 않는다
    pub settings_open: AtomicBool,
    /// 선택 화면 배경으로 쓰는 모니터별 화면(선택하는 동안만)
    pub shots: Mutex<Vec<MonitorShot>>,
    /// 선택 화면 번호. 배경 그림 주소에 붙여 지난 그림을 다시 쓰지 않게 한다
    pub shot_token: AtomicU64,
    pub pick: Mutex<Option<oneshot::Sender<Option<(usize, Rect)>>>>,
    pub jobs: Mutex<HashMap<String, Job>>,
    pub last_result: Mutex<Option<String>>,
    pub next_id: AtomicU64,
    pub pending_update: Mutex<Option<UpdateResult>>,
    pub notice: Mutex<NoticeSlot>,
    /// 이번 선택 화면에서 모니터별로 보낸 시작 정보(창이 늦게 준비돼 이벤트를 놓쳐도 받아 가게)
    pub overlay_starts: Mutex<HashMap<usize, OverlayStart>>,
    pub paddle_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

pub fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

pub fn config(app: &AppHandle) -> AppConfig {
    state(app).config.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---- 포커스를 가져오지 않고 창 보이기 ----

/// 창을 맨 위에 보이되 지금 쓰던 프로그램(게임 등)의 포커스는 그대로 둔다
pub fn show_no_activate(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow,
        };
        if let Ok(hwnd) = window.hwnd() {
            let hwnd = windows::Win32::Foundation::HWND(hwnd.0);
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
            return;
        }
    }
    #[cfg(target_os = "macos")]
    crate::macos::show_no_activate(window);
    #[cfg(not(target_os = "macos"))]
    let _ = window.show();
}

/// 눌러도 활성화되지 않는 창으로 만든다(1.x 선택 화면의 WS_EX_NOACTIVATE). 게임 위에서 드래그해도 게임이 포커스를 잃지 않게.
/// macOS 의 일반 창에는 이런 속성이 없어, 선택이 끝난 뒤 쓰던 앱으로 되돌린다(capture_and_pick)
fn set_no_activate(window: &WebviewWindow, on: bool) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_NOACTIVATE};
        if let Ok(hwnd) = window.hwnd() {
            let hwnd = windows::Win32::Foundation::HWND(hwnd.0);
            unsafe {
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let flag = WS_EX_NOACTIVATE.0 as isize;
                let next = if on { style | flag } else { style & !flag };
                if next != style {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (window, on);
}

/// 모든 Space 와 전체 화면 앱 위에도 뜨게 한다. cover_menu_bar 면 메뉴 막대·Dock 까지 덮는다(macOS 만)
fn float_everywhere(window: &WebviewWindow, cover_menu_bar: bool) {
    #[cfg(target_os = "macos")]
    crate::macos::float_everywhere(window, cover_menu_bar);
    #[cfg(not(target_os = "macos"))]
    let _ = (window, cover_menu_bar);
}

/// show_no_activate 로 보인 창을 숨긴다
pub fn hide_window(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        if let Ok(hwnd) = window.hwnd() {
            unsafe {
                let _ = ShowWindow(windows::Win32::Foundation::HWND(hwnd.0), SW_HIDE);
            }
        }
    }
    let _ = window.hide();
}

/// 포커스 유지 설정이면, 창(closing)을 닫은 뒤 보이는 창이 없을 때 쓰던 앱으로 포커스를 되돌린다.
/// macOS 는 창을 눌러 활성화된 앱이 창을 모두 숨겨도 활성 상태로 남을 수 있다. 다른 운영체제는 아무것도 하지 않는다
pub fn return_focus(app: &AppHandle, closing: &str) {
    #[cfg(target_os = "macos")]
    if config(app).keep_focus_on_app {
        crate::macos::restore_last_app(app, closing);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, closing);
}

fn is_shown(window: &WebviewWindow) -> bool {
    window.is_visible().unwrap_or(false)
}

/// 포커스 유지 설정에 따라 창을 보인다
fn present(window: &WebviewWindow, keep_focus: bool) {
    if keep_focus {
        show_no_activate(window);
    } else {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

// ---- 화면 기록 권한 ----

/// 화면을 찍을 권한이 있는지(macOS 만 권한이 필요하다)
pub fn screen_access_granted() -> bool {
    #[cfg(target_os = "macos")]
    return crate::macos::screen_access_granted();
    #[cfg(not(target_os = "macos"))]
    true
}

/// 처음이면 운영체제의 허용 창을 띄우고, 시스템 설정의 화면 기록 항목을 연다(macOS 만)
pub fn request_screen_access() {
    #[cfg(target_os = "macos")]
    tauri::async_runtime::spawn_blocking(crate::macos::request_screen_access);
}

/// 권한이 없으면 안내를 띄우고 false. 권한 없이 찍으면 오류 없이 바탕 화면만 찍히므로 찍기 전에 확인한다
fn check_screen_access(app: &AppHandle) -> bool {
    if screen_access_granted() {
        return true;
    }
    debuglog::write("화면 기록 권한이 없어 캡처하지 않음");
    #[cfg(target_os = "macos")]
    let action = Some(NoticeAction::RequestScreenAccess);
    #[cfg(not(target_os = "macos"))]
    let action = None;
    notify(
        app,
        "화면 기록 권한이 없어 화면을 읽을 수 없습니다. 이 알림을 누르면 시스템 설정을 엽니다. 허용한 뒤 SnapTranslate 를 다시 시작하세요.",
        "warning",
        10000,
        action,
    );
    false
}

// ---- 영역 고르기 ----

fn overlay_label(index: usize) -> String {
    format!("overlay-{index}")
}

/// 선택 화면 창을 미리 만들어 둔다(단축키를 눌렀을 때 바로 뜨게). 이미 있으면 그대로 둔다
pub fn ensure_overlays(app: &AppHandle, count: usize) -> Result<(), String> {
    for i in 0..count {
        let label = overlay_label(i);
        if app.get_webview_window(&label).is_some() {
            continue;
        }
        let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("overlay".into()))
            .title("SnapTranslate 영역 선택")
            .decorations(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .visible(false)
            .focused(false)
            // macOS: 앱이 활성화되지 않은 채로 떠도 첫 클릭부터 끌 수 있게
            .accept_first_mouse(true)
            .build()
            .map_err(|e| e.to_string())?;
        float_everywhere(&window, true);
    }
    Ok(())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayStart {
    index: usize,
    token: u64,
    /// 배경 그림의 크기(그림 픽셀). 화면은 이 값과 창 크기의 비로 고른 영역을 그림 픽셀로 바꾼다
    width: u32,
    height: u32,
    color: String,
    line_width: i32,
    dim: i32,
}

/// 단축키: 화면을 찍고 영역을 고르게 한 뒤 결과 창을 띄운다
pub fn start_capture(app: &AppHandle) {
    let st = state(app);
    if st.settings_open.load(Ordering::SeqCst) || st.capturing.swap(true, Ordering::SeqCst) {
        return;
    }
    if !check_screen_access(app) {
        st.capturing.store(false, Ordering::SeqCst);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = capture_and_pick(&app).await {
            debuglog::error("캡처", &e);
            notify(&app, &format!("캡처 실패: {e}"), "error", 5000, None);
        }
        state(&app).capturing.store(false, Ordering::SeqCst);
    });
}

async fn capture_and_pick(app: &AppHandle) -> Result<(), String> {
    let cfg = config(app);
    debuglog::write(&format!("=== 단축키 (v{})", crate::app_info::VERSION));
    let timer = std::time::Instant::now();
    let shots = tauri::async_runtime::spawn_blocking(capture::capture_all).await.map_err(|e| e.to_string())??;
    debuglog::write(&format!("화면 찍기 모니터 {}개 {}ms", shots.len(), timer.elapsed().as_millis()));

    let st = state(app);
    // 모니터별 (자리(화면 좌표), 그림 크기(그림 픽셀))
    let screens: Vec<(Rect, (u32, u32))> = shots.iter().map(|s| (s.bounds, s.image.dimensions())).collect();
    // 선택 창을 다 준비한 뒤에 화면 그림을 내놓는다(준비에 실패하면 그림을 남기지 않게)
    ensure_overlays(app, screens.len())?;
    // 그림 교체와 선택 번호 증가를 같은 잠금 안에서 한다(새 번호로 앞 선택의 그림을 받아 가지 않게, snapshot_for 와 짝)
    let token = {
        let mut slot = st.shots.lock().unwrap();
        *slot = shots;
        st.shot_token.fetch_add(1, Ordering::SeqCst) + 1
    };

    let (tx, rx) = oneshot::channel();
    *st.pick.lock().unwrap() = Some(tx);

    // 준비와 선택 등록 사이에 선택 창이 사라졌으면(Destroyed 처리 때는 취소할 선택이 아직 없었다) 이번 선택을 바로 취소한다
    if (0..screens.len()).any(|i| app.get_webview_window(&overlay_label(i)).is_none()) {
        debuglog::write("선택 화면 창이 없어 선택을 취소함");
        finish_pick(app, Some(token), None);
    }
    #[cfg(target_os = "macos")]
    let front_app = if cfg.keep_focus_on_app { crate::macos::front_app() } else { None };
    for (i, (b, image_size)) in screens.iter().enumerate() {
        let Some(w) = app.get_webview_window(&overlay_label(i)) else { continue };
        let _ = w.set_position(capture::window_position(b.x, b.y));
        let _ = w.set_size(capture::window_size(b.width, b.height));
        // macOS 는 창의 기준점이 왼쪽 아래라 크기를 바꾸면 위쪽 자리가 달라질 수 있다
        if cfg!(target_os = "macos") {
            let _ = w.set_position(capture::window_position(b.x, b.y));
        }
        set_no_activate(&w, cfg.keep_focus_on_app);
        let start = OverlayStart {
            index: i,
            token,
            width: image_size.0,
            height: image_size.1,
            color: cfg.selection_color.clone(),
            line_width: cfg.selection_line_width,
            dim: cfg.selection_dim,
        };
        // 방금 만든 창은 아직 이벤트를 받을 준비가 안 됐을 수 있다. 준비되면 overlay_current 로 받아 간다
        st.overlay_starts.lock().unwrap().insert(i, start.clone());
        let _ = w.emit_to(w.label(), "overlay-start", start);
    }
    // 포커스를 가져오지 않는 모드에서는 선택 화면이 키를 받지 못하므로, 선택하는 동안만 Esc 를 전역 단축키로 건다
    if cfg.keep_focus_on_app {
        crate::register_escape(app);
    }
    // 배경 그림을 다 읽은 창이 overlay_ready 를 부르면 보인다. 1초 안에 답이 없어도 보인다
    let watchdog = {
        let app = app.clone();
        let count = screens.len();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1000)).await;
            for i in 0..count {
                overlay_ready(&app, i, token);
            }
        })
    };

    let picked = rx.await.unwrap_or(None);
    watchdog.abort();
    // 감시 작업이 창을 보이는 중이었으면 그 일이 끝난 뒤에 숨긴다(숨긴 창이 다시 뜨지 않게)
    let _ = watchdog.await;
    crate::unregister_escape(app);
    st.overlay_starts.lock().unwrap().clear();
    // 이번에 쓴 모니터 창을 모두 숨긴다(중간 번호 창이 없어도 나머지는 숨긴다)
    for i in 0..screens.len() {
        let Some(w) = app.get_webview_window(&overlay_label(i)) else { continue };
        hide_window(&w);
        let _ = w.emit_to(w.label(), "overlay-end", ());
    }
    #[cfg(target_os = "macos")]
    match front_app {
        Some(pid) => crate::macos::restore_front_app(app, pid),
        // 캡처 전부터 이 앱이 맨 앞이었으면, 쓰던 창(설정·기록·결과)이 없을 때만 되돌린다
        None => return_focus(app, ""),
    }
    let shots = std::mem::take(&mut *st.shots.lock().unwrap());
    debuglog::write(&format!("선택 끝 영역={}", picked.map(|(_, r)| format!("{}x{}", r.width, r.height)).unwrap_or("취소".into())));
    let Some((index, rect)) = picked else { return Ok(()) };
    let Some(shot) = shots.get(index) else { return Ok(()) };
    // 화면이 준 영역은 그림 픽셀 기준이다
    let image_size = shot.image.dimensions();
    let rect = rect.intersect(&Rect { x: 0, y: 0, width: image_size.0 as i32, height: image_size.1 as i32 });
    if rect.width < 5 || rect.height < 5 {
        return Ok(());
    }
    let crop = image::imageops::crop_imm(&shot.image, rect.x as u32, rect.y as u32, rect.width as u32, rect.height as u32).to_image();
    let anchor = capture::image_to_screen(&shot.bounds, image_size, &rect);
    remember_region(app, anchor);
    show_result(app, Some(crop), None, anchor)
}

/// 선택 화면이 배경 그림을 다 그렸다: 창을 보인다(이번 선택 화면일 때만)
pub fn overlay_ready(app: &AppHandle, index: usize, token: u64) {
    let st = state(app);
    if st.shot_token.load(Ordering::SeqCst) != token || st.pick.lock().unwrap().is_none() {
        return;
    }
    let Some(w) = app.get_webview_window(&overlay_label(index)) else { return };
    if is_shown(&w) {
        return;
    }
    let keep_focus = st.config.lock().unwrap().keep_focus_on_app;
    present(&w, keep_focus);
}

/// 선택 화면 창이 리스너를 단 뒤 부른다: 지금 진행 중인 선택의 시작 정보(없으면 None)
pub fn overlay_current(app: &AppHandle, label: &str) -> Option<OverlayStart> {
    let index = overlay_index(label)?;
    state(app).overlay_starts.lock().unwrap().get(&index).cloned()
}

/// 선택 화면 창 이름("overlay-3")의 모니터 번호
pub fn overlay_index(label: &str) -> Option<usize> {
    label.strip_prefix("overlay-")?.parse().ok()
}

/// 선택 화면에서 영역을 골랐거나(Some) 취소했다(None). token 을 주면 그 선택이 지금 진행 중인 선택일 때만 받는다
/// (앞 선택의 늦게 온 선택·취소가 다음 선택을 끝내지 않게. 전역 Esc 는 token 없이 지금 선택을 취소한다)
pub fn finish_pick(app: &AppHandle, token: Option<u64>, picked: Option<(usize, Rect)>) {
    let st = state(app);
    let mut pick = st.pick.lock().unwrap();
    if token.is_some_and(|t| t != st.shot_token.load(Ordering::SeqCst)) {
        return;
    }
    if let Some(tx) = pick.take() {
        let _ = tx.send(picked);
    }
}

/// 선택 화면 배경 그림(snapshot 프로토콜): 그 모니터의 선택 화면 창이, 지금 선택(token) 중에 요청한 것만 준다
pub fn snapshot_for(app: &AppHandle, webview: &str, index: usize, token: u64) -> Option<Vec<u8>> {
    if overlay_index(webview) != Some(index) {
        return None;
    }
    let st = state(app);
    // 그림 잠금을 먼저 잡고 번호를 본다(capture_and_pick 이 같은 잠금 안에서 그림과 번호를 함께 바꾼다)
    let shots = st.shots.lock().unwrap();
    if st.shot_token.load(Ordering::SeqCst) != token || st.pick.lock().unwrap().is_none() {
        return None;
    }
    shots.get(index).map(|s| crate::capture::to_bmp(&s.image))
}

/// 고른 영역(화면 좌표)을 기억해 둔다(다시 실행해도 같은 영역 다시 번역을 쓸 수 있게 설정 파일에 저장)
fn remember_region(app: &AppHandle, region: Rect) {
    let st = state(app);
    let mut cfg = st.config.lock().unwrap();
    let text = region.to_text();
    if cfg.last_region == text {
        return;
    }
    cfg.last_region = text;
    if let Err(e) = cfg.save() {
        debuglog::error("영역 저장", &e); // 저장하지 못해도 이번 실행 동안은 기억한다
    }
}

/// 지난번 고른 영역을 선택 화면 없이 다시 찍어 번역한다(게임 자막·대화창처럼 같은 자리를 계속 볼 때).
/// 고른 적이 없거나 그 영역이 지금 화면 밖이면 영역부터 고르게 한다.
pub fn repeat_capture(app: &AppHandle) {
    let st = state(app);
    if st.settings_open.load(Ordering::SeqCst) || st.capturing.load(Ordering::SeqCst) {
        return;
    }
    let last = st.config.lock().unwrap().last_region.clone();
    let region = Rect::parse(&last).and_then(|r| capture::virtual_screen().map(|v| r.intersect(&v)));
    // 모니터 배치가 바뀌어 실제 화면이 없는 곳(ㄱ자 배치의 빈 칸 등)이면 영역부터 다시 고르게 한다
    let screens = monitors(app);
    let region = region.filter(|r| screens.iter().any(|(full, _)| full.intersect(r).area() > 0));
    let Some(region) = region.filter(|r| r.width >= 5 && r.height >= 5) else {
        start_capture(app);
        return;
    };
    if st.capturing.swap(true, Ordering::SeqCst) {
        return;
    }
    if !check_screen_access(app) {
        st.capturing.store(false, Ordering::SeqCst);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        debuglog::write(&format!("=== 같은 영역 다시 번역 {}x{}", region.width, region.height));
        // 결과 창이 그 자리를 덮고 있으면 잠깐 숨겨서 결과 창이 같이 찍히지 않게 한다
        let covering: Vec<WebviewWindow> = app
            .webview_windows()
            .into_iter()
            .filter(|(label, w)| label.starts_with("result-") && is_shown(w) && window_rect(w).is_some_and(|r| r.intersect(&region).area() > 0))
            .map(|(_, w)| w)
            .collect();
        for w in &covering {
            hide_window(w);
        }
        if !covering.is_empty() {
            tokio::time::sleep(Duration::from_millis(80)).await; // 화면에 반영될 때까지 잠깐 기다린다
        }
        let result = tauri::async_runtime::spawn_blocking(move || capture::capture_rect(region)).await.map_err(|e| e.to_string()).and_then(|r| r);
        for w in &covering {
            show_no_activate(w);
        }
        match result {
            Ok(crop) => {
                if let Err(e) = show_result(&app, Some(crop), None, region) {
                    debuglog::error("같은 영역 다시 번역", &e);
                }
            }
            Err(e) => {
                debuglog::error("같은 영역 다시 번역", &e);
                notify(&app, &format!("캡처 실패: {e}"), "error", 5000, None);
            }
        }
        state(&app).capturing.store(false, Ordering::SeqCst);
    });
}

// 클립보드 글이 너무 길면 번역기가 거절하거나 오래 걸리므로 앞부분만 번역한다
const MAX_CLIPBOARD_CHARS: usize = 5000;

/// 복사해 둔 글(클립보드)을 번역해 결과 창에 보인다. 창은 마우스 근처에 뜬다.
/// 메뉴·단축키 처리 밖에서 한다(결과 창을 새로 만들 수 있으므로)
pub fn translate_clipboard(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { translate_clipboard_now(&app) });
}

fn translate_clipboard_now(app: &AppHandle) {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let st = state(app);
    if st.settings_open.load(Ordering::SeqCst) || st.capturing.load(Ordering::SeqCst) {
        return;
    }
    // 다른 프로그램이 클립보드를 잡고 있으면 읽지 못할 수 있다
    let text = match app.clipboard().read_text() {
        Ok(t) => t,
        Err(e) => {
            debuglog::error("클립보드 읽기", &e);
            String::new()
        }
    };
    let mut text = text.trim().to_string();
    if text.is_empty() {
        let copy_key = if cfg!(target_os = "macos") { "Cmd+C" } else { "Ctrl+C" };
        notify(app, &format!("복사한 글이 없습니다. 번역할 글을 먼저 복사({copy_key})하세요."), "info", 3000, None);
        return;
    }
    if text.chars().count() > MAX_CLIPBOARD_CHARS {
        text = text.chars().take(MAX_CLIPBOARD_CHARS).collect();
    }
    debuglog::write(&format!("=== 복사한 글 번역 글자수={}", text.chars().count()));
    // macOS 의 커서 위치는 어느 모니터에 있든 주 모니터의 배율을 곱한 값이다
    let per_unit = capture::physical_per_unit(app.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor()));
    let anchor = app
        .cursor_position()
        .map(|p| Rect { x: (p.x / per_unit) as i32, y: (p.y / per_unit) as i32, width: 1, height: 1 })
        .unwrap_or_default();
    if let Err(e) = show_result(app, None, Some(text), anchor) {
        debuglog::error("복사한 글 번역", &e);
    }
}

// ---- 결과 창 ----

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobInfo {
    pub id: u64,
    /// capture(그림 인식부터) 또는 text(복사한 글)
    pub kind: &'static str,
    pub text: String,
}

fn job_info(job: &Job) -> JobInfo {
    JobInfo { id: job.id, kind: if job.crop.is_some() { "capture" } else { "text" }, text: job.text.clone().unwrap_or_default() }
}

/// 결과 창에 일을 넣는 것(번호 매기기·창 고르기·만들기)과 창을 놓는 것을 한 번에 하나씩 하게 하는 잠금.
/// 빠르게 두 번 불러도 창이 둘 생기거나, 늦게 온 작은 번호가 큰 번호의 일을 덮지 않게 한다.
/// 비동기 작업에서만 잡는다(UI 스레드는 잡지 않으므로 창을 만드는 동안 잡고 있어도 서로 기다리지 않는다)
static RESULT_LOCK: Mutex<()> = Mutex::new(());

/// 잘라 낸 그림(또는 복사한 글)을 결과 창에 넣는다. "같은 창에 계속 표시" 설정이면 열려 있는 결과 창을 다시 쓴다
pub fn show_result(app: &AppHandle, crop: Option<RgbaImage>, text: Option<String>, anchor: Rect) -> Result<(), String> {
    show_job(app, crop.map(Arc::new), text, anchor, None)
}

/// resend_of: 닫힌 창에서 넘겨받은 일이면 그 일의 원래 번호(번호를 새로 받지 않아 더 나중 요청보다 앞선 일로 남는다)
fn show_job(app: &AppHandle, crop: Option<Arc<RgbaImage>>, text: Option<String>, anchor: Rect, resend_of: Option<u64>) -> Result<(), String> {
    let _order = RESULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let st = state(app);
    let cfg = config(app);
    let resent = resend_of.is_some();
    let id = match resend_of {
        // 같은 창에 계속 표시하는 모드에서 그 사이 더 나중 요청이 들어왔으면 넘겨받은 옛 일은 버린다(최근 번역을 덮지 않게)
        Some(old) if cfg.reuse_window && st.next_id.load(Ordering::SeqCst) > old => {
            debuglog::write("닫힌 결과 창의 일보다 나중 요청이 있어 다시 보내지 않음");
            return Ok(());
        }
        Some(old) => old,
        None => st.next_id.fetch_add(1, Ordering::SeqCst) + 1,
    };
    let job = Job { id, crop, text, anchor, placed: false, resent };
    let info = job_info(&job);

    let reuse = if cfg.reuse_window { st.last_result.lock().unwrap().clone().and_then(|l| app.get_webview_window(&l)) } else { None };
    if let Some(window) = reuse {
        let label = window.label().to_string();
        // 그 사이 창이 닫혔으면(forget_window 가 마지막 결과 창을 지웠으면) 새 창을 만든다.
        // forget_window 와 같은 순서(jobs → last_result)로 잡아, 닫힘과 일 넣기가 엇갈리지 않게 한다
        let mut jobs = st.jobs.lock().unwrap();
        let alive = st.last_result.lock().unwrap().as_deref() == Some(label.as_str());
        if alive {
            debuglog::write("결과 창 재사용");
            jobs.insert(label.clone(), job);
            drop(jobs);
            // 창은 결과 창 쪽에서 크기를 정한 뒤 result_place 로 놓고 보인다
            let _ = window.emit_to(label.as_str(), "result-job", info);
            return Ok(());
        }
    }

    // 넘겨받은 일은 원래 번호를 쓰므로, 없어진 창과 이름이 겹치지 않게 표시를 붙인다
    let label = if resent { format!("result-{id}r") } else { format!("result-{id}") };
    st.jobs.lock().unwrap().insert(label.clone(), job);
    let previous_last = st.last_result.lock().unwrap().replace(label.clone());
    let timer = std::time::Instant::now();
    let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("result".into()))
        .title("SnapTranslate")
        .inner_size(cfg.window_width as f64, (cfg.original_height + cfg.translated_height + 110) as f64)
        // 표시 줄을 모두 끄고 칸 하나만 작게 둔 모양(약 40px)도 그대로 맞출 수 있게 낮게 둔다
        .min_inner_size(crate::config::MIN_WIDTH as f64, 30.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(!cfg.keep_focus_on_app)
        // macOS: 앱이 활성화되지 않은 채로 떠도 닫기·복사·이동을 한 번만 누르면 되게
        .accept_first_mouse(true)
        .build();
    if let Ok(window) = &built {
        float_everywhere(window, false);
    }
    if let Err(e) = built {
        // 창을 못 만들었으면 그 일(잘라 낸 그림)을 남겨 두지 않는다
        st.jobs.lock().unwrap().remove(&label);
        let mut last = st.last_result.lock().unwrap();
        if last.as_deref() == Some(label.as_str()) {
            *last = previous_last;
        }
        return Err(e.to_string());
    }
    debuglog::write(&format!("결과 창 새로 만듦 {}ms", timer.elapsed().as_millis()));
    Ok(())
}

pub fn current_job(app: &AppHandle, label: &str) -> Option<JobInfo> {
    state(app).jobs.lock().unwrap().get(label).map(job_info)
}

/// 결과 창의 지금 그림(그 일이 아직 이 창의 일일 때만)
pub fn job_crop(app: &AppHandle, label: &str, id: u64) -> Option<Arc<RgbaImage>> {
    state(app).jobs.lock().unwrap().get(label).filter(|j| j.id == id).and_then(|j| j.crop.clone())
}

/// 결과 창이 없어졌다. 그 창이 아직 화면에 놓지 못한 일을 받아 둔 채였으면(닫는 순간 새 번역이 들어옴) 새 창으로 다시 보낸다.
/// UI 스레드에서 불리므로 RESULT_LOCK 은 잡지 않는다(창을 만드는 작업이 UI 스레드를 기다리는 중일 수 있다)
pub fn forget_window(app: &AppHandle, label: &str) {
    let st = state(app);
    let orphan = {
        let mut jobs = st.jobs.lock().unwrap();
        let job = jobs.remove(label);
        let mut last = st.last_result.lock().unwrap();
        if last.as_deref() == Some(label) {
            *last = None;
        }
        job.filter(|j| !j.placed && !j.resent)
    };
    if let Some(job) = orphan {
        debuglog::write("닫힌 결과 창이 받은 일을 새 창으로 다시 보냄");
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = show_job(&app, job.crop, job.text, job.anchor, Some(job.id)) {
                debuglog::error("결과 창", &e);
            }
        });
    }
}

/// 결과 창을 닫는다: 그 창의 일이 아직 job_id 이면(None 이면 일이 없을 때만) 일을 끝내고
/// "같은 창에 계속 표시"면 숨기고, 아니면 창을 없앤다. 그 사이 새 일이 들어왔으면 아무것도 하지 않고 false.
/// 놓기와 같은 잠금 안에서 하므로, 닫은 뒤에 늦게 온 놓기가 창을 다시 보이지 않고 옛 일의 닫기가 새 일의 창을 숨기지 않는다.
/// force 면(웹뷰가 응답하지 않음) 다시 쓰지 않게 재사용 대상에서 빼고 창을 없앤다
pub fn close_result(app: &AppHandle, window: &WebviewWindow, job_id: Option<u64>, force: bool) -> bool {
    let _order = RESULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let st = state(app);
    {
        let mut jobs = st.jobs.lock().unwrap();
        let current = jobs.get(window.label()).map(|j| j.id);
        if current != job_id && current.is_some() {
            return false;
        }
        jobs.remove(window.label());
    }
    // "같은 창에 계속 표시"여도 다음 번역이 다시 쓸 창(last_result)만 숨겨 둔다.
    // 재사용을 끈 동안 열린 다른 창은 다시 쓸 길이 없으므로 없앤다(숨은 창이 쌓이지 않게)
    let reusable = {
        let mut last = st.last_result.lock().unwrap();
        let named = last.as_deref() == Some(window.label());
        if force && named {
            *last = None;
        }
        !force && named && config(app).reuse_window
    };
    if reusable {
        hide_window(window);
    } else {
        let _ = window.destroy();
    }
    return_focus(app, window.label());
    true
}

/// 결과 창의 Alt+F4 등 닫기 요청: 화면의 닫기와 같은 길로 닫도록 결과 창에 알린다(막 바꾼 크기·위치를 저장한 뒤 닫게).
/// 웹뷰가 멈춰 3초 안에 닫지 못하면, 그 창이 아직 같은 일을 보이는 중일 때만 여기서 닫는다
pub fn request_result_close(app: &AppHandle, label: &str) {
    let job_id = current_job(app, label).map(|j| j.id);
    if let Some(window) = app.get_webview_window(label) {
        // 요청한 때의 일 번호를 같이 보낸다(그 사이 새 일이 들어왔으면 결과 창이 새 일을 닫지 않게)
        let _ = window.emit_to(label, "result-close-request", job_id);
    }
    let app = app.clone();
    let label = label.to_string();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let Some(window) = app.get_webview_window(&label) else { return };
        if is_shown(&window) && current_job(&app, &label).map(|j| j.id) == job_id {
            debuglog::write("결과 창이 닫기 요청에 응답하지 않아 직접 닫음");
            close_result(&app, &window, job_id, true);
        }
    });
}

/// 이 창의 창 API 픽셀을 화면 좌표로 바꿀 때 나눌 값
fn window_per_unit(w: &WebviewWindow) -> f64 {
    capture::physical_per_unit(w.scale_factor().unwrap_or(1.0))
}

/// 창 자리(화면 좌표)
fn window_rect(w: &WebviewWindow) -> Option<Rect> {
    Some(Rect::from_physical(w.outer_position().ok()?, w.outer_size().ok()?, window_per_unit(w)))
}

/// 창 크기(화면 좌표)
fn window_extent(w: &WebviewWindow) -> Option<(i32, i32)> {
    let size = w.outer_size().ok()?;
    let per_unit = window_per_unit(w);
    Some((capture::physical_to_screen(size.width as f64, per_unit), capture::physical_to_screen(size.height as f64, per_unit)))
}

/// 결과 창이 저장하려는 창 위치(창 API 픽셀)를 설정의 단위(화면 좌표)로 바꾼다
pub fn window_patch_to_screen(window: &WebviewWindow, patch: &mut serde_json::Map<String, serde_json::Value>) {
    let per_unit = window_per_unit(window);
    if per_unit == 1.0 {
        return;
    }
    for key in ["PositionX", "PositionY"] {
        if let Some(value) = patch.get_mut(key) {
            if let Some(v) = value.as_f64() {
                *value = capture::physical_to_screen(v, per_unit).into();
            }
        }
    }
}

/// 창을 (x, y)(화면 좌표)로 옮기고, 그 이동이 결과 창에 이동 이벤트로 도착할 때의 값(창 API 픽셀)을 적는다.
/// macOS 에서 배율이 다른 모니터로 옮기면 어느 배율로 올지 정해져 있지 않아 둘 다 적는다
fn move_window(window: &WebviewWindow, x: i32, y: i32, moves: &mut Vec<[i32; 2]>) {
    let before = window_per_unit(window);
    let _ = window.set_position(capture::window_position(x, y));
    let after = window_per_unit(window);
    moves.push([capture::screen_to_physical(x, before), capture::screen_to_physical(y, before)]);
    if after != before {
        moves.push([capture::screen_to_physical(x, after), capture::screen_to_physical(y, after)]);
    }
}

/// 모든 모니터의 (전체 자리, 작업 영역). 화면 좌표
fn monitors(app: &AppHandle) -> Vec<(Rect, Rect)> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let per_unit = capture::physical_per_unit(m.scale_factor());
            let wa = m.work_area();
            (Rect::from_physical(*m.position(), *m.size(), per_unit), Rect::from_physical(wa.position, wa.size, per_unit))
        })
        .collect()
}

/// 설정의 창 위치에 따라 결과 창을 놓을 자리를 정한다(1.x 와 같은 규칙). 모두 화면 좌표
fn place(app: &AppHandle, cfg: &AppConfig, anchor: Rect, size: (i32, i32)) -> (i32, i32) {
    let list = monitors(app);
    // 구석 위치는 영역을 선택한 모니터의 작업 영역 기준
    let cx = anchor.x + anchor.width / 2;
    let cy = anchor.y + anchor.height / 2;
    let area = list
        .iter()
        .find(|(full, _)| full.contains(cx, cy))
        .or_else(|| list.iter().max_by_key(|(full, _)| full.intersect(&anchor).area()))
        .map(|(_, wa)| *wa)
        .unwrap_or(Rect { x: 0, y: 0, width: 1920, height: 1080 });
    let (w, h) = size;
    let margin = 12;
    match cfg.position_mode.as_str() {
        "TopLeft" => (area.x + margin, area.y + margin),
        "TopRight" => (area.right() - w - margin, area.y + margin),
        "BottomLeft" => (area.x + margin, area.bottom() - h - margin),
        "BottomRight" => (area.right() - w - margin, area.bottom() - h - margin),
        "Custom" => {
            // 모니터 구성이 바뀌어도 창이 화면 밖으로 사라지지 않게 한다
            let all = capture::virtual_screen().unwrap_or(area);
            let x = cfg.position_x.clamp(all.x, all.x.max(all.right() - w));
            let y = cfg.position_y.clamp(all.y, all.y.max(all.bottom() - h));
            // 그 자리에 실제 모니터가 없으면(ㄱ자 배치의 빈 칸 등) 선택한 모니터의 작업 영역 안으로 옮긴다
            let rect = Rect { x, y, width: w, height: h };
            if list.iter().any(|(full, _)| full.intersect(&rect).area() > 0) {
                (x, y)
            } else {
                (area.x.max(x.min(area.right() - w)), area.y.max(y.min(area.bottom() - h)))
            }
        }
        _ => {
            // 선택 영역 바로 아래(자리가 없으면 위)에, 화면 밖으로 나가지 않게 놓는다
            let mut x = anchor.x;
            let mut y = anchor.bottom() + 8;
            if y + h > area.bottom() {
                y = anchor.y - h - 8;
            }
            x = area.x.max(x.min(area.right() - w));
            y = area.y.max(y.min(area.bottom() - h));
            (x, y)
        }
    }
}

/// 결과 창을 설정한 자리에 놓고 보인다. "직접 지정"은 이미 떠 있는 창이면 사용자가 놓은 자리를 그대로 둔다.
/// 그 창의 일이 이미 다른 일로 바뀌었으면 놓지 않고 false(결과 창은 그 일을 그만둔다)
/// 돌려주는 값은 앱이 창을 옮긴 자리 목록(결과 창이 이 이동을 사용자가 옮긴 것으로 저장하지 않게). 놓지 않았으면 None
pub fn place_result(app: &AppHandle, window: &WebviewWindow, job_id: u64) -> Option<Vec<[i32; 2]>> {
    let _order = RESULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let cfg = config(app);
    let st = state(app);
    let anchor = st.jobs.lock().unwrap().get(window.label()).filter(|j| j.id == job_id).map(|j| j.anchor)?;
    let mut moves = Vec::new();
    let shown = is_shown(window);
    if !(shown && cfg.position_mode == "Custom") {
        if let Some(size) = window_extent(window) {
            let (x, y) = place(app, &cfg, anchor, size);
            move_window(window, x, y, &mut moves);
            // 배율이 다른 모니터로 옮기면 창 크기가 바뀌므로 바뀐 크기로 한 번 더 놓는다
            if let Some(after) = window_extent(window) {
                if after != size {
                    let (x, y) = place(app, &cfg, anchor, after);
                    move_window(window, x, y, &mut moves);
                }
            }
        }
    }
    present(window, cfg.keep_focus_on_app);
    // 실제로 보인 뒤, 창과 일이 아직 그대로일 때만 놓은 것으로 적는다
    // (그 사이 창이 없어졌으면 forget_window 가 일을 새 창으로 다시 보낸다)
    let alive = app.get_webview_window(window.label()).is_some() && is_shown(window);
    let mut jobs = st.jobs.lock().unwrap();
    match jobs.get_mut(window.label()).filter(|j| j.id == job_id) {
        Some(job) if alive => {
            job.placed = true;
            Some(moves)
        }
        _ => None,
    }
}

// ---- 알림 ----

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeShow {
    id: u64,
    text: String,
    /// info, warning, error, update
    kind: String,
    timeout: u64,
    clickable: bool,
}

const NOTICE_WIDTH: f64 = 380.0;
const NOTICE_HEIGHT: f64 = 104.0;

/// 지금 떠 있는 알림의 번호와 누르면 할 일. 알림 띄우기·누르기·닫기는 모두 UI 스레드에서 차례로 처리해
/// 늦게 온 누르기·닫기가 다음 알림을 숨기거나 그 동작을 가져가지 않게 한다
#[derive(Default)]
pub struct NoticeSlot {
    /// 마지막으로 띄운 알림의 요청 순번(notify 를 부른 순서. 늦게 처리된 앞 요청이 뒤 알림을 덮지 않게)
    seq: u64,
    id: u64,
    action: Option<NoticeAction>,
    shown: Option<NoticeShow>,
}

/// 알림 창을 미리 만들어 둔다(시작할 때 한 번. 메뉴·단축키 처리 중에 창을 만들지 않게)
pub fn ensure_notice(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window("notice").is_some() {
        return Ok(());
    }
    WebviewWindowBuilder::new(app, "notice", WebviewUrl::App("notice".into()))
        .title("SnapTranslate 알림")
        .inner_size(NOTICE_WIDTH, NOTICE_HEIGHT)
        .decorations(false)
        .transparent(true)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .visible(false)
        .focused(false)
        // macOS: 앱이 활성화되지 않은 채로 떠도 한 번만 누르면 되게
        .accept_first_mouse(true)
        .build()
        .map(|window| float_everywhere(&window, false))
        .map_err(|e| e.to_string())
}

/// 화면 오른쪽 아래에 알림을 띄운다. 누르면 할 일은 마지막에 띄운 알림 것 하나만 기억한다
/// (다른 알림을 눌렀는데 앞 알림의 업데이트·페이지 열기가 실행되지 않게)
pub fn notify(app: &AppHandle, text: &str, kind: &str, timeout_ms: u64, action: Option<NoticeAction>) {
    static NOTICE_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = NOTICE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let (text, kind) = (text.to_string(), kind.to_string());
    let handle = app.clone();
    if app.get_webview_window("notice").is_some() {
        let _ = app.run_on_main_thread(move || notify_now(&handle, seq, text, kind, timeout_ms, action));
        return;
    }
    // 시작할 때 알림 창을 만들지 못했으면 메뉴·단축키 처리 밖(비동기 작업)에서 다시 만든 뒤 띄운다
    tauri::async_runtime::spawn(async move {
        if let Err(e) = ensure_notice(&handle) {
            debuglog::error("알림 창", &e);
        }
        let app = handle.clone();
        let _ = handle.run_on_main_thread(move || notify_now(&app, seq, text, kind, timeout_ms, action));
    });
}

fn notify_now(app: &AppHandle, seq: u64, text: String, kind: String, timeout_ms: u64, action: Option<NoticeAction>) {
    let Some(window) = app.get_webview_window("notice") else {
        debuglog::write("알림 창이 없어 알림을 띄우지 못함");
        return;
    };
    let payload = {
        let st = state(app);
        let mut slot = st.notice.lock().unwrap();
        // 더 나중에 요청한 알림이 이미 떴으면 이 알림은 버린다(창을 다시 만드느라 처리 순서가 바뀐 경우)
        if seq < slot.seq {
            return;
        }
        slot.seq = seq;
        slot.id += 1;
        slot.action = action;
        let payload = NoticeShow { id: slot.id, clickable: slot.action.is_some(), text, kind, timeout: timeout_ms };
        slot.shown = Some(payload.clone());
        payload
    };
    let _ = window.emit_to("notice", "notice-show", payload);
    // 주 모니터 작업 영역 오른쪽 아래
    if let (Ok(Some(m)), Some((width, height))) = (app.primary_monitor(), window_extent(&window)) {
        let wa = m.work_area();
        let area = Rect::from_physical(wa.position, wa.size, capture::physical_per_unit(m.scale_factor()));
        let _ = window.set_position(capture::window_position(area.right() - width - 12, area.bottom() - height - 12));
    }
    show_no_activate(&window);
}

/// 알림 창이 리스너를 단 뒤 부른다: 지금 떠 있는 알림
pub fn last_notice(app: &AppHandle) -> Option<NoticeShow> {
    state(app).notice.lock().unwrap().shown.clone()
}

/// 알림을 닫는다(그 사이 다른 알림이 떴으면 그 알림은 그대로 둔다)
pub fn dismiss_notice(app: &AppHandle, id: u64) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if take_notice(&handle, id).is_some() {
            hide_notice(&handle);
            return_focus(&handle, "notice");
        }
    });
}

/// 알림을 눌렀다(그 사이 다른 알림이 떴으면 무시한다)
pub fn notice_click(app: &AppHandle, id: u64) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(action) = take_notice(&handle, id) else { return };
        hide_notice(&handle);
        match action {
            Some(NoticeAction::OpenUrl(url)) => open_url(&handle, &url),
            Some(NoticeAction::InstallUpdate(version)) => {
                if let Err(e) = install_pending(&handle, &version) {
                    notify(&handle, &e, "info", 5000, None);
                }
            }
            #[cfg(target_os = "macos")]
            Some(NoticeAction::RequestScreenAccess) => request_screen_access(),
            // 다른 동작은 브라우저·시스템 설정을 앞으로 띄우므로, 할 일이 없는 알림만 되돌린다
            None => return_focus(&handle, "notice"),
        }
    });
}

/// id 가 지금 알림이면 그 알림을 끝내고 누르면 할 일을 꺼낸다(다른 알림이면 None)
fn take_notice(app: &AppHandle, id: u64) -> Option<Option<NoticeAction>> {
    let st = state(app);
    let mut slot = st.notice.lock().unwrap();
    if slot.id != id || slot.shown.is_none() {
        return None;
    }
    slot.shown = None;
    Some(slot.action.take())
}

fn hide_notice(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("notice") {
        hide_window(&w);
    }
}

/// 웹 주소만 연다(파일·프로그램 실행 방지). 알림·업데이트·명령 모두 여기를 거친다
pub fn open_url(app: &AppHandle, url: &str) {
    if let Err(e) = try_open_url(app, url) {
        debuglog::write(&e);
    }
}

/// 웹 주소를 기본 브라우저로 연다. 열지 못하면 이유와 주소를 담은 오류를 돌려준다(사용자가 직접 열 수 있게)
pub fn try_open_url(app: &AppHandle, url: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("웹 주소가 아니어서 열지 않았습니다.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| format!("브라우저를 열지 못했습니다({e}). 직접 여세요: {url}"))
}

// ---- 업데이트 ----

/// 업데이트 확인 순번(먼저 시작한 확인의 답이 늦게 와도 나중 확인의 결과를 덮지 않게)
static UPDATE_CHECK_SEQ: AtomicU64 = AtomicU64::new(0);
/// 마지막으로 반영한 확인 순번(pending_update 잠금 안에서만 읽고 쓴다)
static UPDATE_APPLIED: AtomicU64 = AtomicU64::new(0);

/// 서버에 새 버전을 묻고 결과를 기억한다(트레이·시작·설정 창 모두 여기를 거친다)
/// 통신 실패(checked=false)면 그 결과(실패 글)를 그대로 돌려준다. 서버 답이 더 나중 확인에 밀려 버려졌으면
/// 지금 기억하는 결과(새 버전 정보, 없으면 "새 버전 없음")를 돌려준다(버려진 답으로 알림·설치 단추를 만들지 않게)
pub async fn check_update(app: &AppHandle) -> UpdateResult {
    let seq = UPDATE_CHECK_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let result = crate::update::check().await;
    if !result.checked || remember_update(app, seq, &result) {
        return result;
    }
    let pending = state(app).pending_update.lock().unwrap().clone();
    pending.unwrap_or_else(|| UpdateResult { checked: true, message: "최신 버전입니다.".into(), ..Default::default() })
}

/// 서버 답을 기억한다. 새 버전이 있으면 그 정보를, 없으면(철회 등) 지운다. 메뉴 글도 바꾼다.
/// 더 나중에 시작한 확인의 서버 답을 이미 반영했으면 이 답은 버리고 false(통신 실패는 순번을 쓰지 않는다)
fn remember_update(app: &AppHandle, seq: u64, result: &UpdateResult) -> bool {
    let changed = {
        let st = state(app);
        let mut pending = st.pending_update.lock().unwrap();
        if seq < UPDATE_APPLIED.load(Ordering::SeqCst) {
            return false;
        }
        UPDATE_APPLIED.store(seq, Ordering::SeqCst);
        if result.available {
            *pending = Some(result.clone());
            true
        } else if result.checked && pending.is_some() {
            *pending = None;
            true
        } else {
            false
        }
    };
    if changed {
        crate::update_menu_texts(app);
    }
    true
}

/// 기억해 둔 새 버전(지금 유효한 확인 결과)이 있으면 알리고, 알림을 누르면 설치한다
/// (자동 설치 파일이 없으면 내려받기 화면을 연다). 알릴 것이 없으면 false
pub fn offer_pending(app: &AppHandle) -> bool {
    let pending = state(app).pending_update.lock().unwrap().clone();
    let Some(update) = pending else { return false };
    if update.download_url.is_empty() {
        // 누를 때 다시 기억해 둔 버전과 맞춰 본다(그 사이 철회·교체됐으면 옛 주소를 열지 않게. install_pending 이 주소를 연다)
        notify(
            app,
            &format!("{} 이 알림을 누르면 내려받기 화면을 엽니다.", update.message),
            "update",
            10000,
            Some(NoticeAction::InstallUpdate(update.latest_version)),
        );
    } else {
        notify(
            app,
            &format!("{} (현재 {})\n이 알림을 누르면 내려받아 설치한 뒤 다시 시작합니다. 설정은 그대로 유지됩니다.", update.message, crate::app_info::VERSION),
            "update",
            10000,
            Some(NoticeAction::InstallUpdate(update.latest_version)),
        );
    }
    true
}

/// 앱이 직접 확인해 기억해 둔 새 버전을 설치한다. 그 사이 다시 확인해 버전이 바뀌었거나(철회 등) 없어졌으면 하지 않는다.
/// 자동 설치 파일이 없으면 내려받기 화면을 연다
pub fn install_pending(app: &AppHandle, version: &str) -> Result<(), String> {
    let pending = state(app).pending_update.lock().unwrap().clone();
    let Some(pending) = pending.filter(|p| p.latest_version == version) else {
        return Err("새 버전 정보가 바뀌었습니다. 업데이트 확인을 다시 누르세요.".into());
    };
    if pending.download_url.is_empty() {
        // 열지 못했으면 알림·설정 화면에 이유와 주소를 보인다
        try_open_url(app, &pending.url)
    } else {
        install_update(app, pending)
    }
}

/// 업데이트 상태(종료 요청과 다시 시작 결정이 엇갈리지 않게 한 값으로 바꾼다)
const UPDATE_IDLE: u8 = 0;
/// 내려받거나 설치하는 중
const UPDATE_INSTALLING: u8 = 1;
/// 설치 중에 트레이의 종료를 눌렀다(설치·되돌리기가 끝나면 새 프로그램을 띄우지 않고 끝낸다)
const UPDATE_QUIT_REQUESTED: u8 = 2;
/// 설치를 마치고 새 프로그램을 띄우기로 정했다
const UPDATE_RESTARTING: u8 = 3;
static UPDATE_STATE: AtomicU8 = AtomicU8::new(UPDATE_IDLE);

/// 트레이의 종료. 업데이트가 파일을 바꾸는 중에 끝나면 실행 파일이 없거나 덜 복사된 채 남을 수 있으므로
/// 설치 중이면 설치(실패면 되돌리기)가 끝난 뒤 끝낸다(새 프로그램은 띄우지 않는다)
pub fn quit(app: &AppHandle) {
    match UPDATE_STATE.compare_exchange(UPDATE_INSTALLING, UPDATE_QUIT_REQUESTED, Ordering::SeqCst, Ordering::SeqCst) {
        Ok(_) | Err(UPDATE_QUIT_REQUESTED) => {
            notify(app, "업데이트 설치가 끝나면 종료합니다.", "info", 5000, None);
        }
        // 설치가 없거나, 이미 새 프로그램을 띄우기로 정했으면(곧 끝난다) 바로 끝낸다
        Err(_) => app.exit(0),
    }
}

/// 내려받아 설치한 뒤 다시 시작한다. 이미 설치 중이면 그 요청에만 오류를 돌려준다
/// (진행 중인 설치의 완료·실패 표시는 그 설치를 시작한 작업만 보낸다)
fn install_update(app: &AppHandle, update: UpdateResult) -> Result<(), String> {
    struct Running(AppHandle);
    impl Drop for Running {
        fn drop(&mut self) {
            // 설치 중에 종료를 눌렀으면(실패·되돌리기 뒤 포함) 이제 끝낸다
            if UPDATE_STATE.swap(UPDATE_IDLE, Ordering::SeqCst) == UPDATE_QUIT_REQUESTED {
                self.0.exit(0);
            }
        }
    }
    if UPDATE_STATE.compare_exchange(UPDATE_IDLE, UPDATE_INSTALLING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("이미 업데이트하는 중입니다.".into());
    }
    let running = Running(app.clone());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _running = running;
        let progress = {
            let app = app.clone();
            move |text: String| {
                let _ = app.emit("update-progress", text.clone());
                notify(&app, &text, "update", 0, None);
            }
        };
        match crate::update::install(&update, &progress).await {
            Ok(installed) => {
                // 설치 중에 종료를 눌렀으면 새 프로그램을 띄우지 않는다(Running 이 끝낼 때 종료한다)
                if UPDATE_STATE.compare_exchange(UPDATE_INSTALLING, UPDATE_RESTARTING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
                    progress("업데이트를 설치했습니다. 다음에 실행하면 새 버전으로 시작합니다.".into());
                    return;
                }
                progress("다시 시작하는 중…".into());
                match crate::update::launch_new() {
                    Ok(()) => app.exit(0),
                    Err(e) => {
                        // 새 실행 파일을 띄우지 못했으면(손상 등) 원래 파일로 되돌린다(지금 프로그램은 계속 쓸 수 있다).
                        // 되돌리는 동안 종료를 누르면 되돌린 뒤 끝나도록 먼저 설치 중 상태로 돌린다
                        UPDATE_STATE.store(UPDATE_INSTALLING, Ordering::SeqCst);
                        installed.rollback();
                        let text = format!("새 버전을 시작하지 못해 원래 버전으로 되돌렸습니다: {e}");
                        // 설정 창도 진행 중 표시를 끝내게 실패 글로 보낸다
                        let _ = app.emit("update-progress", format!("업데이트 실패: {text}"));
                        notify(&app, &text, "error", 0, None);
                    }
                }
            }
            Err(e) => {
                debuglog::error("업데이트", &e);
                let _ = app.emit("update-progress", format!("업데이트 실패: {e}"));
                notify(
                    &app,
                    &format!("업데이트에 실패했습니다: {e}\n이 알림을 누르면 내려받기 화면을 엽니다."),
                    "error",
                    15000,
                    Some(NoticeAction::OpenUrl(update.url.clone())),
                );
            }
        }
    });
    Ok(())
}

// ---- 설정·기록 창 ----

/// 설정 창을 띄운다(이미 떠 있으면 앞으로). 떠 있는 동안 단축키를 풀어 새 키를 누를 수 있게 한다
pub fn open_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let st = state(app);
    // 이미 만드는 중이면(메뉴를 빠르게 두 번 누름) 그대로 둔다
    if st.settings_open.swap(true, Ordering::SeqCst) {
        return;
    }
    // 결과 창은 설정 창이 떠 있는 동안 자동으로 닫지 않는다
    let _ = app.emit("settings-open", true);
    crate::unregister_hotkeys(app);
    let built = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings".into()))
        .title("SnapTranslate 설정")
        .inner_size(900.0, 680.0)
        .min_inner_size(720.0, 520.0)
        .center()
        .build();
    if let Err(e) = built {
        debuglog::error("설정 창", &e);
        native_alert(&format!("설정 창을 열지 못했습니다: {e}"));
        settings_closed(app);
    }
}

/// 화면(웹뷰) 창을 만들지 못했을 때 운영체제 기본 대화 상자로 알린다(알림 창도 웹뷰라 쓸 수 없으므로).
/// Windows 는 WebView2 런타임이 없거나 깨졌을 때가 대부분이다. Linux 는 진단 기록만 남긴다
pub fn native_alert(message: &str) {
    debuglog::write(message);
    #[cfg(windows)]
    {
        let text = format!(
            "{message}\n\nMicrosoft Edge WebView2 런타임이 설치돼 있는지 확인하세요.\nhttps://developer.microsoft.com/microsoft-edge/webview2/"
        );
        // 대화 상자가 떠 있는 동안 트레이·메뉴 처리가 멈추지 않게 따로 띄운다
        std::thread::spawn(move || {
            use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
            use windows::core::HSTRING;
            unsafe {
                let _ = MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("SnapTranslate"), MB_OK | MB_ICONWARNING);
            }
        });
    }
    #[cfg(target_os = "macos")]
    crate::macos::alert(message);
}

/// 설정 창이 닫혔다: 단축키를 다시 걸고, 받고 있던 PaddleOCR 모델 내려받기를 멈춘다(1.x 와 같이 창을 닫으면 취소)
pub fn settings_closed(app: &AppHandle) {
    let st = state(app);
    if let Some(cancel) = st.paddle_cancel.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
    st.settings_open.store(false, Ordering::SeqCst);
    let _ = app.emit("settings-open", false);
    crate::register_hotkeys(app, true);
}

pub fn open_history(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("history") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    if let Err(e) = WebviewWindowBuilder::new(app, "history", WebviewUrl::App("history".into()))
        .title("SnapTranslate 번역 기록")
        .inner_size(820.0, 560.0)
        .min_inner_size(560.0, 360.0)
        .center()
        .build()
    {
        debuglog::error("기록 창", &e);
    }
}
