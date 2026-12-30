//! PaddleOCR(PP-OCRv6) 로 글자를 읽는다. 인터넷 없이 PC 안에서 동작한다.
//! 중국어·일본어·알파벳은 기본 모델, 러시아어 등 키릴 문자는 키릴 모델로 읽는다. 한글은 읽지 못한다.
//!
//! 모델 파일은 설정에서 PaddleOCR 을 고르고 "모델 내려받기"를 누르면 자료 폴더의 ocr-models 에 받는다.
//! 받은 파일은 정해 둔 SHA-256 과 같을 때만 쓴다(중간에 바뀐 파일을 쓰지 않게).
//!
//! 앞·뒤처리는 C# 판이 쓰던 RapidOcrNet 4.2.0(`RapidOcrOptions.PPOCRv6 with { LimitSideLen = 0 }`)을 그대로 옮겼다.
//! 같은 그림에서 같은 글자 상자·같은 글이 나오게, 그쪽의 반올림·자르기·보간(Skia Mitchell) 방식까지 맞췄다.

use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use image::RgbaImage;
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;
use sha2::{Digest, Sha256};

use crate::ocr::OcrLine;

// ───────────────────────── 모델 파일 ─────────────────────────

const BASE_URL: &str = "https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/";

struct ModelFile {
    name: &'static str,
    path: &'static str,
    sha256: &'static str,
}

// 글자 위치 찾기(det), 글자 방향(cls), 중국어·일본어·알파벳 읽기(rec), 러시아어 등 키릴 문자 읽기(eslav)
const DETECTOR: ModelFile = ModelFile {
    name: "PP-OCRv6_det_small.onnx",
    path: "onnx/PP-OCRv6/det/PP-OCRv6_det_small.onnx",
    sha256: "090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f",
};
const CLASSIFIER: ModelFile = ModelFile {
    name: "ch_PP-LCNet_x0_25_textline_ori_cls_mobile.onnx",
    path: "onnx/PP-OCRv5/cls/ch_PP-LCNet_x0_25_textline_ori_cls_mobile.onnx",
    sha256: "54379ae5174d026780215fc748a7f31910dee36818e63d49e17dc598ecc82df7",
};
const RECOGNIZER: ModelFile = ModelFile {
    name: "PP-OCRv6_rec_small.onnx",
    path: "onnx/PP-OCRv6/rec/PP-OCRv6_rec_small.onnx",
    sha256: "6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884",
};
const KEYS: ModelFile = ModelFile {
    name: "ppocrv6_dict.txt",
    path: "paddle/PP-OCRv6/rec/PP-OCRv6_rec_small/ppocrv6_dict.txt",
    sha256: "b5f2bfe2bdd9448429e3e82b51c789775d9b42f2403d082b00662eb77e401c5d",
};
const CYRILLIC_RECOGNIZER: ModelFile = ModelFile {
    name: "eslav_PP-OCRv5_rec_mobile.onnx",
    path: "onnx/PP-OCRv5/rec/eslav_PP-OCRv5_rec_mobile.onnx",
    sha256: "08705d6721849b1347d26187f15a5e362c431963a2a62bfff4feac578c489aab",
};
const CYRILLIC_KEYS: ModelFile = ModelFile {
    name: "ppocrv5_eslav_dict.txt",
    path: "paddle/PP-OCRv5/rec/eslav_PP-OCRv5_rec_mobile/ppocrv5_eslav_dict.txt",
    sha256: "3e95f1581557162870cacdba5af91a4c6be2890710d395b0c3c7578e7ee5e6eb",
};

const ALL: [&ModelFile; 6] = [&DETECTOR, &CLASSIFIER, &RECOGNIZER, &KEYS, &CYRILLIC_RECOGNIZER, &CYRILLIC_KEYS];

/// 내려받는 크기(대략). 설정 화면 안내용
pub const APPROXIMATE_SIZE: &str = "약 40 MB";

/// 모델을 두는 폴더(설정 파일처럼 자료 폴더 안)
pub fn models_folder() -> PathBuf {
    crate::config::data_dir().join("ocr-models")
}

fn path_of(file: &ModelFile) -> PathBuf {
    models_folder().join(file.name)
}

/// 모델 파일이 모두 있는지. 내려받을 때 SHA-256 을 확인한 뒤에만 제 이름으로 두므로 있는지만 본다
pub fn is_installed() -> bool {
    ALL.iter().all(|file| path_of(file).is_file())
}

/// 받아 둔 파일이 기대한 내용(sha256)과 같은지 본다. 읽지 못하면 다르다고 본다
fn file_matches(file: &ModelFile) -> bool {
    let Ok(mut input) = std::fs::File::open(path_of(file)) else { return false };
    let mut hasher = Sha256::new();
    if std::io::copy(&mut input, &mut hasher).is_err() {
        return false;
    }
    hex::encode(hasher.finalize()).eq_ignore_ascii_case(file.sha256)
}

/// 모델을 읽지 못했을 때 부른다: 내용이 다른(손상된) 모델 파일을 지운다. 지웠으면 true
/// (설치됨으로 보이지 않게 해서 설정의 내려받기로 다시 받을 수 있게)
pub fn remove_corrupt() -> bool {
    let mut removed = false;
    for file in ALL {
        let path = path_of(file);
        if path.is_file() && !file_matches(file) && std::fs::remove_file(&path).is_ok() {
            crate::debuglog::write(&format!("손상된 PaddleOCR 모델 파일을 지움: {}", file.name));
            removed = true;
        }
    }
    removed
}

const NO_RESPONSE: &str = "30초 동안 응답이 없습니다";
const CANCELED: &str = "내려받기를 취소했습니다";

/// 없는 모델 파일을 내려받는다. progress 에는 "12 / 40 MB" 같은 진행 글을 보낸다.
/// cancel 이 true 가 되면 바로 멈추고 Err 를 돌려준다
pub async fn download(progress: impl Fn(String) + Send + Sync, cancel: Arc<AtomicBool>) -> Result<(), String> {
    let folder = models_folder();
    std::fs::create_dir_all(&folder).map_err(|e| format!("모델 폴더를 만들지 못했습니다: {e}"))?;
    // 큰 파일을 받으므로 전체 시간 제한은 두지 않고, 응답이 멈추면 끊는다
    let http = reqwest::Client::builder()
        .user_agent(concat!("SnapTranslate/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("내려받기를 준비하지 못했습니다: {e}"))?;
    // 없는 파일과 내용이 다른(손상된) 파일을 받는다
    let missing: Vec<&ModelFile> = ALL.iter().copied().filter(|file| !path_of(file).is_file() || !file_matches(file)).collect();
    for (i, file) in missing.iter().enumerate() {
        let target = path_of(file);
        // 받는 동안 쓸 임시 파일은 매번 새 이름으로 새로 만든다(이미 있는 파일·연결을 열어 덮어쓰지 않게)
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let part = PathBuf::from(format!("{}.{}-{stamp}.part", target.display(), std::process::id()));
        let prefix = format!("모델 내려받는 중 ({}/{})", i + 1, missing.len());
        progress(format!("{prefix}…"));
        let mut created = false;
        let result = download_one(&http, file, &target, &part, &prefix, &progress, &cancel, &mut created).await;
        // 실패하거나 취소했으면 이번에 만든 받다 만 파일만 지운다
        if result.is_err() && created {
            let _ = std::fs::remove_file(&part);
        }
        if let Err(e) = result {
            if e != CANCELED {
                crate::debuglog::error("PaddleOCR 모델 내려받기", &format!("{}: {e}", file.name));
            }
            return Err(e);
        }
    }
    progress("모델 설치됨".to_string());
    Ok(())
}

async fn download_one(
    http: &reqwest::Client,
    file: &ModelFile,
    target: &Path,
    part: &Path,
    prefix: &str,
    progress: &(impl Fn(String) + Send + Sync),
    cancel: &AtomicBool,
    created: &mut bool,
) -> Result<(), String> {
    use futures_util::StreamExt;

    // 응답 머리말도 30초 안에 오지 않으면 끊는다
    let response = wait(http.get(format!("{BASE_URL}{}", file.path)).send(), cancel)
        .await?
        .map_err(|e| format!("{} 파일을 내려받지 못했습니다: {e}", file.name))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{} 파일을 내려받지 못했습니다(서버 응답 {})", file.name, status.as_u16()));
    }
    let total = response.content_length().filter(|&n| n > 0);
    let mut stream = response.bytes_stream();
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(part)
        .map_err(|e| format!("{} 파일을 만들지 못했습니다: {e}", file.name))?;
    *created = true;
    let mut hasher = Sha256::new();
    let mut done: u64 = 0;
    let mut last_report: u64 = 0;
    loop {
        // 30초 동안 한 바이트도 오지 않으면 끊는다
        let chunk = match wait(stream.next(), cancel).await? {
            None => break,
            Some(chunk) => chunk.map_err(|e| format!("{} 파일을 내려받지 못했습니다: {e}", file.name))?,
        };
        output.write_all(&chunk).map_err(|e| format!("{} 파일을 쓰지 못했습니다: {e}", file.name))?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        if done - last_report >= 1 << 20 {
            last_report = done;
            progress(match total {
                Some(total) => format!("{prefix} {} / {} MB", done >> 20, total >> 20),
                None => format!("{prefix} {} MB", done >> 20),
            });
        }
    }
    output.flush().map_err(|e| format!("{} 파일을 쓰지 못했습니다: {e}", file.name))?;
    drop(output);

    let hash = hex::encode(hasher.finalize());
    if !hash.eq_ignore_ascii_case(file.sha256) {
        return Err(format!("{} 파일이 예상과 다릅니다(내려받기 중 손상됐을 수 있음)", file.name));
    }
    std::fs::rename(part, target).map_err(|e| format!("{} 파일을 옮기지 못했습니다: {e}", file.name))
}

/// fut 를 기다린다. 30초 안에 끝나지 않으면 NO_RESPONSE, 그 사이 cancel 이 켜지면 CANCELED 를 돌려준다
async fn wait<F: Future>(fut: F, cancel: &AtomicBool) -> Result<F::Output, String> {
    let mut fut = std::pin::pin!(fut);
    let mut deadline = std::pin::pin!(tokio::time::sleep(Duration::from_secs(30)));
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELED.to_string());
        }
        tokio::select! {
            out = &mut fut => return Ok(out),
            _ = &mut deadline => return Err(NO_RESPONSE.to_string()),
            _ = tokio::time::sleep(Duration::from_millis(200)) => {}
        }
    }
}

