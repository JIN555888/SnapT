//! 단축키 글("Ctrl+Alt+T", "Win+Shift+Q", "Ctrl+F9")을 전역 단축키로 바꾼다.
//! 1.x 는 WinForms Keys 이름(D1, NumPad1, Oemtilde 등)을 썼으므로 그 이름도 읽는다.

use tauri_plugin_global_shortcut::Shortcut;

/// 수식 키 이름(설정에 적는 이름)
const CTRL: &str = "Ctrl";
const ALT: &str = "Alt";
const SHIFT: &str = "Shift";
/// Windows 키. macOS 에서는 Cmd 로 적는다
const WIN: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Win" };

struct Parsed {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    /// global-hotkey 가 읽는 키 이름(예: KeyQ, Digit1, F9)
    code: String,
    /// 설정에 적는 키 이름(예: Q, 1, F9)
    label: String,
}

fn parse(text: &str) -> Option<Parsed> {
    let mut p = Parsed { ctrl: false, alt: false, shift: false, win: false, code: String::new(), label: String::new() };
    for raw in text.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match raw.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => p.ctrl = true,
            "alt" | "option" => p.alt = true,
            "shift" => p.shift = true,
            "win" | "windows" | "cmd" | "command" | "super" | "meta" => p.win = true,
            _ => {
                // 키는 하나만
                if !p.code.is_empty() {
                    return None;
                }
                let (code, label) = key_code(raw)?;
                p.code = code;
                p.label = label;
            }
        }
    }
    if p.code.is_empty() { None } else { Some(p) }
}

/// 키 이름을 (global-hotkey 이름, 설정에 적는 이름) 으로 바꾼다
fn key_code(raw: &str) -> Option<(String, String)> {
    let lower = raw.to_ascii_lowercase();
    let chars: Vec<char> = raw.chars().collect();
    // 글자 한 개: A~Z, 0~9
    if chars.len() == 1 {
        let c = chars[0].to_ascii_uppercase();
        if c.is_ascii_uppercase() {
            return Some((format!("Key{c}"), c.to_string()));
        }
        if c.is_ascii_digit() {
            return Some((format!("Digit{c}"), c.to_string()));
        }
    }
    // WinForms: D0~D9
    if lower.len() == 2 && lower.starts_with('d') && chars[1].is_ascii_digit() {
        return Some((format!("Digit{}", chars[1]), chars[1].to_string()));
    }
    // F1~F24
    if lower.starts_with('f') && lower.len() <= 3 {
        if let Ok(n) = lower[1..].parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some((format!("F{n}"), format!("F{n}")));
            }
        }
    }
    // 숫자 패드: NumPad0, Numpad0, Num0
    for prefix in ["numpad", "num"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.len() == 1 && rest.chars().all(|c| c.is_ascii_digit()) {
                return Some((format!("Numpad{rest}"), format!("NumPad{rest}")));
            }
        }
    }
    let (code, label) = match lower.as_str() {
        "oemtilde" | "oem3" | "backquote" | "`" => ("Backquote", "Oemtilde"),
        "oemminus" | "minus" | "-" => ("Minus", "OemMinus"),
        "oemplus" | "equal" | "=" => ("Equal", "Oemplus"),
        "oemcomma" | "comma" | "," => ("Comma", "Oemcomma"),
        "oemperiod" | "period" | "." => ("Period", "OemPeriod"),
        "oemquestion" | "oem2" | "slash" | "/" => ("Slash", "OemQuestion"),
        "oemopenbrackets" | "oem4" | "bracketleft" | "[" => ("BracketLeft", "OemOpenBrackets"),
        "oemclosebrackets" | "oem6" | "bracketright" | "]" => ("BracketRight", "Oem6"),
        "oempipe" | "oem5" | "backslash" | "\\" => ("Backslash", "Oem5"),
        "oemsemicolon" | "oem1" | "semicolon" | ";" => ("Semicolon", "Oem1"),
        "oemquotes" | "oem7" | "quote" | "'" => ("Quote", "Oem7"),
        "printscreen" | "snapshot" => ("PrintScreen", "PrintScreen"),
        "insert" => ("Insert", "Insert"),
        "delete" | "del" => ("Delete", "Delete"),
        // 1.x(WinForms Keys)는 Backspace 를 Back 으로 저장한다
        "back" | "backspace" => ("Backspace", "Back"),
        "home" => ("Home", "Home"),
        "end" => ("End", "End"),
        "pageup" | "prior" => ("PageUp", "PageUp"),
        "pagedown" | "next" => ("PageDown", "PageDown"),
        "space" => ("Space", "Space"),
        "pause" => ("Pause", "Pause"),
        "scroll" | "scrolllock" => ("ScrollLock", "Scroll"),
        // 1.x WinForms Keys 이름(Capital = CapsLock, NumLock)
        "capital" | "capslock" => ("CapsLock", "Capital"),
        "numlock" => ("NumLock", "NumLock"),
        "return" | "enter" => ("Enter", "Enter"),
        "tab" => ("Tab", "Tab"),
        "left" | "arrowleft" => ("ArrowLeft", "Left"),
        "right" | "arrowright" => ("ArrowRight", "Right"),
        "up" | "arrowup" => ("ArrowUp", "Up"),
        "down" | "arrowdown" => ("ArrowDown", "Down"),
        "escape" | "esc" => ("Escape", "Escape"),
        "multiply" => ("NumpadMultiply", "Multiply"),
        "add" => ("NumpadAdd", "Add"),
        "subtract" => ("NumpadSubtract", "Subtract"),
        "divide" => ("NumpadDivide", "Divide"),
        "decimal" => ("NumpadDecimal", "Decimal"),
        _ => return None,
    };
    Some((code.to_string(), label.to_string()))
}

