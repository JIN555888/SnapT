//! SnapTranslate 2.x: 트레이에 머물며 단축키로 화면 영역을 찍어 글자를 읽고 번역한다.

mod app_info;
mod capture;
mod commands;
mod config;
mod debuglog;
mod flow;
mod history;
mod hotkey;
mod lang;
#[cfg(target_os = "macos")]
mod macos;
mod ocr;
mod ocr_install;
mod selftest;
mod translate;
mod update;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WindowEvent, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use flow::{AppState, NoticeAction, notify, state};

/// 트레이 메뉴 중 글이 바뀌는 항목
#[derive(Clone)]
struct TrayItems {
    capture: MenuItem<Wry>,
    repeat: MenuItem<Wry>,
    clipboard: MenuItem<Wry>,
    update: MenuItem<Wry>,
}

static TRAY_ITEMS: Mutex<Option<TrayItems>> = Mutex::new(None);

/// 지금 걸어 둔 단축키(캡처·다시 번역·복사한 글, Esc)
static REGISTERED: Mutex<Vec<Shortcut>> = Mutex::new(Vec::new());
static ESCAPE: Mutex<Option<Shortcut>> = Mutex::new(None);

#[derive(Clone, Copy)]
enum HotkeyAction {
    Capture,
    Repeat,
    Clipboard,
}

/// 설정의 단축키를 건다. 실패한 것이 있으면(형식 오류, 다른 프로그램이 사용 중) 알림으로 알려 준다
pub(crate) fn register_hotkeys(app: &AppHandle, notify_failures: bool) -> Vec<String> {
    unregister_hotkeys(app);
    let cfg = flow::config(app);
    let mut failed = Vec::new();
    let mut registered = Vec::new();
    for (text, action, required) in [
        (cfg.hotkey.clone(), HotkeyAction::Capture, true),
        (cfg.repeat_hotkey.clone(), HotkeyAction::Repeat, false),
        (cfg.clipboard_hotkey.clone(), HotkeyAction::Clipboard, false),
    ] {
        if text.trim().is_empty() && !required {
            continue;
        }
        let ok = hotkey::to_shortcut(&text).is_some_and(|shortcut| {
            let result = app.global_shortcut().on_shortcut(shortcut, move |app, _, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                match action {
                    HotkeyAction::Capture => flow::start_capture(app),
                    HotkeyAction::Repeat => flow::repeat_capture(app),
                    HotkeyAction::Clipboard => flow::translate_clipboard(app),
                }
            });
            if result.is_ok() {
                registered.push(shortcut);
            }
            result.is_ok()
        });
        debuglog::write(&format!("단축키 {} 등록 {}", text, if ok { "성공" } else { "실패" }));
        if !ok {
            failed.push(text);
        }
    }
    *REGISTERED.lock().unwrap() = registered;
    update_menu_texts(app);
    if notify_failures && !failed.is_empty() {
        let reason = if failed.iter().any(|text| hotkey::is_unusable_key(text)) {
            "F21~F24, Pause, Scroll Lock 키는 macOS 에서 쓸 수 없습니다."
        } else {
            "다른 프로그램이 쓰고 있거나 형식이 잘못됐습니다."
        };
        notify(app, &format!("단축키 {} 등록 실패. {reason} 설정에서 다른 조합을 고르세요.", failed.join(", ")), "warning", 6000, None);
    }
    failed
}

pub(crate) fn unregister_hotkeys(app: &AppHandle) {
    for shortcut in REGISTERED.lock().unwrap().drain(..) {
        let _ = app.global_shortcut().unregister(shortcut);
    }
}

/// Esc 를 잠시 전역 단축키로 건다(포커스 없이 떠 있는 선택 화면을 취소할 수 있게)
pub(crate) fn register_escape(app: &AppHandle) {
    let Some(shortcut) = hotkey::to_shortcut("Escape") else { return };
    let ok = app
        .global_shortcut()
        .on_shortcut(shortcut, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                flow::finish_pick(app, None, None);
            }
        })
        .is_ok();
    if ok {
        *ESCAPE.lock().unwrap() = Some(shortcut);
    }
}