// ───────────────────────── 읽기 ─────────────────────────

/// 불러 둔 모델. 기본(중·일·영)과 키릴은 처음 쓸 때 따로 불러 두고 계속 쓴다
struct Engines {
    environment: Option<Environment>,
    main: Option<Engine>,
    cyrillic: Option<Engine>,
}

// 모델 하나는 한 번에 하나만 돌린다(잠금이 곧 순서 기다리기)
static ENGINES: Mutex<Engines> = Mutex::new(Engines { environment: None, main: None, cyrillic: None });

/// 그림을 읽어 줄마다 글과 자리(받은 그림 기준 픽셀)를 돌려준다. 오래 걸릴 수 있으니 UI 스레드에서 부르지 않는다
pub fn read(image: &RgbaImage, cyrillic: bool) -> Result<Vec<OcrLine>, String> {
    if image.width() == 0 || image.height() == 0 {
        return Ok(Vec::new());
    }
    // 아주 작은 글은 키워서 넘긴다
    let factor: u32 = if image.height() < 40 { 2 } else { 1 };
    let source = if factor == 1 {
        Rgb::from_rgba(image)
    } else {
        let scaled = image::imageops::resize(image, image.width() * factor, image.height() * factor, image::imageops::FilterType::CatmullRom);
        Rgb::from_rgba(&scaled)
    };

    let mut engines = ENGINES.lock().unwrap_or_else(|e| e.into_inner());
    // 창이 안 보이는 트레이 프로그램은 Windows 가 절전 코어로 돌려 3~4배 느려진다(실측 0.17초 → 0.6초).
    // 읽는 동안만 절전 제한을 풀고, 끝나면 Windows 가 정하게 되돌린다
    let _throttle = ThrottleOff::new();

    let engines = &mut *engines;
    if engines.environment.is_none() {
        let environment = ort::init().with_name("SnapTranslate").build().map_err(|e| load_error(&e))?;
        engines.environment = Some(environment);
    }
    let environment = engines.environment.as_ref().expect("위에서 만들었다");
    let slot = if cyrillic { &mut engines.cyrillic } else { &mut engines.main };
    if slot.is_none() {
        let (recognizer, keys) = if cyrillic { (&CYRILLIC_RECOGNIZER, &CYRILLIC_KEYS) } else { (&RECOGNIZER, &KEYS) };
        *slot = Some(Engine::load(environment, recognizer, keys)?);
    }
    let engine = slot.as_mut().expect("위에서 불렀다");

    let blocks = engine.detect(&source).map_err(|e| {
        crate::debuglog::error("PaddleOCR 읽기", &e);
        format!("PaddleOCR 로 읽지 못했습니다: {e}")
    })?;
    let mut lines = Vec::new();
    let factor = factor as f32;
    for block in blocks {
        let text = block.text.trim();
        // 읽지 못하는 문자(한글 등)의 줄은 ":" 같은 부호만 남으므로 버린다
        if !text.chars().any(char::is_alphanumeric) {
            continue;
        }
        let xs = block.points.iter().map(|p| p.0);
        let ys = block.points.iter().map(|p| p.1);
        let (left, right) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
        let (top, bottom) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
        lines.push(OcrLine {
            left: left as f32 / factor,
            top: top as f32 / factor,
            right: right as f32 / factor,
            bottom: bottom as f32 / factor,
            text: text.to_string(),
        });
    }
    Ok(lines)
}

fn load_error(e: &dyn std::fmt::Display) -> String {
    crate::debuglog::error("PaddleOCR 모델 불러오기", e);
    format!("PaddleOCR 모델을 불러오지 못했습니다: {e}")
}

/// 읽는 동안 절전 제한(EcoQoS)을 끄고, 끝나면(오류가 나도) 되돌린다
struct ThrottleOff;

impl ThrottleOff {
    fn new() -> Self {
        set_power_throttling(false);
        ThrottleOff
    }
}

impl Drop for ThrottleOff {
    fn drop(&mut self) {
        set_power_throttling(true);
    }
}

