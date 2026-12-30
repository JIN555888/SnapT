//! 운영체제 내장 OCR. Windows 는 Windows.Media.Ocr, macOS 는 Vision, Linux 는 없음.
//! 모든 함수는 막히는(blocking) 호출이다. 작업 스레드에서 부른다.

use image::RgbaImage;

use super::OcrLine;

/// 설치된 OCR 언어 하나
#[derive(Clone, Debug)]
pub struct Language {
    /// 언어 태그(예: en-US, ja, zh-Hans-CN)
    pub tag: String,
    /// 사람이 읽는 이름(시스템 표시 언어)
    pub display_name: String,
}

/// 작은 글자는 인식률이 떨어지므로 키운다. 키운 뒤의 긴 변은 max 를 넘지 않는다
#[cfg(any(windows, target_os = "macos"))]
fn enlarge(source: &RgbaImage, max: f64) -> RgbaImage {
    let (w, h) = (source.width() as f64, source.height() as f64);
    let mut factor: f64 = if h < 60.0 { 3.0 } else if w.max(h) < 2000.0 { 2.0 } else { 1.0 };
    factor = factor.min(max / w.max(h));
    if factor <= 0.0 {
        factor = 1.0;
    }
    let width = ((w * factor) as u32).max(1);
    let height = ((h * factor) as u32).max(1);
    if width == source.width() && height == source.height() {
        source.clone()
    } else {
        image::imageops::resize(source, width, height, image::imageops::FilterType::CatmullRom)
    }
}

/// Vision 이 읽는다고 알려 준 태그 중 앱이 아는 언어만, 앱의 언어 목록 순서로 고른다
#[cfg(any(target_os = "macos", test))]
fn known_languages(supported: &[String]) -> Vec<Language> {
    crate::lang::LANGUAGES
        .iter()
        .filter_map(|(code, name)| {
            let tag = supported.iter().find(|t| super::tag_matches(t, super::ocr_tag(code)))?;
            Some(Language { tag: tag.clone(), display_name: (*name).to_string() })
        })
        .collect()
}

/// Vision 에 넘길 언어 순서. Vision 은 앞 언어를 먼저 쓰므로, 알파벳도 같이 읽는 한글·한자 등의 언어를 알파벳 언어보다 앞에 둔다
#[cfg(any(target_os = "macos", test))]
fn request_order(tags: &[String]) -> Vec<&str> {
    let mut order: Vec<&str> = tags.iter().map(String::as_str).collect();
    order.sort_by_key(|t| super::script_of(t) == super::Script::Latin);
    order
}

/// Vision 의 자리(0~1 비율, 원점 왼쪽 아래)를 그림의 픽셀 자리(원점 왼쪽 위)로 바꾼다
#[cfg(any(target_os = "macos", test))]
fn line_from_ratio(x: f64, y: f64, w: f64, h: f64, image: (f64, f64), text: String) -> OcrLine {
    let px = |ratio: f64, size: f64| (ratio.clamp(0.0, 1.0) * size) as f32;
    OcrLine {
        left: px(x, image.0),
        top: px(1.0 - (y + h), image.1),
        right: px(x + w, image.0),
        bottom: px(1.0 - y, image.1),
        text,
    }
}

