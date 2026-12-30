//! 버전·저작권·저장소 같은 앱 정보

pub const NAME: &str = "SnapTranslate";
pub const DESCRIPTION: &str = "단축키로 화면 영역을 캡처해 글자를 인식(OCR)하고 번역합니다.";
pub const COPYRIGHT: &str = "Copyright © 2026 참발자";
pub const LICENSE: &str = "MIT License";

/// 실행 파일 버전(예: 2.0.0). Cargo.toml 의 version 값
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// GitHub 저장소("소유자/저장소 이름"). 업데이트 확인과 정보 화면의 링크에 쓴다
pub const REPO: &str = "JIN555888/SnapTranslate";

/// 제작자 블로그. 정보 화면에 링크로 보인다
pub const BLOG_URL: &str = "https://barja.tistory.com";

pub fn repo_url() -> String {
    format!("https://github.com/{REPO}")
}

pub fn releases_url() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

/// 버전 글("v1.2.0", "1.2")을 (주, 부, 수) 로 읽는다
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let mut parts = text.split('.');
    let major = parts.next()?.trim().parse().ok()?;
    let minor = parts.next().unwrap_or("0").trim().parse().ok()?;
    // "3-beta" 처럼 뒤에 붙은 것은 숫자 부분만 본다
    let patch_text: String = parts.next().unwrap_or("0").chars().take_while(|c| c.is_ascii_digit()).collect();
    let patch = if patch_text.is_empty() { 0 } else { patch_text.parse().ok()? };
    Some((major, minor, patch))
}

/// 미리보기 표시까지 비교하는 버전. 같은 번호면 정식 판이 미리보기(alpha < beta < rc)보다 새 버전이다
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub core: (u32, u32, u32),
    /// 정식 판이면 u32::MAX. 미리보기면 (단계 × 100000 + 번호): alpha=1, beta=2, rc=3, 그 밖=0
    pub pre: u32,
}

impl Version {
    pub fn is_prerelease(&self) -> bool {
        self.pre != u32::MAX
    }
}

/// "v2.0.0", "2.0.0-alpha.3", "2.0.0-rc2" 를 읽는다. 미리보기 표시가 있는데 읽을 수 없으면 None
pub fn parse_full(text: &str) -> Option<Version> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let (core_text, pre_text) = match text.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (text, None),
    };
    // 본 버전은 "주.부.수" 숫자 세 개만 받는다("2.0.0alpha2" 처럼 하이픈이 빠진 오타를 정식 2.0.0 으로 읽지 않게)
    let parts: Vec<&str> = core_text.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || p.len() > 9 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let core = parse_version(core_text)?;
    let pre = match pre_text {
        None => u32::MAX,
        // 우리가 붙이는 꼴(alpha·beta·rc, 뒤에 .숫자 하나)만 받는다. 그 밖의 꼴은 순서를 정할 수 없으므로 버전으로 보지 않는다
        // (예: alpha.2.1 을 숫자만 이어 21 로 읽으면 alpha.3 보다 새것이 된다)
        Some(p) => {
            let p = p.to_ascii_lowercase();
            let (word, number) = match p.split_once('.') {
                Some((w, n)) => (w, Some(n)),
                None => (p.as_str(), None),
            };
            let stage = match word {
                "alpha" => 1,
                "beta" => 2,
                "rc" => 3,
                _ => return None,
            };
            let number: u32 = match number {
                None => 0,
                // "beta.0" 은 "beta" 와 같은 순서가 되므로 번호는 1부터만 받는다
                Some(n) if !n.is_empty() && n.len() <= 5 && n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0') => n.parse().ok()?,
                Some(_) => return None,
            };
            stage * 100_000 + number
        }
    };
    Some(Version { core, pre })
}

#[cfg(test)]
mod tests {
    use super::{parse_full, parse_version};

    #[test]
    fn orders_prereleases() {
        let v = |t: &str| parse_full(t).unwrap();
        assert!(v("v2.0.0-alpha.1") < v("2.0.0-alpha.2"));
        assert!(v("2.0.0-alpha.9") < v("2.0.0-beta.1"));
        assert!(v("2.0.0-rc.1") < v("2.0.0"));
        assert!(v("1.4.0") < v("2.0.0-alpha.1"));
        assert!(v("2.0.0-alpha.1").is_prerelease());
        assert!(!v("v2.0.0").is_prerelease());
        assert!(v("2.0.0-beta") < v("2.0.0-beta.1"));
        for bad in ["v2.0.0alpha2", "2.0", "2.0.0.1", "2.0.0-beta.0", "2.0.0-alpha.01", "2.0.0-alpha.2.1", "2.0.0-nightly.1", "2.0.0-alpha.", "2.0.0-alpha.x", "2.0.0-alpha.123456", "2.0.0-"] {
            assert!(parse_full(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v1.4.0"), Some((1, 4, 0)));
        assert_eq!(parse_version("2.0"), Some((2, 0, 0)));
        assert_eq!(parse_version("2.1.3-beta"), Some((2, 1, 3)));
        assert_eq!(parse_version("abc"), None);
    }
}