/// allow=false 면 이 프로그램을 절전 코어로 늦추지 않게 하고, true 면 Windows 기본 동작으로 되돌린다
#[cfg(windows)]
fn set_power_throttling(allow: bool) {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        ProcessPowerThrottling, SetProcessInformation,
    };
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if allow { 0 } else { PROCESS_POWER_THROTTLING_EXECUTION_SPEED },
        StateMask: 0,
    };
    // 실패해도(오래된 Windows 등) 느릴 뿐이므로 결과는 보지 않는다
    unsafe {
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const PROCESS_POWER_THROTTLING_STATE as *const std::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

#[cfg(not(windows))]
fn set_power_throttling(_allow: bool) {}

// ───────────────────────── 엔진(RapidOcrNet 을 옮긴 부분) ─────────────────────────

// RapidOcrOptions.PPOCRv6 with { LimitSideLen = 0 } 의 값
const MAX_SIDE_LEN: i32 = 2000;
const MIN_SIDE_LEN: i32 = 30;
/// 짧은 변을 키운 뒤에도 넘지 않게 하는 긴 변 상한(RapidOcrNet 에는 없는 보호)
const MAX_SIDE_LIMIT: i32 = MAX_SIDE_LEN * 2;
const WIDTH_HEIGHT_RATIO: f32 = 8.0;
const MIN_HEIGHT: i32 = 30;
const TEXT_SCORE: f32 = 0.5;
const CLS_THRESH: f32 = 0.9;
const BOX_SCORE_THRESH: f32 = 0.5;
const BOX_THRESH: f32 = 0.3;
const UNCLIP_RATIO: f32 = 1.6;

// 글자 위치 모델 정규화. C# 판은 경로를 주는 InitModels 를 써서 RapidOcrNet 기본값(ImageNet)이 들어갔다.
// PP-OCRv6 모델 묶음(RapidOcrModelSet.PPOCRv6Small)의 127.5/127.5 가 아니다
const DET_MEAN: [f32; 3] = [0.485 * 255.0, 0.456 * 255.0, 0.406 * 255.0];
const DET_NORM: [f32; 3] = [1.0 / 0.229 / 255.0, 1.0 / 0.224 / 255.0, 1.0 / 0.225 / 255.0];
// 방향·글자 모델 정규화
const HALF_MEAN: [f32; 3] = [127.5, 127.5, 127.5];
const HALF_NORM: [f32; 3] = [1.0 / 127.5, 1.0 / 127.5, 1.0 / 127.5];

const REC_HEIGHT: usize = 48;

/// 찾은 글 한 줄. points 는 원래 그림 기준 네 꼭짓점(왼위·오위·오아래·왼아래)
struct Block {
    points: [(i32, i32); 4],
    text: String,
}

struct Engine {
    det: Session,
    cls: Session,
    rec: Session,
    keys: Vec<String>,
    cls_width: usize,
    cls_height: usize,
}

impl Engine {
    fn load(environment: &Environment, recognizer: &ModelFile, keys: &ModelFile) -> Result<Engine, String> {
        for file in [&DETECTOR, &CLASSIFIER, recognizer, keys] {
            if !path_of(file).is_file() {
                return Err("PaddleOCR 모델이 설치되어 있지 않습니다. 설정에서 모델을 내려받으세요.".to_string());
            }
        }
        // 스레드를 CPU 수만큼 쓰면 오히려 느리다(실측 28코어: 전부 1.7초, 4개 0.4초)
        let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let threads = (cpus / 2).clamp(1, 4);
        let open = |file: &ModelFile| -> Result<Session, String> {
            Session::builder(environment)
                .map_err(|e| load_error(&e))?
                .with_optimization_level(GraphOptimizationLevel::Level2)
                .map_err(|e| load_error(&e))?
                .with_intra_threads(threads)
                .map_err(|e| load_error(&e))?
                .with_inter_threads(threads)
                .map_err(|e| load_error(&e))?
                .commit_from_file(path_of(file))
                .map_err(|e| load_error(&format!("{}: {e}", file.name)))
        };
        let det = open(&DETECTOR)?;
        let cls = open(&CLASSIFIER)?;
        let rec = open(recognizer)?;

        // 방향 모델 입력 크기는 모델에 적힌 값(PP-LCNet 은 80×160), 없으면(가변) 48×192
        let (mut cls_height, mut cls_width) = (48usize, 192usize);
        if let Some(shape) = cls.inputs().first().and_then(|input| input.dtype().tensor_shape()) {
            if shape.len() == 4 {
                if shape[2] > 0 {
                    cls_height = shape[2] as usize;
                }
                if shape[3] > 0 {
                    cls_width = shape[3] as usize;
                }
            }
        }

        // 글자 목록: 0번은 빈칸(CTC blank), 사전 줄들, 마지막에 띄어쓰기
        let text = std::fs::read_to_string(path_of(keys)).map_err(|e| load_error(&format!("{}: {e}", keys.name)))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let mut keys = vec!["#".to_string()];
        keys.extend(text.lines().map(str::to_string));
        keys.push(" ".to_string());

        Ok(Engine { det, cls, rec, keys, cls_width, cls_height })
    }

    /// RapidOcr.Detect 와 같은 순서: 크기 맞추기 → 글자 위치 → 잘라 내기 → 방향 → 글자 읽기 → 걸러 내기
    fn detect(&mut self, origin: &Rgb) -> Result<Vec<Block>, String> {
        // 긴 변 2000 이하, 짧은 변 30 이상, 32 의 배수로(PrepareDetectorInput)
        let bounded_owned = resize_within_bounds(origin);
        let bounded = bounded_owned.as_ref().unwrap_or(origin);
        // 너무 납작하거나 낮은 그림은 위아래에 흰 띠를 붙인다
        let (letterboxed_owned, letterbox_top) = vertical_letterbox(bounded);
        let src = letterboxed_owned.as_ref().unwrap_or(bounded);
        let bound_ratio_w = origin.w as f32 / bounded.w as f32;
        let bound_ratio_h = origin.h as f32 / bounded.h as f32;

        // LimitSideLen = 0: 키우지 않고 32 의 배수로만 맞춘다
        let dst_w = round_to_32(src.w as i32);
        let dst_h = round_to_32(src.h as i32);
        let scale_w = dst_w as f32 / src.w as f32;
        let scale_h = dst_h as f32 / src.h as f32;

        let boxes = self.text_boxes(src, dst_w as usize, dst_h as usize, scale_w, scale_h)?;

        let mut blocks = Vec::new();
        for points in boxes {
            let Some(mut part) = rotate_crop(src, &points) else { continue };
            let (index, score) = self.angle(&part)?;
            // 방향 모델이 충분히 확신할 때만 뒤집는다
            if index == 1 && score >= CLS_THRESH {
                part = rotate_180(&part);
            }
            let (chars, scores) = self.text_line(&part)?;
            // 글이 비었거나 글자 점수 평균이 낮으면 버린다
            if chars.is_empty() {
                continue;
            }
            let text: String = chars.concat();
            if text.trim().is_empty() {
                continue;
            }
            if TEXT_SCORE > 0.0 && !scores.is_empty() {
                let sum: f32 = scores.iter().sum();
                if sum / (scores.len() as f32) < TEXT_SCORE {
                    continue;
                }
            }
            // 위아래 띠·크기 맞춤을 되돌려 원래 그림 좌표로
            let map = |(x, y): (i32, i32)| -> (i32, i32) {
                let fx = x as f32 * bound_ratio_w;
                let fy = (y - letterbox_top) as f32 * bound_ratio_h;
                ((fx.round_ties_even() as i32).clamp(0, origin.w as i32), (fy.round_ties_even() as i32).clamp(0, origin.h as i32))
            };
            blocks.push(Block { points: [map(points[0]), map(points[1]), map(points[2]), map(points[3])], text });
        }
        Ok(blocks)
    }

    /// 글자 위치 모델(DB)을 돌려 글 줄 상자를 읽는 순서대로 돌려준다(TextDetector.GetTextBoxes)
    fn text_boxes(&mut self, src: &Rgb, dst_w: usize, dst_h: usize, scale_w: f32, scale_h: f32) -> Result<Vec<[(i32, i32); 4]>, String> {
        let resized = if dst_w == src.w && dst_h == src.h { src.clone() } else { resize(src, dst_w, dst_h) };
        let input = to_tensor(&resized, &DET_MEAN, &DET_NORM)?;
        let outputs = self.det.run(ort::inputs![input]).map_err(|e| e.to_string())?;
        let (_, pred) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        if pred.len() < dst_w * dst_h {
            return Err("글자 위치 모델의 결과 크기가 맞지 않습니다".to_string());
        }
        let (rows, cols) = (dst_h, dst_w);

        // 확률(0~255)과 0.3 넘는 곳 표시
        let mut pred_map = vec![0u8; rows * cols];
        let mut mask = vec![0u8; rows * cols];
        for i in 0..rows * cols {
            let f = pred[i];
            pred_map[i] = (f * 255.0).round_ties_even() as u8;
            mask[i] = u8::from(f > BOX_THRESH);
        }
        // 표시를 사방 1픽셀 넓힌다(Skia Dilate 1)
        let mut grid: Vec<i32> = vec![0; rows * cols];
        for y in 0..rows {
            for x in 0..cols {
                let mut on = false;
                'near: for yy in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                    for xx in x.saturating_sub(1)..=(x + 1).min(cols - 1) {
                        if mask[yy * cols + xx] != 0 {
                            on = true;
                            break 'near;
                        }
                    }
                }
                grid[y * cols + x] = i32::from(on);
            }
        }

        let mut boxes: Vec<[(i32, i32); 4]> = Vec::new();
        for contour in find_contours(&mut grid, cols, rows) {
            let contour = approx_poly_dp(&contour, 1.0);
            if contour.len() <= 2 {
                continue;
            }
            let Some((mini, side)) = mini_box(&contour) else { continue };
            if side.is_nan() || side < 3.0 {
                continue;
            }
            let score = box_score(&contour, &pred_map, cols, rows);
            if score < BOX_SCORE_THRESH as f64 {
                continue;
            }
            let Some(clip) = unclip(&mini, UNCLIP_RATIO) else { continue };
            let Some((clip_box, side)) = mini_box(&clip) else { continue };
            if side.is_nan() || side < 3.0 + 2.0 {
                continue;
            }
            let mut points = [(0i32, 0i32); 4];
            for (j, p) in clip_box.iter().enumerate() {
                let x = (p.x / scale_w) as i32;
                let y = (p.y / scale_h) as i32;
                points[j] = (x.clamp(0, src.w as i32), y.clamp(0, src.h as i32));
            }
            boxes.push(points);
        }
        Ok(sort_reading_order(boxes))
    }

    /// 글 줄 그림이 뒤집혔는지(1) 아닌지(0)와 그 점수(TextClassifier.GetAngle, 비율 유지)
    fn angle(&mut self, part: &Rgb) -> Result<(usize, f32), String> {
        let (w, h) = (self.cls_width, self.cls_height);
        let ratio = part.w as f32 / part.h as f32;
        let resized_w = ((h as f32 * ratio).ceil() as usize).min(w).max(1);
        let resized = resize(part, resized_w, h);
        // 남는 오른쪽은 회색(정규화하면 0)으로 채운다
        let mut canvas = Rgb::filled(w, h, 128);
        for y in 0..h {
            let from = &resized.px[y * resized_w * 3..(y + 1) * resized_w * 3];
            canvas.px[y * w * 3..y * w * 3 + resized_w * 3].copy_from_slice(from);
        }
        let input = to_tensor(&canvas, &HALF_MEAN, &HALF_NORM)?;
        let outputs = self.cls.run(ort::inputs![input]).map_err(|e| e.to_string())?;
        let (_, scores) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let mut index = 0;
        let mut best = scores.first().copied().unwrap_or(0.0);
        for (i, &s) in scores.iter().enumerate().take(2).skip(1) {
            if s > best {
                index = i;
                best = s;
            }
        }
        Ok((index, best))
    }

    /// 글 줄 하나를 읽는다(TextRecognizer.GetTextLine): 높이 48 로 맞추고 CTC 로 글자를 고른다
    fn text_line(&mut self, part: &Rgb) -> Result<(Vec<String>, Vec<f32>), String> {
        let scale = REC_HEIGHT as f32 / part.h as f32;
        let dst_w = (part.w as f32 * scale) as usize;
        if dst_w == 0 {
            return Ok((Vec::new(), Vec::new()));
        }
        let resized = resize(part, dst_w, REC_HEIGHT);
        let input = to_tensor(&resized, &HALF_MEAN, &HALF_NORM)?;
        let outputs = self.rec.run(ort::inputs![input]).map_err(|e| e.to_string())?;
        let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        if shape.len() != 3 {
            return Err("글자 모델의 결과 모양이 맞지 않습니다".to_string());
        }
        let (steps, classes) = (shape[1] as usize, shape[2] as usize);
        let mut chars = Vec::new();
        let mut scores = Vec::new();
        let mut last = 0usize;
        for i in 0..steps {
            let row = &data[i * classes..(i + 1) * classes];
            let mut best = 0usize;
            let mut best_value = f32::NEG_INFINITY;
            for (j, &v) in row.iter().enumerate() {
                if v > best_value {
                    best = j;
                    best_value = v;
                }
            }
            // 0 은 빈칸, 바로 앞과 같은 글자는 한 번만
            if best > 0 && best < self.keys.len() && !(i > 0 && best == last) {
                scores.push(best_value);
                chars.push(self.keys[best].clone());
            }
            last = best;
        }
        Ok((chars, scores))
    }
}

