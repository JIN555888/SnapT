//! 번역·인식에 쓰는 언어 목록(코드, 한국어 이름). 1.x 의 Theme.Languages 와 같다.

pub const LANGUAGES: &[(&str, &str)] = &[
    ("ko", "한국어"),
    ("en", "영어"),
    ("zh-CN", "중국어(간체)"),
    ("zh-TW", "중국어(번체)"),
    ("ja", "일본어"),
    ("tl", "필리핀어"),
    ("ru", "러시아어"),
    ("vi", "베트남어"),
    ("th", "태국어"),
    ("id", "인도네시아어"),
    ("es", "스페인어"),
    ("fr", "프랑스어"),
    ("de", "독일어"),
];

pub fn is_known(code: &str) -> bool {
    LANGUAGES.iter().any(|(c, _)| *c == code)
}

/// 언어 코드의 한국어 이름. 목록에 없으면 앞부분(zh-Hans → zh)으로 찾고, 그래도 없으면 코드 그대로
pub fn name(code: &str) -> String {
    if let Some((_, n)) = LANGUAGES.iter().find(|(c, _)| c.eq_ignore_ascii_case(code)) {
        return (*n).to_string();
    }
    let primary = code.split('-').next().unwrap_or(code);
    LANGUAGES
        .iter()
        .find(|(c, _)| c.split('-').next().unwrap_or(c).eq_ignore_ascii_case(primary))
        .map(|(_, n)| (*n).to_string())
        .unwrap_or_else(|| code.to_string())
}