/// 읽는 순서로 줄 세우기: 위에서 아래로, 세로로 절반 넘게 겹치면 같은 줄로 보고 왼쪽부터
#[cfg(any(target_os = "macos", test))]
fn sort_reading_order(mut lines: Vec<OcrLine>) -> Vec<OcrLine> {
    fn same_row(a: &OcrLine, b: &OcrLine) -> bool {
        a.bottom.min(b.bottom) - a.top.max(b.top) > a.height().min(b.height()) * 0.5
    }
    lines.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut rows: Vec<Vec<OcrLine>> = Vec::new();
    for line in lines {
        match rows.last_mut() {
            // 큰 글자 옆에 작은 글자가 두 줄 있을 때 한 줄로 섞이지 않게, 그 줄의 모두와 겹쳐야 한다
            Some(row) if row.iter().all(|other| same_row(other, &line)) => row.push(line),
            _ => rows.push(vec![line]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.left.total_cmp(&b.left));
    }
    rows.into_iter().flatten().collect()
}

#[cfg(windows)]
mod imp {
    use super::{Language, OcrLine, RgbaImage};
    use windows::Globalization::Language as WinLanguage;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::core::HSTRING;

    pub const SUPPORTED: bool = true;
    pub const NAME: &str = "Windows";
    /// 한 번에 여러 언어를 읽을 수 있는지(Windows 는 언어마다 엔진이 따로다)
    pub const MULTI_LANGUAGE: bool = false;
    pub const NO_LANGUAGE_MESSAGE: &str =
        "사용할 수 있는 Windows OCR 언어가 없습니다. Windows 설정 > 시간 및 언어 > 언어에서 언어 팩(광학 문자 인식)을 설치하세요.";

    /// Windows 엔진에 넘길 그림(키운 그림과 그 배율)
    pub struct Prepared {
        bitmap: SoftwareBitmap,
        factor: f64,
    }

    pub fn languages() -> Vec<Language> {
        let Ok(list) = OcrEngine::AvailableRecognizerLanguages() else { return vec![] };
        list.into_iter()
            .filter_map(|l| {
                Some(Language { tag: l.LanguageTag().ok()?.to_string(), display_name: l.DisplayName().ok()?.to_string() })
            })
            .collect()
    }

    /// 사용자 프로필 언어로 만든 엔진의 언어(설치된 언어가 하나도 맞지 않을 때 마지막 수단)
    pub fn profile_language() -> Option<String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
        Some(engine.RecognizerLanguage().ok()?.LanguageTag().ok()?.to_string())
    }

    pub fn prepare(source: &RgbaImage) -> Result<Prepared, String> {
        let max = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())? as f64;
        let scaled = super::enlarge(source, max);
        let (width, height) = scaled.dimensions();
        // RGBA → BGRA(불투명)
        let mut bytes = scaled.into_raw();
        for px in bytes.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        let bitmap = (|| -> windows::core::Result<SoftwareBitmap> {
            let writer = DataWriter::new()?;
            writer.WriteBytes(&bytes)?;
            let buffer = writer.DetachBuffer()?;
            SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
                &buffer,
                BitmapPixelFormat::Bgra8,
                width as i32,
                height as i32,
                BitmapAlphaMode::Premultiplied,
            )
        })()
        .map_err(|e| format!("그림을 인식용으로 바꾸지 못했습니다: {e}"))?;
        Ok(Prepared { bitmap, factor: width as f64 / source.width() as f64 })
    }

    /// 그 언어 엔진으로 읽는다(언어는 하나만 온다). 자리는 키우기 전 그림 기준으로 되돌린다
    pub fn read(prepared: &Prepared, tags: &[String]) -> Result<Vec<OcrLine>, String> {
        let tag = tags.first().map(String::as_str).unwrap_or_default();
        let result = (|| -> windows::core::Result<_> {
            let language = WinLanguage::CreateLanguage(&HSTRING::from(tag))?;
            let engine = OcrEngine::TryCreateFromLanguage(&language)?;
            engine.RecognizeAsync(&prepared.bitmap)?.join()
        })()
        .map_err(|e| format!("Windows OCR({tag}) 인식 실패: {e}"))?;

        let no_space = super::super::is_cjk_no_space(tag);
        let mut lines = Vec::new();
        let Ok(list) = result.Lines() else { return Ok(lines) };
        for line in list {
            let Ok(words) = line.Words() else { continue };
            let rects: Vec<_> = words.into_iter().filter_map(|w| w.BoundingRect().ok()).collect();
            if rects.is_empty() {
                continue;
            }
            let mut text = line.Text().map(|t| t.to_string()).unwrap_or_default().trim().to_string();
            if no_space {
                text = super::super::remove_cjk_spaces(&text);
            }
            if text.is_empty() {
                continue;
            }
            let f = prepared.factor as f32;
            let left = rects.iter().map(|r| r.X).fold(f32::MAX, f32::min);
            let top = rects.iter().map(|r| r.Y).fold(f32::MAX, f32::min);
            let right = rects.iter().map(|r| r.X + r.Width).fold(f32::MIN, f32::max);
            let bottom = rects.iter().map(|r| r.Y + r.Height).fold(f32::MIN, f32::max);
            lines.push(OcrLine { left: left / f, top: top / f, right: right / f, bottom: bottom / f, text });
        }
        Ok(lines)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{Language, OcrLine, RgbaImage};
    use objc2::AnyThread;
    use objc2::rc::{Retained, autoreleasepool};
    use objc2_core_foundation::{CFData, CFRetained};
    use objc2_core_graphics::{
        CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    };
    use objc2_foundation::{NSArray, NSDictionary, NSString};
    use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};
    use once_cell::sync::OnceCell;

    pub const SUPPORTED: bool = true;
    pub const NAME: &str = "macOS";
    /// 한 번에 여러 언어를 읽을 수 있는지
    pub const MULTI_LANGUAGE: bool = true;
    pub const NO_LANGUAGE_MESSAGE: &str =
        "사용할 수 있는 macOS 내장 글자 인식 언어가 없습니다. 설정에서 PaddleOCR 모델을 내려받으세요.";

    /// Vision 에 넘길 그림(키운 그림)과 키우기 전 크기
    pub struct Prepared {
        image: CFRetained<CGImage>,
        size: (f64, f64),
    }

    /// 정확도 우선, 언어 교정 켬. 지원 언어 목록은 이 설정에 따라 달라지므로 물어볼 때도 같은 요청을 쓴다
    fn new_request() -> Retained<VNRecognizeTextRequest> {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        request
    }

    pub fn languages() -> Vec<Language> {
        // 운영체제 버전으로 정해지는 목록이라 한 번만 묻는다. 실패는 담아 두지 않고 다음에 다시 묻는다
        static LIST: OnceCell<Vec<Language>> = OnceCell::new();
        LIST.get_or_try_init(|| {
            autoreleasepool(|_| {
                // SAFETY: 방금 만든 올바른 요청이고, 다른 스레드와 나눠 쓰지 않는다
                let tags = unsafe { new_request().supportedRecognitionLanguagesAndReturnError() }.map_err(|_| ())?;
                let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
                Ok::<_, ()>(super::known_languages(&tags))
            })
        })
        .cloned()
        .unwrap_or_default()
    }

    pub fn profile_language() -> Option<String> {
        None
    }

    pub fn prepare(source: &RgbaImage) -> Result<Prepared, String> {
        let scaled = super::enlarge(source, f64::INFINITY);
        let (width, height) = (scaled.width() as usize, scaled.height() as usize);
        let image = cg_image(scaled.as_raw(), width, height).ok_or("그림을 인식용으로 바꾸지 못했습니다")?;
        Ok(Prepared { image, size: (source.width() as f64, source.height() as f64) })
    }

    /// RGBA 바이트로 CGImage 를 만든다(투명도는 무시)
    fn cg_image(bytes: &[u8], width: usize, height: usize) -> Option<CFRetained<CGImage>> {
        // SAFETY: 포인터와 길이가 같은 슬라이스에서 왔고, CFData 가 내용을 복사해 간다
        let data = unsafe { CFData::new(None, bytes.as_ptr(), bytes.len().try_into().ok()?) }?;
        let provider = CGDataProvider::with_cf_data(Some(&data))?;
        let space = CGColorSpace::new_device_rgb()?;
        // SAFETY: 한 픽셀 4바이트, 한 줄 width * 4 바이트로 실제 자료와 맞고, decode 는 null 을 받는다
        unsafe {
            CGImage::new(
                width,
                height,
                8,
                32,
                width * 4,
                Some(&space),
                CGBitmapInfo(CGImageAlphaInfo::NoneSkipLast.0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
    }

    /// 여러 언어를 한 번에 읽는다. 자리는 키우기 전 그림 기준이다
    pub fn read(prepared: &Prepared, tags: &[String]) -> Result<Vec<OcrLine>, String> {
        // 작업 스레드에는 autorelease pool 이 없어 직접 두지 않으면 Vision 이 만든 객체가 쌓인다
        autoreleasepool(|_| {
            let request = new_request();
            let order: Vec<Retained<NSString>> = super::request_order(tags).into_iter().map(NSString::from_str).collect();
            request.setRecognitionLanguages(&NSArray::from_retained_slice(&order));
            // 언어가 하나면 자동 판별이 다른 언어로 잘못 볼 여지를 두지 않는다
            request.setAutomaticallyDetectsLanguage(order.len() > 1);

            // SAFETY: 그림은 올바른 CGImage 이고 옵션은 비어 있다
            let handler = unsafe {
                VNImageRequestHandler::initWithCGImage_options(
                    VNImageRequestHandler::alloc(),
                    &prepared.image,
                    &NSDictionary::new(),
                )
            };
            let base: &VNRequest = &request;
            handler
                .performRequests_error(&NSArray::from_slice(&[base]))
                .map_err(|e| format!("macOS 글자 인식({}) 실패: {}", tags.join(","), e.localizedDescription()))?;

            let mut lines = Vec::new();
            let Some(results) = request.results() else { return Ok(lines) };
            for observation in results.iter() {
                let Some(best) = observation.topCandidates(1).iter().next() else { continue };
                let text = best.string().to_string().trim().to_string();
                if text.is_empty() {
                    continue;
                }
                // SAFETY: 인식이 끝난 결과의 값을 읽기만 한다
                let rect = unsafe { observation.boundingBox() };
                lines.push(super::line_from_ratio(
                    rect.origin.x,
                    rect.origin.y,
                    rect.size.width,
                    rect.size.height,
                    prepared.size,
                    text,
                ));
            }
            Ok(super::sort_reading_order(lines))
        })
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::{Language, OcrLine, RgbaImage};

    pub const SUPPORTED: bool = false;
    pub const NAME: &str = "시스템";
    pub const MULTI_LANGUAGE: bool = false;
    pub const NO_LANGUAGE_MESSAGE: &str = "이 운영체제에는 내장 글자 인식이 없습니다. 설정에서 PaddleOCR 모델을 내려받으세요.";

    pub struct Prepared;

    pub fn languages() -> Vec<Language> {
        vec![]
    }
    pub fn profile_language() -> Option<String> {
        None
    }
    pub fn prepare(_source: &RgbaImage) -> Result<Prepared, String> {
        Err(NO_LANGUAGE_MESSAGE.into())
    }
    pub fn read(_prepared: &Prepared, _tags: &[String]) -> Result<Vec<OcrLine>, String> {
        Err(NO_LANGUAGE_MESSAGE.into())
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn at(left: f32, top: f32, right: f32, bottom: f32, text: &str) -> OcrLine {
        OcrLine { left, top, right, bottom, text: text.into() }
    }

    fn sorted(lines: Vec<OcrLine>) -> String {
        sort_reading_order(lines).iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn flips_ratio_to_top_left_pixels() {
        let line = line_from_ratio(0.25, 0.75, 0.5, 0.125, (200.0, 80.0), "a".into());
        assert_eq!((line.left, line.top, line.right, line.bottom), (50.0, 10.0, 150.0, 20.0));
        // 그림 밖으로 조금 나간 자리는 가장자리로 맞춘다
        let line = line_from_ratio(-0.1, -0.1, 1.5, 1.5, (200.0, 80.0), "a".into());
        assert_eq!((line.left, line.top, line.right, line.bottom), (0.0, 0.0, 200.0, 80.0));
    }

    #[test]
    fn sorts_rows_then_columns() {
        // 같은 줄은 위치가 조금 어긋나도 왼쪽부터
        assert_eq!(sorted(vec![at(0.0, 20.0, 40.0, 30.0, "c"), at(50.0, 0.0, 90.0, 10.0, "b"), at(0.0, 2.0, 40.0, 12.0, "a")]), "abc");
        // 큰 글자 옆의 작은 글자 두 줄은 위아래 순서를 지킨다
        assert_eq!(sorted(vec![at(45.0, 12.0, 90.0, 20.0, "c"), at(50.0, 1.0, 90.0, 9.0, "b"), at(0.0, 0.0, 40.0, 20.0, "a")]), "abc");
        assert_eq!(sorted(vec![]), "");
    }

    #[test]
    fn keeps_only_app_languages() {
        let supported = strings(&[
            "en-US", "fr-FR", "it-IT", "de-DE", "es-ES", "pt-BR", "zh-Hans", "zh-Hant", "yue-Hans", "yue-Hant", "ko-KR", "ja-JP",
            "ru-RU", "uk-UA", "th-TH", "vi-VT", "ar-SA",
        ]);
        let known = known_languages(&supported);
        let tags: Vec<&str> = known.iter().map(|l| l.tag.as_str()).collect();
        assert_eq!(tags, ["ko-KR", "en-US", "zh-Hans", "zh-Hant", "ja-JP", "ru-RU", "vi-VT", "th-TH", "es-ES", "fr-FR", "de-DE"]);
        assert_eq!(known[2].display_name, "중국어(간체)");
        assert!(known_languages(&[]).is_empty());
    }

    #[test]
    fn puts_latin_languages_last() {
        assert_eq!(request_order(&strings(&["en-US", "ko-KR", "fr-FR", "ja-JP"])), ["ko-KR", "ja-JP", "en-US", "fr-FR"]);
    }
}