/// 그림을 [1, 3, h, w] 텐서로. 채널은 B, G, R 순서(OcrUtils.SubtractMeanNormalize)
fn to_tensor(img: &Rgb, mean: &[f32; 3], norm: &[f32; 3]) -> Result<Tensor<f32>, String> {
    let plane = img.w * img.h;
    let mut data = vec![0f32; 3 * plane];
    for p in 0..plane {
        let r = img.px[p * 3];
        let g = img.px[p * 3 + 1];
        let b = img.px[p * 3 + 2];
        data[p] = (b as f32 - mean[0]) * norm[0];
        data[plane + p] = (g as f32 - mean[1]) * norm[1];
        data[2 * plane + p] = (r as f32 - mean[2]) * norm[2];
    }
    Tensor::from_array(([1usize, 3, img.h, img.w], data)).map_err(|e| e.to_string())
}

// ───────────────────────── 그림 다루기(Skia 와 같게) ─────────────────────────

/// 8비트 RGB 그림. 원본은 화면 캡처라 투명도는 버린다
#[derive(Clone)]
struct Rgb {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Rgb {
    fn filled(w: usize, h: usize, value: u8) -> Rgb {
        Rgb { w, h, px: vec![value; w * h * 3] }
    }

    fn from_rgba(img: &RgbaImage) -> Rgb {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let mut px = Vec::with_capacity(w * h * 3);
        for p in img.pixels() {
            px.extend_from_slice(&p.0[..3]);
        }
        Rgb { w, h, px }
    }
}

/// Mitchell(B = C = 1/3) 보간 가중치. RapidOcrNet 은 모든 크기 바꾸기·회전에 Skia 의 이 보간을 쓴다
fn mitchell(x: f32) -> f32 {
    const B: f32 = 1.0 / 3.0;
    const C: f32 = 1.0 / 3.0;
    let x = x.abs();
    if x < 1.0 {
        ((12.0 - 9.0 * B - 6.0 * C) * x * x * x + (-18.0 + 12.0 * B + 6.0 * C) * x * x + (6.0 - 2.0 * B)) / 6.0
    } else if x < 2.0 {
        ((-B - 6.0 * C) * x * x * x + (6.0 * B + 30.0 * C) * x * x + (-12.0 * B - 48.0 * C) * x + (8.0 * B + 24.0 * C)) / 6.0
    } else {
        0.0
    }
}

/// (sx, sy) 자리(픽셀 가운데가 .5)의 색을 4×4 Mitchell 로 구한다. 가장자리 밖은 가장자리 색(Skia clamp)
fn sample(src: &Rgb, sx: f32, sy: f32, out: &mut [u8]) {
    let cx = sx - 0.5;
    let cy = sy - 0.5;
    let x0 = cx.floor();
    let y0 = cy.floor();
    let tx = cx - x0;
    let ty = cy - y0;
    let wx = [mitchell(tx + 1.0), mitchell(tx), mitchell(1.0 - tx), mitchell(2.0 - tx)];
    let wy = [mitchell(ty + 1.0), mitchell(ty), mitchell(1.0 - ty), mitchell(2.0 - ty)];
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (max_x, max_y) = (src.w as i64 - 1, src.h as i64 - 1);
    let mut acc = [0f32; 3];
    for (j, wyj) in wy.iter().enumerate() {
        let yy = (y0 - 1 + j as i64).clamp(0, max_y) as usize;
        let row = &src.px[yy * src.w * 3..(yy + 1) * src.w * 3];
        let mut line = [0f32; 3];
        for (i, wxi) in wx.iter().enumerate() {
            let xx = (x0 - 1 + i as i64).clamp(0, max_x) as usize;
            let p = &row[xx * 3..xx * 3 + 3];
            line[0] += wxi * p[0] as f32;
            line[1] += wxi * p[1] as f32;
            line[2] += wxi * p[2] as f32;
        }
        acc[0] += wyj * line[0];
        acc[1] += wyj * line[1];
        acc[2] += wyj * line[2];
    }
    for c in 0..3 {
        out[c] = (acc[c].clamp(0.0, 255.0) + 0.5) as u8;
    }
}

/// map(가운데 좌표 x, y) → 원본 좌표 로 새 그림을 채운다
fn remap(src: &Rgb, w: usize, h: usize, map: impl Fn(f32, f32) -> (f32, f32)) -> Rgb {
    let mut dst = Rgb::filled(w, h, 0);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = map(x as f32 + 0.5, y as f32 + 0.5);
            let i = (y * w + x) * 3;
            sample(src, sx, sy, &mut dst.px[i..i + 3]);
        }
    }
    dst
}

/// SKBitmap.Resize(Mitchell) 와 같은 크기 바꾸기. 같은 크기면 그대로 복사
fn resize(src: &Rgb, w: usize, h: usize) -> Rgb {
    if w == src.w && h == src.h {
        return src.clone();
    }
    let sx = src.w as f32 / w as f32;
    let sy = src.h as f32 / h as f32;
    remap(src, w, h, |x, y| (x * sx, y * sy))
}

/// 180도 돌리기(OcrUtils.BitmapRotateClockWise180). Skia 는 정수 회전에도 Mitchell 을 거쳐 조금 흐려진다
fn rotate_180(src: &Rgb) -> Rgb {
    let (w, h) = (src.w as f32, src.h as f32);
    remap(src, src.w, src.h, |x, y| (w - x, h - y))
}

