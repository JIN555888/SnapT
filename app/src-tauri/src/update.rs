//! GitHub Releases 의 최신 버전을 확인하고, (Windows) 내려받아 설치한 뒤 다시 시작한다.
//! 1.x 업데이트와 같은 방식이다: 실행 중인 파일은 이름을 ".old" 로 바꾸고 새 파일을 넣는다.
//! 1.x 가 2.x 로 업데이트할 때도 zip 안의 SnapTranslate.exe 를 "--after-update <pid>" 로 띄우므로 그 인자를 받는다.
//! macOS·Linux 는 앱 묶음을 직접 바꾸지 않고 내려받기 화면을 연다.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};

use crate::app_info;

const OLD_SUFFIX: &str = ".old";
/// 2.x 업데이트가 새 프로그램을 띄울 때 붙이는 인자
pub const FROM_V2_ARG: &str = "--from-v2";
/// 업데이트 때 이름을 바꾼 옛 파일 목록(다음 시작 때 이 파일들만 지운다)
#[cfg(windows)]
const OLD_LIST: &str = "update-old.txt";

#[cfg(windows)]
const EXE_NAME: &str = "SnapTranslate.exe";
/// 이 설치본에 맞는 릴리스 첨부 파일 이름 끝(1.x 작은 배포본과 같은 이름. 2.0 릴리스는 1.x 런타임 포함판 이름으로도 같은 파일을 올린다)
#[cfg(windows)]
const ASSET_SUFFIX: &str = "-win-x64.zip";

/// 업데이트 확인 결과. download_url 은 이 설치본에 맞는 zip 주소(없으면 빈 글)
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    pub available: bool,
    pub latest_version: String,
    pub url: String,
    pub message: String,
    pub download_url: String,
    /// 서버에 물어 답을 받았는지(새 버전이 없다는 답 포함). 통신 실패·형식 오류면 false
    #[serde(default)]
    pub checked: bool,
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        // GitHub API 는 User-Agent 가 없으면 거절한다. 개인 정보는 넣지 않는다
        .user_agent("SnapTranslate-update-check")
        .connect_timeout(Duration::from_secs(15))
        // 내려받기는 GitHub 저장 서버로 넘겨지므로 따라가되, HTTPS 가 아닌 곳으로는 가지 않는다
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() != "https" || attempt.previous().len() >= 5 {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .unwrap_or_default()
}

/// 이 실행 파일의 버전(읽지 못하면 가장 낮은 버전으로 본다)
fn current_version() -> app_info::Version {
    app_info::parse_full(app_info::VERSION).unwrap_or(app_info::Version { core: (0, 0, 0), pre: 0 })
}

fn failed(message: String) -> UpdateResult {
    UpdateResult { message, ..Default::default() }
}

/// 미리보기 판이 읽을 릴리스 목록 쪽 수 한도
const MAX_RELEASE_PAGES: u32 = 5;

/// GitHub API 를 읽는다. 404(릴리스 없음)는 None
async fn fetch_json(api: &str) -> Result<Option<serde_json::Value>, String> {
    let response = client()
        .get(api)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("확인 실패: {e}"))?;
    if response.status().as_u16() == 404 {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("확인 실패: 서버 응답 {}", response.status().as_u16()));
    }
    response.json().await.map(Some).map_err(|e| format!("확인 실패: {e}"))
}

