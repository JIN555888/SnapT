//! 화면 없이 글자 인식·번역 경로를 확인하는 점검 모드.
//! `SnapTranslate --ocr-test <그림 폴더> <결과 파일>`: 폴더의 PNG 마다 엔진·방식별로 읽은 글과 시간을 적는다.

use std::fmt::Write as _;
use std::path::Path;

use crate::ocr::{self, OcrSettings};

pub fn run_ocr_test(folder: &str, out: &str) -> i32 {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let mut log = String::new();
    let _ = writeln!(log, "SnapTranslate {} 글자 인식 점검", crate::app_info::VERSION);
    let _ = writeln!(log, "내장 OCR({}): {}", ocr::system::NAME, ocr::system_language_names().join(", "));
    let _ = writeln!(log, "PaddleOCR 모델 설치됨: {}", ocr::paddle::is_installed());

    let mut failed = 0;
    let mut files: Vec<_> = match std::fs::read_dir(folder) {
        Ok(d) => d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))).collect(),
        Err(e) => {
            let _ = writeln!(log, "그림 폴더를 열지 못함: {e}");
            failed += 1;
            Vec::new()
        }
    };
    files.sort();
    // 점검할 그림이 없으면 성공으로 보지 않는다
    if files.is_empty() {
        let _ = writeln!(log, "점검할 PNG 가 없습니다");
        failed += 1;
    }
    let _ = writeln!(log, "그림 {}장", files.len());
    let mut read_any = 0;
    for file in &files {
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let image = match image::open(file) {
            Ok(i) => i.to_rgba8(),
            Err(e) => {
                let _ = writeln!(log, "{name}: 그림을 읽지 못함 {e}");
                failed += 1;
                continue;
            }
        };
        for (engine, mode) in [
            (ocr::ENGINE_SYSTEM, ocr::MODE_BEST),
            (ocr::ENGINE_PADDLE, ocr::MODE_BEST),
            (ocr::ENGINE_PADDLE, ocr::MODE_ALL),
            (ocr::ENGINE_GEMINI, ocr::MODE_BEST),
        ] {
            // 내장 OCR 이 없는 운영체제에서는 PaddleOCR 모델이 있을 때의 PaddleOCR 만 실제로 읽을 수 있다.
            // 나머지(내장, 키 없는 Gemini 는 내장으로 넘어감)는 실패가 아니라 건너뜀으로 적는다
            if !ocr::system::SUPPORTED && (engine != ocr::ENGINE_PADDLE || !ocr::paddle::is_installed()) {
                let _ = writeln!(log, "{name} [{engine}/{mode}] 건너뜀(이 운영체제에서 쓸 수 없음)");
                continue;
            }
            let settings = OcrSettings { engine: engine.into(), mode: mode.into(), gemini_api_key: String::new(), gemini_model: String::new() };
            let timer = std::time::Instant::now();
            let result = runtime.block_on(ocr::recognize(image.clone(), vec![], settings));
            let ms = timer.elapsed().as_millis();
            match result {
                Ok(o) => {
                    if !o.text.trim().is_empty() {
                        read_any += 1;
                    }
                    let _ = writeln!(
                        log,
                        "{name} [{engine}/{mode}] {ms}ms 엔진={} 알림={} 글=[{}]",
                        o.language,
                        o.note,
                        o.text.replace('\n', " / ")
                    );
                }
                Err(e) => {
                    failed += 1;
                    let _ = writeln!(log, "{name} [{engine}/{mode}] 실패: {e}");
                }
            }
        }
    }

    // 그림이 있는데 어느 엔진으로도 글을 하나도 읽지 못했으면(쓸 수 있는 엔진 없음 등) 실패로 본다
    if !files.is_empty() && read_any == 0 {
        let _ = writeln!(log, "어느 엔진으로도 글을 읽지 못했습니다");
        failed += 1;
    }

    // 번역 한 번(인터넷 필요)
    let options = crate::translate::TranslateOptions::default();
    match runtime.block_on(crate::translate::translate("Hello world", "auto", "ko", Some("en"), &options, &|_, _| {})) {
        Ok(t) => {
            let _ = writeln!(log, "번역: {} ({} → {}, {})", t.text, t.source_lang, t.target_lang, t.engine);
        }
        Err(e) => {
            failed += 1;
            let _ = writeln!(log, "번역 실패: {e}");
        }
    }
    let _ = writeln!(log, "실패 {failed}건");
    if let Err(e) = std::fs::write(Path::new(out), &log) {
        eprintln!("{e}");
        return 1;
    }
    if failed == 0 { 0 } else { 2 }
}