/// 시계 방향 90도 돌리기(OcrUtils.BitmapRotateClockWise90)
fn rotate_90(src: &Rgb) -> Rgb {
    let new_w = src.h as f32;
    remap(src, src.h, src.w, |x, y| (y, new_w - x))
}

fn round_to_32(value: i32) -> i32 {
    // C# Math.Round 는 .5 를 짝수 쪽으로 보낸다
    let rounded = (value as f64 / 32.0).round_ties_even() as i32 * 32;
    rounded.max(32)
}

/// 긴 변이 2000 을 넘으면 줄이고, 짧은 변이 30 보다 작으면 키운 뒤 32 의 배수로(OcrUtils.ResizeImageWithinBounds).
/// 크기가 그대로면 None
fn resize_within_bounds(src: &Rgb) -> Option<Rgb> {
    let (mut w, mut h) = (src.w as i32, src.h as i32);
    let max_v = w.max(h);
    if max_v > MAX_SIDE_LEN {
        let ratio = MAX_SIDE_LEN as f32 / max_v as f32;
        w = (w as f32 * ratio) as i32;
        h = (h as f32 * ratio) as i32;
    }
    let min_v = w.min(h);
    if min_v < MIN_SIDE_LEN {
        let ratio = MIN_SIDE_LEN as f32 / min_v.max(1) as f32;
        w = (w as f32 * ratio) as i32;
        h = (h as f32 * ratio) as i32;
    }
    // 아주 가늘고 긴 그림(예: 3840×5)은 짧은 변을 키우면 긴 변이 수만 픽셀이 되어 메모리가 터진다.
    // 긴 변이 MAX_SIDE_LIMIT 를 넘으면 비율을 지켜 다시 줄인다(보통 그림은 해당 없음)
    let max_v = w.max(h);
    if max_v > MAX_SIDE_LIMIT {
        let ratio = MAX_SIDE_LIMIT as f32 / max_v as f32;
        w = ((w as f32 * ratio) as i32).max(1);
        h = ((h as f32 * ratio) as i32).max(1);
        if w >= h {
            // 가로로 긴 그림은 높이를 32 로 늘리지 않는다(글자가 세로로 찌그러진다).
            // 모자란 높이는 vertical_letterbox 가 위아래 흰 띠로 채운다
            let w = round_to_32(w).min(MAX_SIDE_LIMIT) as usize;
            let h = h as usize;
            return if w == src.w && h == src.h { None } else { Some(resize(src, w, h)) };
        }
    }
    let (w, h) = (round_to_32(w) as usize, round_to_32(h) as usize);
    if w == src.w && h == src.h { None } else { Some(resize(src, w, h)) }
}

/// 가로가 세로의 8배를 넘거나 높이가 30 이하면 위아래에 흰 띠를 붙인다(OcrUtils.ApplyVerticalLetterbox).
/// (새 그림, 위 띠 높이). 붙이지 않으면 (None, 0)
fn vertical_letterbox(src: &Rgb) -> (Option<Rgb>, i32) {
    let (w, h) = (src.w as i32, src.h as i32);
    let use_limit_ratio = WIDTH_HEIGHT_RATIO > 0.0 && (w as f32 / h as f32 > WIDTH_HEIGHT_RATIO);
    let too_short = h <= MIN_HEIGHT;
    if !use_limit_ratio && !too_short {
        return (None, 0);
    }
    let reference_width = if WIDTH_HEIGHT_RATIO > 0.0 { (w as f32 / WIDTH_HEIGHT_RATIO) as i32 } else { MIN_HEIGHT };
    let new_h = reference_width.max(MIN_HEIGHT) * 2;
    let pad = (new_h - h).abs() / 2;
    if pad <= 0 {
        return (None, 0);
    }
    // Skia 는 정수 위치에 그려도 Mitchell 을 거친다
    let mut out = Rgb::filled(src.w, src.h + 2 * pad as usize, 255);
    let pad_f = pad as f32;
    for y in 0..src.h {
        let dy = y + pad as usize;
        for x in 0..src.w {
            let i = (dy * src.w + x) * 3;
            sample(src, x as f32 + 0.5, dy as f32 + 0.5 - pad_f, &mut out.px[i..i + 3]);
        }
    }
    (Some(out), pad)
}

/// 상자 네 꼭짓점 부분을 반듯하게 펴서 잘라 낸다(OcrUtils.GetRotateCropImage). 세로로 긴 줄은 90도 돌린다
fn rotate_crop(src: &Rgb, points: &[(i32, i32); 4]) -> Option<Rgb> {
    let left = points.iter().map(|p| p.0).min()?;
    let right = points.iter().map(|p| p.0).max()?;
    let top = points.iter().map(|p| p.1).min()?;
    let bottom = points.iter().map(|p| p.1).max()?;
    if right <= left || bottom <= top {
        return None;
    }
    let (crop_w, crop_h) = ((right - left) as usize, (bottom - top) as usize);
    let mut crop = Rgb::filled(crop_w, crop_h, 0);
    for y in 0..crop_h {
        let from = ((top as usize + y) * src.w + left as usize) * 3;
        crop.px[y * crop_w * 3..(y + 1) * crop_w * 3].copy_from_slice(&src.px[from..from + crop_w * 3]);
    }
    let p: Vec<(f32, f32)> = points.iter().map(|&(x, y)| ((x - left) as f32, (y - top) as f32)).collect();
    let (d01x, d01y) = (points[0].0 - points[1].0, points[0].1 - points[1].1);
    let (d03x, d03y) = (points[0].0 - points[3].0, points[0].1 - points[3].1);
    let part_w = ((d01x * d01x + d01y * d01y) as f64).sqrt() as usize;
    let part_h = ((d03x * d03x + d03y * d03y) as f64).sqrt() as usize;

    let part = match perspective(&p, part_w as f32, part_h as f32) {
        // 반듯한 상자는 원근 변환이 항등이라 자른 그림을 그대로 쓴다
        None => crop,
        Some(m) => {
            if part_w == 0 || part_h == 0 {
                return None;
            }
            remap(&crop, part_w, part_h, |x, y| {
                let z = m[6] * x + m[7] * y + m[8];
                ((m[0] * x + m[1] * y + m[2]) / z, (m[3] * x + m[4] * y + m[5]) / z)
            })
        }
    };
    if part.h as f64 >= part.w as f64 * 1.5 { Some(rotate_90(&part)) } else { Some(part) }
}

/// (0,0)-(w,h) 직사각형을 네 점으로 보내는 원근 행렬(OcrUtils.GetPerspectiveTransform 의 역행렬 전).
/// Skia 가 그릴 때 쓰는 "결과 픽셀 → 원본 위치" 행렬이 바로 이것이다. 항등 행렬이면 None
fn perspective(p: &[(f32, f32)], w: f32, h: f32) -> Option<[f32; 9]> {
    let (x1, y1) = p[0];
    let (x2, y2) = p[1];
    let (x3, y3) = p[2];
    let (x4, y4) = p[3];
    let dw = x2 * y3 * w + y2 * x4 * w - y3 * x4 * w - x2 * y4 * w - y2 * w * x3 + y4 * w * x3;
    let dh = x2 * y3 * h + y2 * x4 * h - y3 * x4 * h - x2 * y4 * h - y2 * h * x3 + y4 * h * x3;
    let scale_x = (y1 * x2 * x4 - x1 * y2 * x4 + x1 * y3 * x4 - x2 * y3 * x4 - y1 * x2 * x3 + x1 * y2 * x3 - x1 * y4 * x3 + x2 * y4 * x3) / dw;
    let skew_x = (-x1 * x2 * y3 - y1 * x2 * x4 + x2 * y3 * x4 + x1 * x2 * y4 + x1 * y2 * x3 + y1 * x4 * x3 - y2 * x4 * x3 - x1 * y4 * x3) / dh;
    let trans_x = x1;
    let skew_y = (-y1 * x2 * y3 + x1 * y2 * y3 + y1 * y3 * x4 - y2 * y3 * x4 + y1 * x2 * y4 - x1 * y2 * y4 - y1 * y4 * x3 + y2 * y4 * x3) / dw;
    let scale_y = (-y1 * x2 * y3 - y1 * y2 * x4 + y1 * y3 * x4 + x1 * y2 * y4 - x1 * y3 * y4 + x2 * y3 * y4 + y1 * y2 * x3 - y2 * y4 * x3) / dh;
    let trans_y = y1;
    let persp0 = (x1 * y3 - x2 * y3 + y1 * x4 - y2 * x4 - x1 * y4 + x2 * y4 - y1 * x3 + y2 * x3) / dw;
    let persp1 = (-y1 * x2 + x1 * y2 - x1 * y3 - y2 * x4 + y3 * x4 + x2 * y4 + y1 * x3 - y4 * x3) / dh;
    let m = [scale_x, skew_x, trans_x, skew_y, scale_y, trans_y, persp0, persp1, 1.0];
    // C# 은 역행렬을 못 구하면 항등 행렬을 쓴다(= 자른 그림 그대로)
    let det = m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6]);
    if !m.iter().all(|v| v.is_finite()) || det == 0.0 || !det.is_finite() {
        return None;
    }
    if m == [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
        return None;
    }
    Some(m)
}