/// 새 버전을 확인한다. 정식 판은 정식 릴리스(releases/latest)만 본다.
/// 미리보기 판(2.0.0-alpha.1 등)은 미리보기 릴리스까지 보고 가장 새 버전을 고른다(다음 미리보기·정식 판으로 넘어가게)
pub async fn check() -> UpdateResult {
    let current = current_version();
    let preview = current.is_prerelease();
    let release = if preview {
        // 릴리스 목록을 여러 쪽(쪽마다 100개, 최대 5쪽) 읽어 초안을 빼고, 버전을 읽을 수 있는 릴리스 중 가장 새 것을 고른다
        // (1.x 릴리스가 쌓여도 새 미리보기·정식 판을 놓치지 않게)
        let mut newest: Option<(app_info::Version, serde_json::Value)> = None;
        for page in 1..=MAX_RELEASE_PAGES {
            let api = format!("https://api.github.com/repos/{}/releases?per_page=100&page={page}", app_info::REPO);
            let list = match fetch_json(&api).await {
                Ok(Some(serde_json::Value::Array(list))) => list,
                Ok(Some(_)) => return failed("확인 실패: 서버 응답 형식이 다릅니다".into()),
                Ok(None) => break,
                Err(e) => return failed(e),
            };
            let count = list.len();
            for r in list {
                if r["draft"].as_bool().unwrap_or(false) {
                    continue;
                }
                let Some(v) = app_info::parse_full(r["tag_name"].as_str().unwrap_or("")) else { continue };
                if newest.as_ref().is_none_or(|(best, _)| v > *best) {
                    newest = Some((v, r));
                }
            }
            if count < 100 {
                break;
            }
        }
        match newest {
            Some((_, r)) => r,
            None => return UpdateResult { checked: true, message: "아직 배포된 버전이 없습니다.".into(), ..Default::default() },
        }
    } else {
        let api = format!("https://api.github.com/repos/{}/releases/latest", app_info::REPO);
        match fetch_json(&api).await {
            Ok(Some(root)) => root,
            // 릴리스가 하나도 없다(모두 철회됨): 확인은 된 것이므로 기억해 둔 새 버전도 지운다
            Ok(None) => return UpdateResult { checked: true, message: "아직 배포된 버전이 없습니다.".into(), ..Default::default() },
            Err(e) => return failed(e),
        }
    };
    let tag = release["tag_name"].as_str().unwrap_or("").to_string();
    let url = release["html_url"].as_str().unwrap_or("").to_string();
    // 태그는 "v1.2.0", "1.2.0", "v2.0.0-alpha.1" 형식
    let Some(latest) = app_info::parse_full(&tag) else {
        return UpdateResult { latest_version: tag.clone(), url, message: format!("버전 형식을 읽을 수 없습니다: {tag}"), ..Default::default() };
    };
    // 화면에 보이고 내려받을 파일 이름에 쓰는 버전 글(앞의 v 만 뺀다. 예: 2.0.0-alpha.2)
    let latest_text = tag.trim().trim_start_matches(['v', 'V']).to_string();
    if !valid_version_text(&latest_text) {
        return UpdateResult { latest_version: String::new(), url, message: format!("버전 형식을 읽을 수 없습니다: {tag}"), ..Default::default() };
    }
    if latest <= current {
        return UpdateResult { checked: true, latest_version: latest_text, url, message: "최신 버전입니다.".into(), ..Default::default() };
    }
    let download_url = find_download_url(&release, &latest_text);
    UpdateResult {
        checked: true,
        available: true,
        message: format!("새 버전 {latest_text} 이 있습니다."),
        latest_version: latest_text,
        url: if url.is_empty() { app_info::releases_url() } else { url },
        download_url,
    }
}

