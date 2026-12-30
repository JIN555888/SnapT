//! macOS 전용: 화면 기록 권한, 창을 포커스 없이 모든 Space 에 띄우기, 쓰던 앱으로 되돌리기, 기본 대화 상자.

use std::ptr::NonNull;
use std::sync::atomic::{AtomicI32, Ordering};

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, available};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWorkspace,
    NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_core_foundation::{CFString, CFUserNotification, kCFUserNotificationCautionAlertLevel};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::NSNotification;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::debuglog;

/// 시스템 설정의 개인정보 보호 > 화면 기록
const SCREEN_ACCESS_SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

// ---- 화면 기록 권한 ----

pub fn screen_access_granted() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// 허용 창은 처음 한 번만 뜬다. 요청해야 시스템 설정의 목록에 이 앱이 나타나므로 설정을 열기 전에 항상 요청한다.
/// 여는 주소는 위의 상수뿐이라 웹 주소만 여는 flow::open_url 을 거치지 않는다
pub fn request_screen_access() {
    CGRequestScreenCaptureAccess();
    if let Err(e) = tauri_plugin_opener::open_url(SCREEN_ACCESS_SETTINGS, None::<&str>) {
        debuglog::error("시스템 설정 열기", &e);
    }
}

// ---- 창 ----

/// NSWindow 는 메인 스레드에서만 다룰 수 있다. 메인 스레드에서 부르면 바로, 아니면 앞서 보낸 창 요청 다음에 실행된다
fn with_ns_window(window: &WebviewWindow, f: impl FnOnce(&NSWindow) + Send + 'static) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(pointer) = target.ns_window() else { return };
        // SAFETY: target 이 살아 있는 동안 유효한 NSWindow 포인터이고, 메인 스레드에서만 쓴다
        if let Some(ns_window) = unsafe { pointer.cast::<NSWindow>().as_ref() } {
            f(ns_window);
        }
    });
}

/// 앱을 활성화하지 않고 맨 앞에 보인다(Tauri 의 show 는 키 창으로 만들어 포커스를 가져온다)
pub fn show_no_activate(window: &WebviewWindow) {
    with_ns_window(window, |w| w.orderFrontRegardless());
}

/// 모든 Space 와 다른 앱의 전체 화면 위에 뜨게 한다. cover_menu_bar 면 메뉴 막대·Dock 보다 위에 둔다
pub fn float_everywhere(window: &WebviewWindow, cover_menu_bar: bool) {
    with_ns_window(window, move |w| {
        w.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle,
        );
        if cover_menu_bar {
            w.setLevel(NSScreenSaverWindowLevel);
        }
    });
}

// ---- 쓰던 앱의 포커스 ----

/// 마지막으로 맨 앞이던 다른 앱의 프로세스 번호(없으면 0). 이 앱이 맨 앞이 돼도 지우지 않는다
static LAST_APP: AtomicI32 = AtomicI32::new(0);

/// 이 앱이 아니면 기억하고 프로세스 번호를 돌려준다
fn remember(app: &NSRunningApplication) -> Option<i32> {
    let pid = app.processIdentifier();
    if pid <= 0 || pid as u32 == std::process::id() {
        return None;
    }
    LAST_APP.store(pid, Ordering::SeqCst);
    Some(pid)
}

/// 지금 맨 앞에 있는 앱의 프로세스 번호(이 앱이면 None)
pub fn front_app() -> Option<i32> {
    remember(&*NSWorkspace::sharedWorkspace().frontmostApplication()?)
}

/// 맨 앞 앱이 바뀔 때마다 기억한다(결과 창이 떠 있는 동안 사용자가 앱을 바꿔도 그 앱으로 되돌리게). 시작할 때 한 번 부른다
pub fn watch_front_app() {
    front_app();
    let block = RcBlock::new(|notification: NonNull<NSNotification>| {
        // SAFETY: 알림 객체는 이 호출 동안 유효하고, 키는 AppKit 의 상수다
        let (info, key): (_, &AnyObject) = unsafe { (notification.as_ref().userInfo(), NSWorkspaceApplicationKey) };
        if let Some(Ok(app)) = info.and_then(|i| i.objectForKey(key)).map(|a| a.downcast::<NSRunningApplication>()) {
            remember(&app);
        }
    });
    // SAFETY: 블록은 잡아 둔 값이 없어 어느 스레드에서 불려도 된다. 끝날 때까지 받으므로 돌려받은 관찰자는 풀지 않는다
    unsafe {
        NSWorkspace::sharedWorkspace().notificationCenter().addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidActivateApplicationNotification),
            None,
            None,
            &block,
        );
    }
}

/// 선택 창을 눌러 이 앱이 활성화됐으면 쓰던 앱을 다시 활성화한다
pub fn restore_front_app(app: &AppHandle, pid: i32) {
    let _ = app.run_on_main_thread(move || activate(pid));
}

/// 이 앱에 보이는 창이 남아 있지 않으면 마지막으로 쓰던 앱을 다시 활성화한다. closing 은 방금 닫은 창의 이름.
/// 알림 창은 키 입력을 받을 일이 없어 떠 있어도 세지 않는다
pub fn restore_last_app(app: &AppHandle, closing: &str) {
    let handle = app.clone();
    let closing = closing.to_string();
    let _ = app.run_on_main_thread(move || {
        let in_use = handle
            .webview_windows()
            .iter()
            .any(|(label, w)| *label != closing && label != "notice" && w.is_visible().unwrap_or(false));
        if !in_use {
            activate(LAST_APP.load(Ordering::SeqCst));
        }
    });
}

/// 이 앱이 활성 상태일 때만 그 앱으로 넘긴다. 그 앱이 이미 끝났으면 아무것도 하지 않는다
fn activate(pid: i32) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let this = NSApplication::sharedApplication(mtm);
    if pid <= 0 || !this.isActive() {
        return;
    }
    let Some(previous) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else { return };
    let options = NSApplicationActivationOptions::empty();
    // macOS 14 부터는 활성 앱이 넘겨주어야 다른 앱이 활성화된다
    let sent = if available!(macos = 14.0) {
        this.yieldActivationToApplication(&previous);
        previous.activateFromApplication_options(&NSRunningApplication::currentApplication(), options)
    } else {
        previous.activateWithOptions(options)
    };
    if !sent {
        debuglog::write("쓰던 앱으로 포커스를 되돌리지 못함");
    }
}

// ---- 대화 상자 ----

/// 운영체제 기본 대화 상자. 닫을 때까지 기다리는 호출이라 따로 띄운다
pub fn alert(message: &str) {
    let message = message.to_string();
    std::thread::spawn(move || {
        CFUserNotification::display_notice(
            0.0,
            kCFUserNotificationCautionAlertLevel,
            None,
            None,
            None,
            Some(&CFString::from_str("SnapTranslate")),
            Some(&CFString::from_str(&message)),
            None,
        );
    });
}