/// macOS 에 키 번호가 없어 전역 단축키로 걸 수 없는 키인지(global-hotkey 의 macOS 키 표에 없는 것)
fn missing_on_macos(code: &str) -> bool {
    matches!(code, "F21" | "F22" | "F23" | "F24" | "Pause" | "ScrollLock")
}

/// 형식은 맞지만 이 운영체제에서 쓸 수 없는 키인지
pub fn is_unusable_key(text: &str) -> bool {
    cfg!(target_os = "macos") && parse(text).is_some_and(|p| missing_on_macos(&p.code))
}

/// 전역 단축키로 바꾼다. 형식이 틀렸거나 이 운영체제에서 쓸 수 없는 키면 None
pub fn to_shortcut(text: &str) -> Option<Shortcut> {
    if is_unusable_key(text) {
        return None;
    }
    let p = parse(text)?;
    let mut parts: Vec<&str> = Vec::new();
    if p.ctrl {
        parts.push("Control");
    }
    if p.alt {
        parts.push("Alt");
    }
    if p.shift {
        parts.push("Shift");
    }
    if p.win {
        parts.push("Super");
    }
    parts.push(&p.code);
    parts.join("+").parse::<Shortcut>().ok()
}

/// 단축키를 "Ctrl+Alt+Shift+Win+키" 순서의 한 가지 글로 바꾼다(같은 조합인지 비교용).
/// 형식이 틀렸으면 원래 글을 그대로 돌려준다
pub fn canonical(text: &str) -> String {
    let Some(p) = parse(text) else { return text.trim().to_string() };
    let mut parts: Vec<&str> = Vec::new();
    if p.ctrl {
        parts.push(CTRL);
    }
    if p.alt {
        parts.push(ALT);
    }
    if p.shift {
        parts.push(SHIFT);
    }
    if p.win {
        parts.push(WIN);
    }
    parts.push(&p.label);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_v1_hotkeys() {
        assert!(to_shortcut("Win+Shift+Q").is_some());
        assert!(to_shortcut("Ctrl+Alt+D1").is_some());
        assert!(to_shortcut("Ctrl+F9").is_some());
        assert!(to_shortcut("Ctrl+Oemtilde").is_some());
        assert!(to_shortcut("Ctrl+NumPad5").is_some());
        // 1.x 는 Backspace 를 Back 으로 저장했다
        assert!(to_shortcut("Ctrl+Back").is_some());
        assert!(to_shortcut("Ctrl+Backspace").is_some());
        assert!(to_shortcut("Ctrl+Capital").is_some());
        assert!(to_shortcut("Ctrl+CapsLock").is_some());
        assert!(to_shortcut("Ctrl+NumLock").is_some());
        assert!(to_shortcut("Ctrl+Alt").is_none());
        assert!(to_shortcut("Ctrl+Q+W").is_none());
        assert!(to_shortcut("").is_none());
    }

    #[test]
    fn keys_missing_on_macos() {
        for text in ["Ctrl+F21", "Ctrl+F24", "Ctrl+Pause", "Ctrl+Scroll", "Ctrl+ScrollLock"] {
            assert!(missing_on_macos(&parse(text).unwrap().code), "{text}");
            assert_eq!(to_shortcut(text).is_none(), cfg!(target_os = "macos"), "{text}");
        }
        for text in ["Ctrl+F20", "Cmd+Shift+2", "Ctrl+PrintScreen", "Ctrl+NumLock"] {
            assert!(!missing_on_macos(&parse(text).unwrap().code), "{text}");
            assert!(to_shortcut(text).is_some(), "{text}");
        }
    }

    #[test]
    fn canonical_order() {
        assert_eq!(canonical("shift+ctrl+q"), "Ctrl+Shift+Q");
        assert_eq!(canonical("Alt+d1"), "Alt+1");
        assert_eq!(canonical("???"), "???");
    }
}