/// 버전 글에 쓸 수 있는 글자만 있는지(숫자·영문·점·붙임표. 파일 이름에 넣으므로 경로 글자를 막는다)
fn valid_version_text(text: &str) -> bool {
    !text.is_empty() && text.len() <= 40 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// 릴리스의 첨부 파일 중 이 설치본에 맞는 zip 주소를 찾는다(자동 설치는 Windows 만).
/// 이름이 정확히 "SnapTranslate-<그 버전>-win-x64.zip" 인 것만 쓴다(다른 버전·용도의 zip 을 고르지 않게)
fn find_download_url(release: &serde_json::Value, version: &str) -> String {
    #[cfg(windows)]
    {
        let expected = format!("SnapTranslate-{version}{ASSET_SUFFIX}");
        if let Some(assets) = release["assets"].as_array() {
            for asset in assets {
                let name = asset["name"].as_str().unwrap_or("");
                if name.eq_ignore_ascii_case(&expected) {
                    return asset["browser_download_url"].as_str().unwrap_or("").to_string();
                }
            }
        }
        String::new()
    }
    #[cfg(not(windows))]
    {
        let _ = (release, version);
        String::new()
    }
}

/// 새 버전 zip 을 내려받아 프로그램 폴더의 파일을 바꾼다. 다시 시작은 restart 로 따로 한다.
/// config.json(개인 설정)은 건드리지 않는다.
#[cfg(windows)]
pub async fn install(update: &UpdateResult, progress: impl Fn(String)) -> Result<Installed, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    // 설정 창과 알림에서 동시에 눌러도 한 번만 설치한다
    static INSTALLING: AtomicBool = AtomicBool::new(false);
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            INSTALLING.store(false, Ordering::SeqCst);
        }
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("이미 업데이트하는 중입니다.".into());
    }
    let _running = Running;

    // 설정한 저장소의 릴리스 파일만 받는다
    let prefix = format!("https://github.com/{}/releases/download/", app_info::REPO);
    if !update.download_url.starts_with(&prefix) {
        return Err("이 설치본에 맞는 내려받기 파일을 찾지 못했습니다.".into());
    }
    let version = update.latest_version.trim();
    if !valid_version_text(version) {
        return Err("새 버전 번호가 올바르지 않습니다.".into());
    }
    // 내려받을 파일 이름이 그 버전의 Windows 배포 파일 이름과 정확히 같아야 한다
    let expected = format!("SnapTranslate-{version}{ASSET_SUFFIX}");
    if !update.download_url.rsplit('/').next().is_some_and(|name| name.eq_ignore_ascii_case(&expected)) {
        return Err("이 설치본에 맞는 내려받기 파일을 찾지 못했습니다.".into());
    }
    // 설치마다 새 작업 폴더를 만든다(이미 있는 폴더·연결(정션)은 쓰지도 지우지도 않는다). 이번에 만든 폴더만 지운다
    let work = create_work_dir().map_err(|e| format!("작업 폴더를 만들지 못했습니다: {e}"))?;
    let result = install_files(update, &progress, &work).await;
    // 성공·실패와 관계없이 내려받은 zip 과 푼 파일을 지운다(임시 폴더에 쌓이지 않게)
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// 설치가 바꾼 파일. 새 프로그램을 띄우지 못하면 이것으로 원래 파일을 되돌린다
#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Installed {
    /// (원래 자리, 옮겨 둔 .old)
    renamed: Vec<(PathBuf, PathBuf)>,
    /// 새로 쓴(쓰기 시작한) 파일
    added: Vec<PathBuf>,
}

impl Installed {
    /// 새 파일을 지우고 옮겨 둔 원래 파일을 제자리에 돌려놓는다(할 수 있는 만큼만)
    pub fn rollback(&self) {
        for file in &self.added {
            let _ = std::fs::remove_file(file);
        }
        // 새 파일을 지우지 못했어도(잠김 등) 원래 파일을 그 자리에 되돌려 놓는다(rename 은 있는 파일을 바꿔 넣는다)
        for (target, old) in &self.renamed {
            let _ = std::fs::rename(old, target);
        }
    }
}