// ───────────────────────── 글자 위치 뒤처리(DB) ─────────────────────────

#[derive(Clone, Copy, PartialEq, Debug)]
struct Pt {
    x: f32,
    y: f32,
}

/// 읽는 순서로 줄 세우기: 위에서 아래로, 왼위 꼭짓점 y 가 10 픽셀 안이면 같은 줄로 보고 왼쪽부터
fn sort_reading_order(mut boxes: Vec<[(i32, i32); 4]>) -> Vec<[(i32, i32); 4]> {
    if boxes.len() < 2 {
        return boxes;
    }
    boxes.sort_by_key(|b| b[0].1);
    let mut line = vec![0usize; boxes.len()];
    for i in 1..boxes.len() {
        let dy = boxes[i][0].1 - boxes[i - 1][0].1;
        line[i] = if dy >= 10 { line[i - 1] + 1 } else { line[i - 1] };
    }
    let mut keyed: Vec<(usize, [(i32, i32); 4])> = line.into_iter().zip(boxes).collect();
    keyed.sort_by_key(|(line, b)| (*line, b[0].0));
    keyed.into_iter().map(|(_, b)| b).collect()
}

/// 이웃 번호(반시계 방향)
fn neighbor(i: i32, j: i32, id: i32) -> (i32, i32) {
    match id {
        0 => (i, j + 1),
        1 => (i - 1, j + 1),
        2 => (i - 1, j),
        3 => (i - 1, j - 1),
        4 => (i, j - 1),
        5 => (i + 1, j - 1),
        6 => (i + 1, j),
        _ => (i + 1, j + 1),
    }
}

fn neighbor_id(i0: i32, j0: i32, i: i32, j: i32) -> i32 {
    match (i - i0, j - j0) {
        (0, 1) => 0,
        (-1, 1) => 1,
        (-1, 0) => 2,
        (-1, -1) => 3,
        (0, -1) => 4,
        (1, -1) => 5,
        (1, 0) => 6,
        (1, 1) => 7,
        _ => -1,
    }
}

/// (i, j) 둘레에서 (i2, j2) 다음부터 반시계(ccw=true) 또는 시계 방향으로 처음 만나는 0 아닌 픽셀
fn first_non_zero(f: &[i32], w: i32, i0: i32, j0: i32, i: i32, j: i32, offset: i32, ccw: bool) -> Option<(i32, i32)> {
    let id = neighbor_id(i0, j0, i, j);
    for k in 0..8 {
        let kk = if ccw { (k + id + offset + 16) % 8 } else { (-k + id - offset + 16) % 8 };
        let (i1, j1) = neighbor(i0, j0, kk);
        if f[(i1 * w + j1) as usize] != 0 {
            return Some((i1, j1));
        }
    }
    None
}

/// 이진 그림의 바깥 윤곽선들(Suzuki-Abe, RapidOcrNet 의 PContour.FindContours). f 는 바뀐다
fn find_contours(f: &mut [i32], w: usize, h: usize) -> Vec<Vec<Pt>> {
    let (w, h) = (w as i32, h as i32);
    let mut contours = Vec::new();
    if w < 3 || h < 3 {
        return contours;
    }
    // 테두리는 0 으로 본다
    for i in 1..h - 1 {
        f[(i * w) as usize] = 0;
        f[(i * w + w - 1) as usize] = 0;
    }
    for i in 0..w {
        f[i as usize] = 0;
        f[(w * h - 1 - i) as usize] = 0;
    }
    let mut nbd = 1;
    for i in 1..h - 1 {
        for j in 1..w - 1 {
            let at = (i * w + j) as usize;
            let v = f[at];
            if v == 0 {
                continue;
            }
            let (i2, j2);
            if v == 1 && f[at - 1] == 0 {
                nbd += 1;
                (i2, j2) = (i, j - 1);
            } else if v >= 1 && f[at + 1] == 0 {
                nbd += 1;
                (i2, j2) = (i, j + 1);
            } else {
                continue;
            }
            let is_hole = j2 == j + 1;
            let mut points = vec![Pt { x: j as f32, y: i as f32 }];
            match first_non_zero(f, w, i, j, i2, j2, 0, false) {
                None => f[at] = -nbd,
                Some((i1, j1)) => {
                    let (mut i2, mut j2) = (i1, j1);
                    let (mut i3, mut j3) = (i, j);
                    loop {
                        let Some((i4, j4)) = first_non_zero(f, w, i3, j3, i2, j2, 1, true) else { break };
                        points.push(Pt { x: j4 as f32, y: i4 as f32 });
                        let at3 = (i3 * w + j3) as usize;
                        if f[at3 + 1] == 0 {
                            f[at3] = -nbd;
                        } else if f[at3] == 1 {
                            f[at3] = nbd;
                        }
                        if i4 == i && j4 == j && i3 == i1 && j3 == j1 {
                            break;
                        }
                        (i2, j2) = (i3, j3);
                        (i3, j3) = (i4, j4);
                    }
                }
            }
            if !is_hole {
                contours.push(points);
            }
        }
    }
    contours
}

fn point_distance_to_segment(p: Pt, p0: Pt, p1: Pt) -> f32 {
    let a = p.x - p0.x;
    let b = p.y - p0.y;
    let c = p1.x - p0.x;
    let d = p1.y - p0.y;
    let dot = a * c + b * d;
    let len_sq = c * c + d * d;
    let param = if len_sq != 0.0 { dot / len_sq } else { -1.0 };
    let (xx, yy) = if param < 0.0 {
        (p0.x, p0.y)
    } else if param > 1.0 {
        (p1.x, p1.y)
    } else {
        (p0.x + param * c, p0.y + param * d)
    };
    let dx = p.x - xx;
    let dy = p.y - yy;
    (dx * dx + dy * dy).sqrt()
}

/// Douglas-Peucker 로 윤곽선 점 줄이기(PContour.ApproxPolyDP)
fn approx_poly_dp(line: &[Pt], epsilon: f32) -> Vec<Pt> {
    if line.len() <= 2 {
        return line.to_vec();
    }
    let first = line[0];
    let last = line[line.len() - 1];
    let mut dmax = 0f32;
    let mut argmax = 0usize;
    for (i, &p) in line.iter().enumerate().take(line.len() - 1).skip(1) {
        let d = point_distance_to_segment(p, first, last);
        if d > dmax {
            dmax = d;
            argmax = i;
        }
    }
    if dmax > epsilon {
        let mut left = approx_poly_dp(&line[..=argmax], epsilon);
        let right = approx_poly_dp(&line[argmax..], epsilon);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

fn ccw(p1: Pt, p2: Pt, p3: Pt) -> bool {
    (p2.x - p1.x) * (p3.y - p1.y) > (p2.y - p1.y) * (p3.x - p1.x)
}

/// 볼록 껍질(GeometryExtensions.GrahamScan). 점 순서까지 C# 과 같게 둔다
fn graham_scan(mut points: Vec<Pt>) -> Vec<Pt> {
    use std::cmp::Ordering::Equal;
    if points.len() < 3 {
        return points;
    }
    points.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(Equal).then(a.y.partial_cmp(&b.y).unwrap_or(Equal)));
    let p0 = points[0];
    // 각도가 같은 점끼리 묶는다(처음 나온 순서), 그다음 각도순
    let mut groups: Vec<(f32, Vec<Pt>)> = Vec::new();
    for &p in &points[1..] {
        let key = (p.y - p0.y).atan2(p.x - p0.x) % std::f32::consts::PI;
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1.push(p),
            None => groups.push((key, vec![p])),
        }
    }
    groups.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Equal));
    // 같은 각도면 P0 에서 가장 먼 점만 남긴다
    let sorted: Vec<Pt> = groups
        .iter()
        .map(|(_, g)| {
            let mut best = g[0];
            let mut best_d = f32::NEG_INFINITY;
            for &p in g {
                let (dx, dy) = (p.x - p0.x, p.y - p0.y);
                let d = dx * dx + dy * dy;
                if d > best_d {
                    best_d = d;
                    best = p;
                }
            }
            best
        })
        .collect();
    if sorted.len() < 2 {
        return vec![p0, sorted[0]];
    }
    let mut stack = vec![p0, sorted[0], sorted[1]];
    for &p in &sorted[2..] {
        while stack.len() > 1 && !ccw(stack[stack.len() - 2], stack[stack.len() - 1], p) {
            stack.pop();
        }
        stack.push(p);
    }
    // C# Stack 은 위(마지막에 넣은 것)부터 나온다
    stack.reverse();
    stack
}

