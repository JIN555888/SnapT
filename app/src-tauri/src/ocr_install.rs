//! Windows 의 글자 인식(OCR) 언어 기능을 설치한다.
//! 설치에는 관리자 권한이 필요하므로, 권한 상승 창(UAC)을 띄워 PowerShell 로 Windows 기능 추가 명령을 실행한다.

use serde::Serialize;

/// 설치를 제공하는 언어. check 는 이미 설치됐는지 확인할 때 쓰는 코드, capability 는 Windows 기능 이름의 언어 부분
#[derive(Clone, Copy, Serialize)]
pub struct InstallLanguage {
    pub check: &'static str,
    pub capability: &'static str,
    pub name: &'static str,
}

pub const LANGUAGES: [InstallLanguage; 7] = [
    InstallLanguage { check: "zh-CN", capability: "zh-CN", name: "중국어(간체)" },
    InstallLanguage { check: "zh-TW", capability: "zh-TW", name: "중국어(번체)" },
    InstallLanguage { check: "ja", capability: "ja-JP", name: "일본어" },
    InstallLanguage { check: "ru", capability: "ru-RU", name: "러시아어" },
    InstallLanguage { check: "es", capability: "es-ES", name: "스페인어" },
    InstallLanguage { check: "fr", capability: "fr-FR", name: "프랑스어" },
    InstallLanguage { check: "de", capability: "de-DE", name: "독일어" },
];

/// 관리자 권한 PowerShell 창을 띄워 설치하고, 그 창이 닫힐 때까지 기다린다(막히는 호출).
/// 사용자가 권한 상승을 거절하면 Ok(false)
#[cfg(windows)]
pub fn run(capability: &str) -> Result<bool, String> {
    use base64::Engine;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR};

    // 목록의 고정 값만 받는다(작은따옴표 문자열 안에 넣으므로)
    let Some(language) = LANGUAGES.iter().find(|l| l.capability == capability) else {
        return Err("설치할 수 없는 언어입니다.".into());
    };
    let script = format!(
        "$n = 'Language.OCR~~~{}~0.0.1.0'\n\
         Write-Host '{} 글자 인식 기능을 설치합니다. 인터넷에서 내려받으므로 잠시 걸릴 수 있습니다...'\n\
         try {{\n\
         \x20 Add-WindowsCapability -Online -Name $n -ErrorAction Stop | Out-Null\n\
         \x20 Write-Host '설치 완료. SnapTranslate 를 다시 시작하면 사용할 수 있습니다.' -ForegroundColor Green\n\
         }} catch {{\n\
         \x20 Write-Host ('설치 실패: ' + $_.Exception.Message) -ForegroundColor Red\n\
         }}\n\
         Read-Host '엔터 키를 누르면 이 창이 닫힙니다'\n",
        language.capability, language.name
    );
    // 따옴표·한글이 깨지지 않게 명령을 UTF-16 base64 로 넘긴다
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    let verb = HSTRING::from("runas"); // 관리자 권한으로 실행(UAC 확인 창이 뜬다)
    // 관리자 권한으로 띄우므로 이름만 주지 않고 시스템 폴더의 PowerShell 을 절대 경로로 지정한다
    let file = HSTRING::from(system_powershell()?);
    let params = HSTRING::from(format!("-NoProfile -ExecutionPolicy Bypass -EncodedCommand {encoded}"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info).is_err() {
            // 사용자가 권한 상승을 취소했다
            return Ok(false);
        }
        if !info.hProcess.is_invalid() {
            WaitForSingleObject(info.hProcess, INFINITE);
            let _ = CloseHandle(info.hProcess);
        }
    }
    Ok(true)
}

/// 시스템 폴더(System32)의 Windows PowerShell 경로
#[cfg(windows)]
fn system_powershell() -> Result<String, String> {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buffer = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err("시스템 폴더를 찾지 못했습니다.".into());
    }
    let system = String::from_utf16_lossy(&buffer[..len]);
    Ok(format!("{system}\\WindowsPowerShell\\v1.0\\powershell.exe"))
}

#[cfg(not(windows))]
pub fn run(_capability: &str) -> Result<bool, String> {
    Err("이 운영체제에서는 글자 인식 언어를 설치하지 않습니다.".into())
}