/// 시스템 임시 폴더 아래에 이번 설치만 쓰는 새 폴더를 만든다(create_dir 은 이미 있으면 실패한다)
#[cfg(windows)]
fn create_work_dir() -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut tries = 0;
    loop {
        let dir = base.join(format!("SnapTranslate-update-{}-{stamp}-{tries}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

/// 업데이트 파일 한도(잘못 올린 큰 파일이 디스크를 채우지 않게). 지금 배포 파일은 수십 MB 다
#[cfg(windows)]
const MAX_DOWNLOAD: u64 = 300 * 1024 * 1024;
#[cfg(windows)]
const MAX_EXTRACTED: u64 = 600 * 1024 * 1024;
#[cfg(windows)]
const MAX_ENTRIES: usize = 200;

/// zip 을 푼다. 배포 파일은 폴더 없이 파일만 담으므로(tools/package-v2.ps1) 맨 위의 일반 파일만 받는다
/// (폴더·연결 파일·경로가 든 이름은 거절: 설치 폴더 밖이나 연결된 폴더로 쓰지 않게)
#[cfg(windows)]
fn extract_flat(zip_path: &Path, out: &Path) -> Result<Vec<PathBuf>, String> {
    use std::io::Read;
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    if archive.len() > MAX_ENTRIES {
        return Err("업데이트 파일에 든 파일이 너무 많습니다.".into());
    }
    std::fs::create_dir(out).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() || entry.is_symlink() {
            return Err("업데이트 파일에 폴더·연결 파일이 들어 있어 설치하지 않습니다.".into());
        }
        let name = entry.enclosed_name().ok_or("업데이트 파일에 잘못된 파일 이름이 있습니다.")?;
        let mut parts = name.components();
        let (Some(std::path::Component::Normal(only)), None) = (parts.next(), parts.next()) else {
            return Err("업데이트 파일에 폴더가 들어 있어 설치하지 않습니다.".into());
        };
        let target = out.join(only);
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| e.to_string())?;
        // 적힌 크기를 믿지 않고 실제로 푼 양으로 한도를 센다
        let left = MAX_EXTRACTED - total;
        let written = std::io::copy(&mut (&mut entry).take(left + 1), &mut output).map_err(|e| e.to_string())?;
        total += written;
        if total > MAX_EXTRACTED {
            return Err("업데이트 파일을 푼 크기가 너무 큽니다.".into());
        }
        files.push(target);
    }
    Ok(files)
}

#[cfg(windows)]
async fn install_files(update: &UpdateResult, progress: &impl Fn(String), work: &Path) -> Result<Installed, String> {
    let zip_path = work.join("update.zip");
    download(&update.download_url, &zip_path, progress).await?;

    progress("설치하는 중…".into());
    let extracted = work.join("files");
    // 바꿔 넣을 파일을 모두 푼 뒤에만 기존 파일을 건드린다(새 파일과 옛 파일이 섞이지 않게)
    let sources = extract_flat(&zip_path, &extracted)?;
    if !sources.iter().any(|s| s.file_name().is_some_and(|n| n.eq_ignore_ascii_case(EXE_NAME))) {
        return Err("내려받은 파일에 실행 파일이 없습니다.".into());
    }

    let app_dir = crate::config::data_dir();
    // 앞 설치가 남긴 정리 목록도 파일을 바꾸기 전에 읽는다. 읽지 못하면(없음 제외) 옛 백업 기록을 잃지 않게 설치하지 않는다
    let list_path = app_dir.join(OLD_LIST);
    let mut lines: Vec<String> = read_old_list(&list_path).map_err(|e| format!("옛 파일 목록을 읽지 못했습니다: {e}"))?;
    let mut renamed: Vec<(PathBuf, PathBuf)> = Vec::new(); // 실패하면 되돌리려고 기록한다
    let mut added: Vec<PathBuf> = Vec::new();
    let result = (|| -> Result<(), String> {
        for source in sources {
            let relative = source.strip_prefix(&extracted).map_err(|e| e.to_string())?;
            if relative.as_os_str().eq_ignore_ascii_case("config.json") {
                continue;
            }
            let target = app_dir.join(relative);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // exists() 는 조회 오류를 '없음'으로 바꾸므로(백업 없이 덮어쓰게 됨) try_exists 로 확인하고, 오류면 설치를 멈춘다
            let exists = |p: &Path| p.try_exists().map_err(|e| format!("{}: {e}", p.display()));
            if exists(&target)? {
                // 이미 있는 같은 이름의 .old(사용자 백업일 수 있음)는 지우지 않고 다른 이름을 쓴다
                let mut old = PathBuf::from(format!("{}{OLD_SUFFIX}", target.display()));
                let mut n = 1;
                while exists(&old)? {
                    old = PathBuf::from(format!("{}.{n}{OLD_SUFFIX}", target.display()));
                    n += 1;
                }
                std::fs::rename(&target, &old).map_err(|e| e.to_string())?;
                renamed.push((target.clone(), old));
            }
            // 복사 도중 실패해 덜 쓴 파일이 남아도 되돌릴 때 지우도록 먼저 기록한다
            added.push(target.clone());
            std::fs::copy(&source, &target).map_err(|e| e.to_string())?;
        }
        // 다음 시작 때 지울 옛 파일 목록(이름을 바꾼 파일만, 프로그램 폴더 기준 상대 경로. 같은 폴더의 다른 *.old 는 건드리지 않는다)
        // 앞 설치가 다시 시작에 실패해 아직 지우지 못한 목록이 있으면 합친다(그 .old 도 다음 시작 때 지우게).
        // 목록을 저장하지 못하면 .old 를 영영 못 지우므로 설치 실패로 보고 되돌린다
        for relative in renamed.iter().filter_map(|(_, old)| old.strip_prefix(&app_dir).ok()) {
            let line = relative.display().to_string();
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        let list: String = lines.iter().map(|l| format!("{l}\n")).collect();
        crate::config::write_atomic(&list_path, list.as_bytes()).map_err(|e| format!("옛 파일 목록을 저장하지 못했습니다: {e}"))
    })();
    let installed = Installed { renamed, added };
    if let Err(e) = result {
        // 중간에 실패하면(쓰기 권한 없음 등) 원래 파일로 되돌린다
        installed.rollback();
        return Err(e);
    }
    Ok(installed)
}

#[cfg(not(windows))]
pub async fn install(_update: &UpdateResult, _progress: impl Fn(String)) -> Result<Installed, String> {
    Err("이 운영체제에서는 자동 설치를 하지 않습니다. 내려받기 화면에서 새 버전을 받으세요.".into())
}

/// 정리 목록의 한 줄을 프로그램 폴더 안의 실제 경로로(상대 경로의 일반 이름만, 끝이 .old, 실제 위치가 폴더 안일 때만)
#[cfg(windows)]
fn safe_old_path(dir: &Path, relative: &Path) -> Option<PathBuf> {
    use std::path::Component;
    if !relative.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    if !relative.to_string_lossy().to_ascii_lowercase().ends_with(OLD_SUFFIX) {
        return None;
    }
    let file = dir.join(relative);
    // 하위 폴더가 다른 곳을 가리키는 연결(정션)이어도 밖의 파일을 지우지 않게 실제 위치를 확인한다
    let root = dir.canonicalize().ok()?;
    let parent = file.parent()?.canonicalize().ok()?;
    parent.starts_with(&root).then_some(file)
}

/// 정리 목록(update-old.txt)의 줄들. 파일이 없으면 빈 목록, 그 밖의 읽기 오류는 오류(목록을 잃지 않게)
#[cfg(windows)]
fn read_old_list(path: &Path) -> std::io::Result<Vec<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

#[cfg(windows)]
async fn download(url: &str, path: &Path, progress: &impl Fn(String)) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    progress("내려받는 중…".into());
    // 머리말만 받은 뒤 본문은 조금씩 읽는다(큰 파일이 시간 제한에 걸리지 않게)
    // 연결만 받고 머리말을 보내지 않는 서버·프록시에서 멈춰 있지 않게 머리말까지도 시간을 잰다
    let response = tokio::time::timeout(Duration::from_secs(30), client().get(url).send())
        .await
        .map_err(|_| "서버가 30초 넘게 응답하지 않아 내려받기를 중단했습니다.".to_string())?
        .map_err(|e| e.to_string())?;
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    let total = response.content_length();
    if total.is_some_and(|t| t > MAX_DOWNLOAD) {
        return Err("업데이트 파일이 너무 큽니다.".into());
    }
    let mut output = tokio::fs::File::create(path).await.map_err(|e| e.to_string())?;
    let mut stream = response.bytes_stream();
    let mut done: u64 = 0;
    let mut last_percent = -1i64;
    loop {
        // 30초 동안 한 조각도 오지 않으면 멈춘 것으로 본다
        let next = tokio::time::timeout(Duration::from_secs(30), stream.next())
            .await
            .map_err(|_| "내려받기가 30초 넘게 멈춰 있어 중단했습니다.".to_string())?;
        let Some(chunk) = next else { break };
        let chunk = chunk.map_err(|e| e.to_string())?;
        output.write_all(&chunk).await.map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        if done > MAX_DOWNLOAD {
            return Err("업데이트 파일이 너무 큽니다.".into());
        }
        if let Some(total) = total.filter(|t| *t > 0) {
            let percent = (done * 100 / total) as i64;
            if percent != last_percent {
                last_percent = percent;
                progress(format!("내려받는 중… {percent}%"));
            }
        }
    }
    output.flush().await.map_err(|e| e.to_string())
}

/// 새 실행 파일을 띄운다(부른 쪽이 이어서 프로그램을 끝낸다). 새 프로그램은 이 프로그램이 끝날 때까지 기다렸다가 시작한다.
/// Windows 는 1.x 처럼 방금 설치한 프로그램 폴더의 SnapTranslate.exe 를 띄운다(실행 파일 이름을 바꿔 쓰던 경우에도 새 버전이 뜨게)
pub fn launch_new() -> Result<(), String> {
    #[cfg(windows)]
    let exe = crate::config::data_dir().join(EXE_NAME);
    #[cfg(not(windows))]
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .arg("--after-update")
        .arg(std::process::id().to_string())
        // 2.x 가 띄운 것임을 알린다(1.x 는 이 인자 없이 띄운다. 1.x 가 남긴 옛 실행 파일만 따로 지우기 위해)
        .arg(FROM_V2_ARG)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// 업데이트 직후 새로 띄워진 경우: 이전 프로그램이 완전히 끝날 때까지(최대 10초) 기다린다(중복 실행으로 오해하지 않게)
pub fn wait_for_old_process(pid: u32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(handle, 10_000);
            let _ = CloseHandle(handle);
        }
    }
    #[cfg(not(windows))]
    {
        // 다른 운영체제는 자동 설치를 하지 않으므로 잠깐만 기다린다
        let _ = pid;
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// 지난 업데이트 때 이름을 바꿔 둔 옛 파일을 지운다(목록에 적은 파일만). 아직 쓰이는 파일은 다음 실행 때 지운다.
/// 1.x 가 2.x 로 업데이트한 직후(--after-update 로, 2.x 표시 인자 없이 시작)에는 1.x 가 남긴 옛 실행 파일(SnapTranslate.exe.old)도 지운다.
/// 평소 시작이나 2.x 업데이트 뒤에는 그 이름의 파일을 건드리지 않는다(사용자가 남겨 둔 백업일 수 있다)
pub fn cleanup_old_files(from_v1: bool) {
    #[cfg(windows)]
    {
        let dir = crate::config::data_dir();
        let list_path = dir.join(OLD_LIST);
        // 목록을 읽지 못하면(잠금 등, 없음 제외) 목록은 그대로 두고 다음 시작 때 다시 해 본다
        let listed = read_old_list(&list_path);
        if let Err(e) = &listed {
            crate::debuglog::error("옛 파일 목록 읽기", &e.to_string());
        }
        let list_ok = listed.is_ok();
        let mut relatives: Vec<PathBuf> = listed.unwrap_or_default().into_iter().map(PathBuf::from).collect();
        if from_v1 {
            relatives.push(PathBuf::from(format!("{EXE_NAME}{OLD_SUFFIX}")));
        }
        let mut left = String::new();
        for relative in relatives {
            let Some(file) = safe_old_path(&dir, &relative) else { continue };
            if file.exists() && std::fs::remove_file(&file).is_err() {
                left.push_str(&format!("{}\n", relative.display()));
            }
        }
        if !list_ok {
            // 읽지 못한 목록을 덮어쓰거나 지우지 않는다
        } else if left.is_empty() {
            let _ = std::fs::remove_file(&list_path);
        } else if let Err(e) = crate::config::write_atomic(&list_path, left.as_bytes()) {
            crate::debuglog::error("옛 파일 목록 저장", &e);
        }
    }
    #[cfg(not(windows))]
    let _ = from_v1;
}