/// 볼록 다각형을 감싸는 가장 작은 (기운) 사각형(GeometryExtensions.ParametricPerpendicularProjection)
fn parametric_perpendicular_projection(polygon: &[Pt]) -> Vec<Pt> {
    match polygon.len() {
        0 => return Vec::new(),
        1 => return vec![polygon[0], polygon[0]],
        2 => return vec![polygon[0], polygon[1]],
        _ => {}
    }
    let n = polygon.len();
    let mut mrb = [0f32; 8];
    let mut a_min = f32::INFINITY;
    let mut j = 1usize;
    let mut k = 0usize;
    let (mut qx, mut qy) = (f32::NAN, f32::NAN);
    let (mut r0x, mut r0y) = (f32::NAN, f32::NAN);
    let (mut r1x, mut r1y) = (f32::NAN, f32::NAN);
    loop {
        let pk = polygon[k];
        let pj = polygon[j];
        let vx = pj.x - pk.x;
        let vy = pj.y - pk.y;
        let r = 1.0 / (vx * vx + vy * vy);
        let mut tmin = 1f32;
        let mut tmax = 0f32;
        let mut smax = 0f32;
        let mut l: Option<usize> = None;
        for (jj, &pj) in polygon.iter().enumerate() {
            let ux = pj.x - pk.x;
            let uy = pj.y - pk.y;
            let t = (ux * vx + uy * vy) * r;
            let ptx = t * vx + pk.x;
            let pty = t * vy + pk.y;
            let ux = ptx - pj.x;
            let uy = pty - pj.y;
            let s = ux * ux + uy * uy;
            if t < tmin {
                tmin = t;
                r0x = ptx;
                r0y = pty;
            }
            if t > tmax {
                tmax = t;
                r1x = ptx;
                r1y = pty;
            }
            if s > smax {
                smax = s;
                qx = ptx;
                qy = pty;
                l = Some(jj);
            }
        }
        if let Some(l) = l {
            let pl = polygon[l];
            let plq_x = pl.x - qx;
            let plq_y = pl.y - qy;
            let r2x = r1x + plq_x;
            let r2y = r1y + plq_y;
            let r3x = r0x + plq_x;
            let r3y = r0y + plq_y;
            let ux = r1x - r0x;
            let uy = r1y - r0y;
            let a = (ux * ux + uy * uy) * smax;
            if a < a_min {
                a_min = a;
                mrb = [r0x, r0y, r1x, r1y, r2x, r2y, r3x, r3y];
            }
        }
        k += 1;
        j = k + 1;
        if j == n {
            j = 0;
        }
        if k == n {
            break;
        }
    }
    vec![Pt { x: mrb[4], y: mrb[5] }, Pt { x: mrb[6], y: mrb[7] }, Pt { x: mrb[2], y: mrb[3] }, Pt { x: mrb[0], y: mrb[1] }]
}

fn minimum_area_rectangle(points: &[Pt]) -> Vec<Pt> {
    let mut distinct: Vec<Pt> = Vec::with_capacity(points.len());
    for &p in points {
        if !distinct.contains(&p) {
            distinct.push(p);
        }
    }
    parametric_perpendicular_projection(&graham_scan(distinct))
}

/// (가로, 세로). 점이 넷보다 적으면 NaN
fn rect_size(points: &[Pt]) -> (f32, f32) {
    if points.len() < 4 {
        return (f32::NAN, f32::NAN);
    }
    let (top_left, bottom_left, bottom_right) = (points[0], points[2], points[3]);
    let width = ((bottom_left.x - bottom_right.x).powi(2) + (bottom_left.y - bottom_right.y).powi(2)).sqrt();
    let height = ((bottom_left.x - top_left.x).powi(2) + (bottom_left.y - top_left.y).powi(2)).sqrt();
    (width, height)
}

/// 점들을 감싸는 가장 작은 사각형을 왼위·오위·오아래·왼아래 순서로, 짧은 변 길이와 함께(TextDetector.GetMiniBox)
fn mini_box(points: &[Pt]) -> Option<([Pt; 4], f32)> {
    let mut rect = minimum_area_rectangle(points);
    if rect.len() < 4 {
        return None;
    }
    let (w, h) = rect_size(&rect);
    let side = if w.is_nan() || h.is_nan() { f32::NAN } else { w.min(h) };
    // x 로 줄 세우기(같으면 순서 유지)
    rect.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    let (i1, i4) = if rect[1].y > rect[0].y { (0, 1) } else { (1, 0) };
    let (i2, i3) = if rect[3].y > rect[2].y { (2, 3) } else { (3, 2) };
    Some(([rect[i1], rect[i2], rect[i3], rect[i4]], side))
}