pub(crate) fn unregister_escape(app: &AppHandle) {
    if let Some(shortcut) = ESCAPE.lock().unwrap().take() {
        let _ = app.global_shortcut().unregister(shortcut);
    }
}

/// 트레이 메뉴 글에 단축키를 같이 보인다
pub(crate) fn update_menu_texts(app: &AppHandle) {
    let cfg = flow::config(app);
    let with_key = |name: &str, key: &str| if key.trim().is_empty() { name.to_string() } else { format!("{name} ({key})") };
    // 잠금은 메뉴 항목을 복사하는 동안만 쥔다(메뉴 글 바꾸기는 UI 스레드를 기다리므로 잠금을 쥔 채 하면 엉킨다)
    let items = TRAY_ITEMS.lock().unwrap().clone();
    if let Some(items) = items {
        let _ = items.capture.set_text(with_key("영역 캡처 번역", &cfg.hotkey));
        let _ = items.repeat.set_text(with_key("같은 영역 다시 번역", &cfg.repeat_hotkey));
        let _ = items.clipboard.set_text(with_key("복사한 글 번역", &cfg.clipboard_hotkey));
        let pending = state(app).pending_update.lock().unwrap().clone();
        let _ = items.update.set_text(match pending {
            Some(u) => format!("업데이트 ({})…", u.latest_version),
            None => "업데이트 확인".to_string(),
        });
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(format!("SnapTranslate ({})", cfg.hotkey)));
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let capture = MenuItem::with_id(app, "capture", "영역 캡처 번역", true, None::<&str>)?;
    let repeat = MenuItem::with_id(app, "repeat", "같은 영역 다시 번역", true, None::<&str>)?;
    let clipboard = MenuItem::with_id(app, "clipboard", "복사한 글 번역", true, None::<&str>)?;
    let history = MenuItem::with_id(app, "history", "번역 기록…", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "설정…", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "업데이트 확인", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&capture, &repeat, &clipboard, &history, &settings, &update, &separator, &quit])?;
    *TRAY_ITEMS.lock().unwrap() = Some(TrayItems { capture, repeat, clipboard, update });

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("SnapTranslate")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "capture" => flow::start_capture(app),
            "repeat" => flow::repeat_capture(app),
            "clipboard" => flow::translate_clipboard(app),
            // 창을 만드는 일은 메뉴 처리 밖에서 한다(Windows 에서 창 만들기가 메뉴 처리와 엉켜 멈추지 않게)
            "history" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { flow::open_history(&app) });
            }
            "settings" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { flow::open_settings(&app) });
            }
            "update" => check_update_from_menu(app),
            "quit" => flow::quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 아이콘을 두 번 누르면(macOS·Linux 는 한 번) 캡처를 시작한다
            let start = match event {
                TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => cfg!(windows),
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => !cfg!(windows),
                _ => false,
            };
            if start {
                flow::start_capture(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 트레이 메뉴의 "업데이트 확인": 누를 때마다 서버에 다시 물어(그 사이 철회된 버전을 권하지 않게)
/// 새 버전이 있으면 설치할지 알림으로 묻고, 없으면 결과만 알려 준다
fn check_update_from_menu(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = flow::check_update(&app).await;
        // 확인에 실패했으면 실패를 알린다. 성공했으면 지금 기억된(가장 나중 확인의) 새 버전을 알리고,
        // 기억된 새 버전이 없으면(이 답 뒤의 확인이 철회 등으로 지움) 이 답의 "새 버전 있음" 글 대신 "최신 버전"을 알린다
        let message = if !result.checked {
            Some(result.message)
        } else if flow::offer_pending(&app) {
            None
        } else if result.available {
            Some("최신 버전입니다.".to_string())
        } else {
            Some(result.message)
        };
        if let Some(message) = message {
            notify(&app, &format!("{message}\n(현재 {})", app_info::VERSION), "info", 5000, None);
        }
    });
}

/// 시작할 때 한 번 새 버전을 확인하고, 있으면 알림으로 알려 준다(없거나 실패하면 조용히 넘어간다)
fn check_update_on_start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = flow::check_update(&app).await;
        debuglog::write(&format!("시작 시 업데이트 확인: {} (최신 {})", result.message, result.latest_version));
        if result.checked {
            flow::offer_pending(&app);
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Wayland 는 창이 스스로 자리를 정할 수 없어 모니터마다 선택 화면을 덮을 수 없고 전역 단축키도 막힌다.
    // 사용자가 따로 정하지 않았으면 XWayland(X11)로 띄우고, 없으면 Wayland 로 넘어가게 한다.
    // 스레드를 만들기 전(프로그램 맨 처음)에 바꿔야 안전하다
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        // SAFETY: run() 첫 줄이라 아직 다른 스레드가 없다
        unsafe { std::env::set_var("GDK_BACKEND", "x11,wayland") };
    }
    let args: Vec<String> = std::env::args().collect();
    // 화면 없이 글자 인식·번역 경로를 확인하는 점검 모드
    if args.len() >= 4 && args[1] == "--ocr-test" {
        std::process::exit(selftest::run_ocr_test(&args[2], &args[3]));
    }
    // 업데이트 직후 새로 띄워진 경우: 이전 프로그램이 완전히 끝날 때까지 기다린다(중복 실행으로 오해하지 않게)
    let after_update = args.get(1).map(String::as_str) == Some("--after-update");
    if after_update {
        if let Some(pid) = args.get(2).and_then(|p| p.parse::<u32>().ok()) {
            update::wait_for_old_process(pid);
        }
    }

    // 처리하지 못한 오류는 기록 파일에 남긴다(신고할 때 그 파일을 보내면 된다)
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        debuglog::crash(&place, &message);
    }));

    let (config, config_error) = config::AppConfig::load();
    debuglog::set_enabled(config.debug_log, Some(&config));
    debuglog::write("프로그램 시작");
    if let Some(e) = &config_error {
        debuglog::write(&format!("config.json 읽기 실패, 기본값 사용: {e}"));
    }
    // 1.x 가 띄운 업데이트 직후인지(2.x 는 표시 인자를 붙인다)
    let from_v1 = after_update && !args.iter().any(|a| a == update::FROM_V2_ARG);

    let app_state = AppState { config: Mutex::new(config), ..Default::default() };

    let app = tauri::Builder::default()
        // 중복 실행 방지: 두 번째로 띄우면 이미 실행 중이라고 알려 주고 끝낸다
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let icon = if cfg!(target_os = "macos") { "메뉴 막대 아이콘" } else { "트레이 아이콘" };
            notify(app, &format!("SnapTranslate 가 이미 실행 중입니다. {icon}을 확인하세요."), "info", 4000, None);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .manage(app_state)
        // 선택 화면 배경: snapshot://localhost/<모니터 번호>?t=<선택 번호> 로 그 모니터를 찍은 그림(BMP)을 준다.
        // 그 모니터의 선택 화면 창이 지금 선택 중에 요청한 것만 준다(다른 창·지난 선택 주소로 화면 전체를 받아 가지 않게)
        .register_asynchronous_uri_scheme_protocol("snapshot", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let webview = ctx.webview_label().to_string();
            let index: Option<usize> = request.uri().path().trim_start_matches('/').split('/').next().and_then(|s| s.parse().ok());
            let token: Option<u64> =
                request.uri().query().and_then(|q| q.split('&').find_map(|p| p.strip_prefix("t=")).and_then(|t| t.parse().ok()));
            std::thread::spawn(move || {
                let bytes = index.zip(token).and_then(|(i, t)| flow::snapshot_for(&app, &webview, i, t));
                let response = match bytes {
                    Some(b) => tauri::http::Response::builder().header("Content-Type", "image/bmp").header("Cache-Control", "no-store").body(b),
                    None => tauri::http::Response::builder().status(404).body(Vec::new()),
                };
                if let Ok(r) = response {
                    responder.respond(r);
                }
            });
        })
        .invoke_handler(commands::handler())
        .setup(move |app| {
            let handle = app.handle().clone();
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                macos::watch_front_app();
            }
            build_tray(&handle)?;
            // 업데이트가 남긴 옛 파일은 새 버전이 트레이까지 띄운 뒤에 지운다(시작하다 실패하면 옛 파일로 되돌릴 수 있게)
            update::cleanup_old_files(from_v1);
            // 알림 창은 미리 만들어 둔다(메뉴·단축키 처리 중에 창을 만들지 않게)
            if let Err(e) = flow::ensure_notice(&handle) {
                debuglog::error("알림 창 준비", &e);
                flow::native_alert(&format!("화면 창을 만들지 못했습니다: {e}"));
            }

            let cfg = flow::config(&handle);
            let mut warned = false;
            if let Some(e) = &config_error {
                notify(&handle, &format!("config.json 을 읽지 못해 기본값으로 실행합니다: {e}"), "warning", 6000, None);
                warned = true;
                register_hotkeys(&handle, false);
            } else if !register_hotkeys(&handle, true).is_empty() {
                warned = true;
            } else if cfg.show_startup_notice {
                // 시작 안내는 설정에서 켠 경우에만 보인다. 위의 실패 경고는 설정과 관계없이 항상 보인다
                notify(&handle, &format!("{} 를 누르고 마우스로 영역을 끌어 선택하세요.", cfg.hotkey), "info", 3000, None);
            }

            if after_update {
                // 시작할 때 경고를 띄웠으면 그 경고를 덮지 않게 바뀐 점 알림은 띄우지 않는다
                if !warned {
                    let url = format!("{}/releases/tag/v{}", app_info::repo_url(), app_info::VERSION);
                    notify(
                        &handle,
                        &format!("{} 버전으로 업데이트했습니다. 이 알림을 누르면 바뀐 점을 봅니다.", app_info::VERSION),
                        "update",
                        8000,
                        Some(NoticeAction::OpenUrl(url)),
                    );
                }
            } else if cfg.check_update_on_start {
                check_update_on_start(&handle);
            }

            // 선택 화면 창을 미리 만들어 둔다(처음 단축키를 눌렀을 때 늦지 않게)
            let count = xcap::Monitor::all().map(|m| m.len()).unwrap_or(1).max(1);
            if let Err(e) = flow::ensure_overlays(&handle, count) {
                debuglog::error("선택 화면 준비", &e);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // 선택 화면을 Alt+F4 등으로 닫으면 창을 없애지 않고 선택을 취소한다(1.x 와 같이 닫기 = 취소)
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label().starts_with("overlay-") {
                    api.prevent_close();
                    flow::finish_pick(window.app_handle(), None, None);
                    return;
                }
                // 결과 창을 Alt+F4 등으로 닫으면 화면의 닫기와 같은 길로 닫는다(막 바꾼 크기·위치를 저장한 뒤 닫게)
                if window.label().starts_with("result-") {
                    api.prevent_close();
                    flow::request_result_close(window.app_handle(), window.label());
                    return;
                }
                // 알림 창은 미리 만들어 두고 다시 쓰므로 닫지 않고 숨긴다
                if window.label() == "notice" {
                    api.prevent_close();
                    let _ = window.hide();
                    flow::return_focus(window.app_handle(), "notice");
                    return;
                }
            }
            if let WindowEvent::Destroyed = event {
                let app = window.app_handle();
                let label = window.label();
                if label == "settings" {
                    flow::settings_closed(app);
                } else if label.starts_with("result-") {
                    flow::forget_window(app, label);
                } else if label.starts_with("overlay-") {
                    // 선택 화면 창이 사라지면(화면 프로세스 오류 등) 그 선택은 끝낼 수 없으므로 취소한다(단축키가 계속 막히지 않게)
                    flow::finish_pick(app, None, None);
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("SnapTranslate 를 시작하지 못했습니다");

    app.run(|app, event| {
        // Finder·Launchpad 에서 앱을 다시 열었다. Dock 아이콘이 없어 보이는 것이 없으므로 설정 창을 연다
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = &event {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { flow::open_settings(&app) });
        }
        // 창을 모두 닫아도 트레이에 남는다(트레이 메뉴의 "종료"로만 끝낸다)
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        let _ = app;
    });
}