/// 윤곽선 안쪽의 확률 평균(TextDetector.GetScore). C# 처럼 확률 그림을 (-1, -1) 밀어 읽는다
fn box_score(contour: &[Pt], pred: &[u8], width: usize, height: usize) -> f64 {
    let mut xmin = 9999i32;
    let mut xmax = 0i32;
    let mut ymin = 9999i32;
    let mut ymax = 0i32;
    for p in contour {
        if p.x < xmin as f32 {
            xmin = p.x as i32;
        }
        if p.x > xmax as f32 {
            xmax = p.x as i32;
        }
        if p.y < ymin as f32 {
            ymin = p.y as i32;
        }
        if p.y > ymax as f32 {
            ymax = p.y as i32;
        }
    }
    let (roi_left, roi_top) = (xmin - 1, ymin - 1);
    if roi_left < 0 || roi_top < 0 || xmax > width as i32 || ymax > height as i32 || xmax < xmin || ymax < ymin {
        return 0.0;
    }
    let mask_w = (xmax - xmin + 1) as usize;
    let mask_h = (ymax - ymin + 1) as usize;
    let poly: Vec<(f64, f64)> = contour.iter().map(|p| ((p.x - xmin as f32) as f64, (p.y - ymin as f32) as f64)).collect();

    let mut sum = 0f64;
    let mut count = 0u64;
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    for row in 0..mask_h {
        // Skia 비안티앨리어싱 채우기: 줄 가운데(row + 0.5)에서 만나는 변, 0 이 아닌 감김수 구간, 끝점은 반올림
        let yc = row as f64 + 0.5;
        crossings.clear();
        for k in 0..poly.len() {
            let (ax, ay) = poly[k];
            let (bx, by) = poly[(k + 1) % poly.len()];
            let top = (ay.min(by) + 0.5).floor();
            let bottom = (ay.max(by) + 0.5).floor();
            if top == bottom || (row as f64) < top || (row as f64) >= bottom {
                continue;
            }
            let x = ax + (bx - ax) * (yc - ay) / (by - ay);
            crossings.push((x, if by > ay { 1 } else { -1 }));
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        let mut left = 0i64;
        for &(x, dir) in &crossings {
            let xi = (x + 0.5).floor() as i64;
            if winding == 0 {
                left = xi;
            }
            winding += dir;
            if winding == 0 {
                let from = left.max(0);
                let to = xi.min(mask_w as i64);
                for col in from..to {
                    let px = (roi_left as i64 + col) as usize;
                    let py = (roi_top as usize) + row;
                    sum += pred[py * width + px] as f64;
                    count += 1;
                }
            }
        }
    }
    if count == 0 { 0.0 } else { sum / count as f64 / 255.0 }
}

fn signed_polygon_area(points: &[Pt]) -> f32 {
    let mut area = 0f32;
    for i in 0..points.len() - 1 {
        area += (points[i + 1].x - points[i].x) * (points[i + 1].y + points[i].y) / 2.0;
    }
    let last = points[points.len() - 1];
    area += (points[0].x - last.x) * (points[0].y + last.y) / 2.0;
    area
}

fn length_of_points(points: &[Pt]) -> f64 {
    let mut length = 0f64;
    let (mut x0, mut y0) = (points[0].x as f64, points[0].y as f64);
    for p in &points[1..] {
        let (x1, y1) = (p.x as f64, p.y as f64);
        length += ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        (x0, y0) = (x1, y1);
    }
    let (fx, fy) = (points[0].x as f64, points[0].y as f64);
    length += ((fx - x0).powi(2) + (fy - y0).powi(2)).sqrt();
    length
}

/// 상자를 넓이·둘레 비율만큼 바깥으로 넓힌다(TextDetector.Unclip, Clipper2 둥근 모서리 오프셋)
fn unclip(box_points: &[Pt; 4], ratio: f32) -> Option<Vec<Pt>> {
    let rect = minimum_area_rectangle(box_points);
    let (w, h) = rect_size(&rect);
    if w.is_nan() || h.is_nan() {
        return None;
    }
    if h < 1.001 && w < 1.001 {
        return None;
    }
    // Clipper2 Point64: .5 는 0 에서 먼 쪽으로 반올림
    let path: Vec<(i64, i64)> = box_points.iter().map(|p| ((p.x as f64).round() as i64, (p.y as f64).round() as i64)).collect();
    let area = signed_polygon_area(box_points).abs();
    let length = length_of_points(box_points);
    let distance = (area * ratio) as f64 / length;
    let solution = offset_round(&path, distance);
    if solution.is_empty() {
        return None;
    }
    Some(solution.iter().map(|&(x, y)| Pt { x: x as i32 as f32, y: y as i32 as f32 }).collect())
}

/// Clipper2(2.0) ClipperOffset 의 닫힌 다각형 + 둥근 모서리 오프셋. 마지막 Union 정리는 볼록한 상자에선
/// 점 집합을 바꾸지 않으므로 생략한다(뒤에서 감싸는 사각형만 쓴다)
fn offset_round(input: &[(i64, i64)], delta: f64) -> Vec<(i64, i64)> {
    // 이어진 같은 점, 처음과 같은 끝 점 빼기(StripDuplicates)
    let mut path: Vec<(i64, i64)> = Vec::with_capacity(input.len());
    for &p in input {
        if path.last() != Some(&p) {
            path.push(p);
        }
    }
    if path.len() > 1 && path.last() == path.first() {
        path.pop();
    }
    let cnt = path.len();
    if cnt == 0 {
        return Vec::new();
    }
    // 넓이 부호로 방향을 본다(GetLowestPathInfo). 넓이 0 이면 그냥 양수
    let area = if cnt < 3 {
        0.0
    } else {
        let mut a = 0f64;
        let mut prev = path[cnt - 1];
        for &pt in &path {
            a += (prev.1 + pt.1) as f64 * (prev.0 - pt.0) as f64;
            prev = pt;
        }
        a * 0.5
    };
    let reversed = area != 0.0 && area < 0.0;
    let delta = if area == 0.0 { delta.abs() } else { delta };
    let group_delta = if reversed { -delta } else { delta };
    let abs_delta = group_delta.abs();
    let point = |x: f64, y: f64| -> (i64, i64) { (x.round() as i64, y.round() as i64) };

    if cnt == 1 {
        let d = group_delta.ceil() as i64;
        let (x, y) = path[0];
        return vec![(x - d, y - d), (x + d, y - d), (x + d, y + d), (x - d, y + d)];
    }
    if abs_delta < 1.0e-12 {
        return path;
    }
    let arc_tol = abs_delta * 0.002;
    let steps_per_360 = std::f64::consts::PI / (1.0 - arc_tol / abs_delta).acos();
    let mut step_sin = (2.0 * std::f64::consts::PI / steps_per_360).sin();
    let step_cos = (2.0 * std::f64::consts::PI / steps_per_360).cos();
    if group_delta < 0.0 {
        step_sin = -step_sin;
    }
    let steps_per_rad = steps_per_360 / (2.0 * std::f64::consts::PI);

    let normal = |a: (i64, i64), b: (i64, i64)| -> (f64, f64) {
        let dx = (b.0 - a.0) as f64;
        let dy = (b.1 - a.1) as f64;
        if dx == 0.0 && dy == 0.0 {
            return (0.0, 0.0);
        }
        let f = 1.0 / (dx * dx + dy * dy).sqrt();
        (dy * f, -dx * f)
    };
    let normals: Vec<(f64, f64)> = (0..cnt).map(|i| normal(path[i], path[(i + 1) % cnt])).collect();
    let perpendic = |pt: (i64, i64), n: (f64, f64)| point(pt.0 as f64 + n.0 * group_delta, pt.1 as f64 + n.1 * group_delta);

    let mut out = Vec::new();
    let mut k = cnt - 1;
    for j in 0..cnt {
        if path[j] == path[k] {
            k = j;
            continue;
        }
        let (nj, nk) = (normals[j], normals[k]);
        let sin_a = (nj.1 * nk.0 - nk.1 * nj.0).clamp(-1.0, 1.0);
        let cos_a = nj.0 * nk.0 + nj.1 * nk.1;
        if cos_a > -0.999 && sin_a * group_delta < 0.0 {
            // 오목한 곳: 세 점을 넣고 Union 이 정리하게 둔다
            out.push(perpendic(path[j], nk));
            out.push(path[j]);
            out.push(perpendic(path[j], nj));
        } else {
            // 둥근 모서리(DoRound)
            let pt = path[j];
            let mut vec = (nk.0 * group_delta, nk.1 * group_delta);
            if j == k {
                vec = (-vec.0, -vec.1);
            }
            out.push(point(pt.0 as f64 + vec.0, pt.1 as f64 + vec.1));
            let steps = (steps_per_rad * sin_a.atan2(cos_a).abs()).ceil() as i64;
            for _ in 1..steps {
                vec = (vec.0 * step_cos - step_sin * vec.1, vec.0 * step_sin + vec.1 * step_cos);
                out.push(point(pt.0 as f64 + vec.0, pt.1 as f64 + vec.1));
            }
            out.push(perpendic(pt, nj));
        }
        k = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 아주 가늘고 긴 영역도 검출 입력이 수백 MB 로 커지지 않아야 한다
    #[test]
    fn thin_strip_stays_small() {
        for (w, h) in [(3840usize, 10usize), (10, 3840), (7680, 10), (12000, 2)] {
            let src = Rgb::filled(w, h, 0);
            let bounded = resize_within_bounds(&src).unwrap_or(src);
            assert!(bounded.w as i32 <= MAX_SIDE_LIMIT && bounded.h as i32 <= MAX_SIDE_LIMIT, "{w}x{h} -> {}x{}", bounded.w, bounded.h);
            let (boxed, _) = vertical_letterbox(&bounded);
            let boxed = boxed.unwrap_or(bounded);
            assert!(boxed.w * boxed.h <= 5_000_000, "{w}x{h} -> {}x{}", boxed.w, boxed.h);
        }
    }

    /// 상한에 걸린 가로로 긴 그림은 높이를 32 로 늘리지 않아 글자가 찌그러지지 않는다
    #[test]
    fn thin_strip_keeps_aspect() {
        // 4K 화면 한 줄(3840×19)을 read() 가 2배로 키운 크기
        let src = Rgb::filled(7680, 38, 0);
        let bounded = resize_within_bounds(&src).expect("줄인다");
        assert_eq!((bounded.w, bounded.h), (4000, 18));
        let (boxed, top) = vertical_letterbox(&bounded);
        let boxed = boxed.expect("흰 띠를 붙인다");
        assert_eq!((boxed.w, boxed.h, top), (4000, 1000, 491));
    }

    /// 보통 크기 그림은 예전(RapidOcrNet)과 같은 크기로 맞춘다
    #[test]
    fn normal_sizes_unchanged() {
        let src = Rgb::filled(1500, 20, 0);
        let bounded = resize_within_bounds(&src).expect("짧은 변을 키운다");
        assert_eq!((bounded.w, bounded.h), (2240, 32));
        let src = Rgb::filled(800, 600, 0);
        let bounded = resize_within_bounds(&src).expect("32 배수로 맞춘다");
        assert_eq!((bounded.w, bounded.h), (800, 608));
    }
}
