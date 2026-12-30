//! 화면 글자 인식. 운영체제 내장 OCR(Windows.Media.Ocr, macOS Vision)이 기본이고,
//! PaddleOCR(PC 안에서 처리, 모델 내려받기)·Gemini(그림을 Google 로 보냄)를 고를 수 있다.
//! 여러 언어는 "가장 잘 읽힌 언어 하나" / "우선순위대로" / "줄마다 가장 잘 읽힌 언어로 모두" 중 하나로 읽는다.
//! 1.x 의 OcrService(Services.cs)와 같은 규칙이다.

pub mod paddle;
pub mod system;

use image::RgbaImage;
use once_cell::sync::OnceCell;
use serde::Serialize;

use crate::debuglog;

/// 설정 값 "windows" 는 1.x 와의 호환을 위해 그대로 두고, macOS 에서는 Vision(시스템 내장)을 뜻한다
pub const ENGINE_SYSTEM: &str = "windows";
pub const ENGINE_PADDLE: &str = "paddle";
pub const ENGINE_GEMINI: &str = "gemini";
pub const ENGINES: [&str; 3] = [ENGINE_SYSTEM, ENGINE_PADDLE, ENGINE_GEMINI];

pub const MODE_BEST: &str = "best";
pub const MODE_PRIORITY: &str = "priority";
pub const MODE_ALL: &str = "all";
pub const MODES: [&str; 3] = [MODE_BEST, MODE_PRIORITY, MODE_ALL];

/// 한 줄의 글과 그 자리(넘겨받은 그림 기준 픽셀)
#[derive(Clone, Debug)]
pub struct OcrLine {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub text: String,
}

impl OcrLine {
    fn height(&self) -> f32 {
        self.bottom - self.top
    }
    fn union(&self, other: &OcrLine) -> (f32, f32, f32, f32) {
        (self.left.min(other.left), self.top.min(other.top), self.right.max(other.right), self.bottom.max(other.bottom))
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct OcrOutput {
    pub text: String,
    /// 읽은 수단 이름(언어 태그, paddle, gemini 등)
    pub language: String,
    /// 고른 엔진 대신 다른 엔진으로 읽은 경우 그 사실
    pub note: String,
}

/// 글자 인식 설정: 어느 엔진으로, 여러 언어를 어떻게 읽을지
#[derive(Clone)]
pub struct OcrSettings {
    pub engine: String,
    pub mode: String,
    pub gemini_api_key: String,
    pub gemini_model: String,
}

impl OcrSettings {
    pub fn from_config(c: &crate::config::AppConfig) -> Self {
        Self {
            engine: c.ocr_engine.clone(),
            mode: c.ocr_mode.clone(),
            gemini_api_key: c.gemini_api_key.clone(),
            gemini_model: c.gemini_model.clone(),
        }
    }
}

// 기록에 찍더라도 API 키가 남지 않게 엔진·방식만 보인다
impl std::fmt::Debug for OcrSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.engine, self.mode)
    }
}

/// 이 운영체제에서 기본으로 쓸 엔진(Linux 는 내장 OCR 이 없어 PaddleOCR)
pub fn default_engine() -> &'static str {
    // 시스템 내장 OCR 은 인식 품질이 낮아 기본값으로 쓰지 않는다
    ENGINE_PADDLE
}

/// 이 운영체제에서 쓸 수 있는 엔진인지
pub fn engine_supported(engine: &str) -> bool {
    engine != ENGINE_SYSTEM || system::SUPPORTED
}

/// 시스템 내장 OCR 이 읽을 수 있는 언어 이름들
pub fn system_language_names() -> Vec<String> {
    system::languages().into_iter().map(|l| l.display_name).collect()
}

/// 그림의 글자를 읽는다. languages 는 읽을 언어를 우선순위대로 적은 것(비어 있으면 읽을 수 있는 모든 언어).
/// 고른 엔진을 쓸 수 없으면(모델·키 없음, 실패) 시스템 내장 인식으로 대신 읽고 note 에 그 사실을 적는다.
pub async fn recognize(image: RgbaImage, languages: Vec<String>, settings: OcrSettings) -> Result<OcrOutput, String> {
    let mut note = String::new();

    if settings.engine == ENGINE_GEMINI {
        if settings.gemini_api_key.trim().is_empty() {
            note = format!("Gemini 키 없음 → {} 인식", system::NAME);
        } else {
            let png = encode_for_gemini(&image)?;
            match crate::translate::gemini_read_image(&png, &languages, &settings.gemini_api_key, &settings.gemini_model).await {
                Ok(text) => return Ok(OcrOutput { text, language: "gemini".into(), note: String::new() }),
                Err(e) => {
                    debuglog::error("Gemini 글자 인식", &e);
                    note = format!("Gemini 인식 실패 → {} 인식", system::NAME);
                }
            }
        }
    }

    let mut use_paddle = settings.engine == ENGINE_PADDLE;
    if use_paddle && !paddle::is_installed() {
        use_paddle = false;
        note = format!("PaddleOCR 모델 없음 → {} 인식", system::NAME);
    }

    let mode = settings.mode.clone();
    tokio::task::spawn_blocking(move || {
        if use_paddle {
            match recognize_local(&image, &languages, &mode, true) {
                Ok(output) => return Ok(output),
                // 모델 파일이 깨졌거나 실행 라이브러리를 못 읽는 등 PaddleOCR 자체의 실패는 내장 인식으로 넘긴다
                Err(e) => {
                    debuglog::error("PaddleOCR 글자 인식", &e);
                    // 모델 파일이 손상됐으면 지워 두고(설정에서 다시 받을 수 있게) 그렇다고 알린다. 아니면 실행 라이브러리 등의 문제다
                    note = if paddle::remove_corrupt() {
                        "PaddleOCR 모델 손상(지움)".to_string()
                    } else {
                        "PaddleOCR 실행 실패(진단 기록 참고)".to_string()
                    };
                    if system::SUPPORTED {
                        note = format!("{note} → {} 인식", system::NAME);
                    }
                }
            }
        }
        if !system::SUPPORTED {
            // 내장 OCR 이 없는 운영체제(Linux)는 대신 읽을 수단이 없다. 빈 결과로 내면 "글자 없음"으로 보이고 창이 곧
            // 닫히므로, 실패로 알리고 할 일을 같이 적는다
            if note.contains("실행 실패") {
                // 모델은 멀쩡한데 실행이 안 되는 경우는 다시 받아도 해결되지 않는다
                return Err(note);
            }
            let cause = if note.is_empty() { "이 운영체제에는 내장 글자 인식이 없습니다".to_string() } else { note };
            return Err(format!("{cause}. 설정 → 글자 인식에서 PaddleOCR 모델을 내려받으세요"));
        }
        // 다른 엔진으로 읽으려던 언어를 내장 OCR 이 못 읽으면, 다른 언어 엔진으로 엉뚱하게 읽지 않고 빈 결과를 낸다
        if !note.is_empty() && !languages.is_empty() && !languages.iter().any(|l| can_read_system(l)) {
            let names: Vec<String> = languages.iter().map(|l| crate::lang::name(l)).collect();
            return Ok(OcrOutput {
                text: String::new(),
                language: String::new(),
                note: format!("{note} · {} 에 {} OCR 없음", system::NAME, names.join(", ")),
            });
        }
        let mut output = recognize_local(&image, &languages, &mode, false)?;
        output.note = note;
        Ok(output)
    })
    .await
    .map_err(|e| format!("글자 인식 작업이 중단되었습니다: {e}"))?
}

/// Gemini 에 보낼 그림. 너무 크면 긴 변 2000 픽셀로 줄인다(보내는 양과 시간을 줄이려고)
fn encode_for_gemini(image: &RgbaImage) -> Result<Vec<u8>, String> {
    const MAX_SIDE: f64 = 2000.0;
    let factor = (MAX_SIDE / image.width().max(image.height()) as f64).min(1.0);
    let encode = |img: &RgbaImage| -> Result<Vec<u8>, String> {
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    };
    if factor >= 1.0 {
        return encode(image);
    }
    let width = ((image.width() as f64 * factor) as u32).max(1);
    let height = ((image.height() as f64 * factor) as u32).max(1);
    encode(&image::imageops::resize(image, width, height, image::imageops::FilterType::CatmullRom))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReaderKind {
    System,
    Paddle { cyrillic: bool },
}

/// 읽는 수단 하나: 내장 OCR 언어 엔진 하나(macOS 는 고른 언어를 모두 묶은 Vision 하나), 또는 PaddleOCR 모델 하나
struct Reader {
    name: String,
    /// 이 수단이 읽는 언어(점수를 매길 때 이 중 가장 잘 맞는 언어로 본다)
    tags: Vec<String>,
    kind: ReaderKind,
    /// 한 번만 읽고 결과를 다시 쓴다(우선순위 모드에서 같은 모델을 여러 언어가 같이 쓰므로)
    lines: OnceCell<Vec<OcrLine>>,
}

/// 읽기에 필요한 그림들. 내장 OCR 용으로 바꾼 그림은 처음 필요할 때 한 번만 만든다
struct Source<'a> {
    image: &'a RgbaImage,
    prepared: OnceCell<system::Prepared>,
}

impl Reader {
    fn read(&self, source: &Source) -> Result<&Vec<OcrLine>, String> {
        self.lines.get_or_try_init(|| match self.kind {
            ReaderKind::Paddle { cyrillic } => paddle::read(source.image, cyrillic),
            ReaderKind::System => {
                let prepared = source.prepared.get_or_try_init(|| system::prepare(source.image))?;
                system::read(prepared, &self.tags)
            }
        })
    }
}

fn recognize_local(image: &RgbaImage, languages: &[String], mode: &str, use_paddle: bool) -> Result<OcrOutput, String> {
    let source = Source { image, prepared: OnceCell::new() };
    let (readers, pairs) = create_readers(languages, use_paddle);
    if readers.is_empty() {
        return Err(system::NO_LANGUAGE_MESSAGE.to_string());
    }

    // 언어를 하나만 골랐으면(결과 창에서 원문 언어를 직접 고른 경우 등) 그 언어로만 읽는다
    if readers.len() == 1 {
        let only = &readers[0];
        let lines = only.read(&source)?;
        // 모두 추출: 수단 하나가 여러 언어를 읽을 때도 read_all 처럼 줄마다 언어를 보고,
        // 모든 줄이 띄어쓰기 없는 언어일 때만 공백 없이 잇는다(일본어와 영어가 섞인 화면에서 영어 낱말이 붙지 않게)
        let no_space = if mode == MODE_ALL {
            let mut tags = lines.iter().filter(|l| l.text.chars().any(|c| c.is_alphanumeric())).map(|l| best_tag(only, &l.text)).peekable();
            tags.peek().is_some() && tags.all(|t| is_cjk_no_space(&t))
        } else {
            is_cjk_no_space(&best_tag(only, &join(lines)))
        };
        return Ok(OcrOutput { text: build_text(lines, no_space), language: only.name.clone(), note: String::new() });
    }
    match mode {
        MODE_ALL => read_all(&readers, &source),
        MODE_PRIORITY if !pairs.is_empty() => read_by_priority(&readers, &pairs, &source),
        _ => read_best(&readers, &source),
    }
}

/// 읽는 수단 목록과, 우선순위 모드에서 차례로 확인할 (수단 번호, 언어) 쌍을 만든다.
/// languages 가 비어 있으면 읽을 수 있는 모든 언어를 쓴다(우선순위 없음).
fn create_readers(languages: &[String], use_paddle: bool) -> (Vec<Reader>, Vec<(usize, String)>) {
    let (mut readers, pairs) = readers_for(&system::languages(), languages, use_paddle, system::MULTI_LANGUAGE);
    if readers.is_empty() {
        if let Some(tag) = system::profile_language() {
            add_system(&mut readers, &tag, system::MULTI_LANGUAGE);
        }
    }
    (readers, pairs)
}

fn keep(readers: &mut Vec<Reader>, name: &str, tags: &[&str], kind: ReaderKind) -> usize {
    if let Some(i) = readers.iter().position(|r| r.name == name) {
        return i;
    }
    readers.push(Reader { name: name.into(), tags: tags.iter().map(|t| t.to_string()).collect(), kind, lines: OnceCell::new() });
    readers.len() - 1
}

/// 내장 OCR 로 읽을 언어를 더한다. 한 번에 여러 언어를 읽는 내장 OCR(multi)은 수단 하나에 언어를 모아 반복해서 읽지 않게 한다
fn add_system(readers: &mut Vec<Reader>, tag: &str, multi: bool) -> usize {
    let i = keep(readers, if multi { "vision" } else { tag }, &[tag], ReaderKind::System);
    if !readers[i].tags.iter().any(|t| t == tag) {
        readers[i].tags.push(tag.to_string());
    }
    i
}

/// installed 는 내장 OCR 이 읽는 언어, multi 는 내장 OCR 이 한 번에 여러 언어를 읽는지
fn readers_for(installed: &[system::Language], languages: &[String], use_paddle: bool, multi: bool) -> (Vec<Reader>, Vec<(usize, String)>) {
    let mut readers: Vec<Reader> = Vec::new();
    let mut pairs: Vec<(usize, String)> = Vec::new();

    fn paddle_for(readers: &mut Vec<Reader>, script: Script) -> usize {
        if script == Script::Cyrillic {
            keep(readers, "paddle-cyrillic", &["ru", "en"], ReaderKind::Paddle { cyrillic: true })
        } else {
            keep(readers, "paddle", &["en", "ja", "zh"], ReaderKind::Paddle { cyrillic: false })
        }
    }

    if languages.is_empty() {
        if use_paddle {
            paddle_for(&mut readers, Script::Latin);
            paddle_for(&mut readers, Script::Cyrillic);
        }
        // 점수가 같을 때 앞쪽이 이기므로 영어를 맨 앞에 둔다(알파벳 글은 영어 엔진이 기본).
        // PaddleOCR 을 쓰면 PaddleOCR 이 읽지 못하는 문자(한글·태국 문자 등)의 내장 엔진만 더한다
        let mut tags: Vec<&system::Language> = installed.iter().collect();
        tags.sort_by_key(|l| if l.tag.to_ascii_lowercase().starts_with("en") { 0 } else { 1 });
        for language in tags {
            if use_paddle && paddle_reads(script_of(&language.tag)) {
                continue;
            }
            add_system(&mut readers, &language.tag, multi);
        }
    } else {
        for want in languages {
            let script = script_of(want);
            let reader = if use_paddle && paddle_reads(script) {
                Some(paddle_for(&mut readers, script))
            } else {
                let found = find_language(installed, want).or_else(|| if script == Script::Latin { find_language(installed, "en") } else { None });
                found.map(|tag| add_system(&mut readers, &tag, multi))
            };
            if let Some(i) = reader {
                pairs.push((i, want.clone()));
            }
        }
    }

    (readers, pairs)
}

/// PaddleOCR 모델로 읽는 문자인지(한글·태국 문자는 못 읽는다)
fn paddle_reads(script: Script) -> bool {
    matches!(script, Script::Latin | Script::Japanese | Script::Chinese | Script::Cyrillic)
}

/// 모든 수단으로 읽어 보고, "그 언어의 문자가 가장 많이 나온" 결과 하나를 고른다
fn read_best(readers: &[Reader], source: &Source) -> Result<OcrOutput, String> {
    // 예: 일본어 글을 영어 엔진으로 읽으면 엉뚱한 알파벳이 조금 나오고, 일본어 엔진으로 읽으면 가나·한자가 많이 나온다
    let mut best: Option<(OcrOutput, f64)> = None;
    for reader in readers {
        let lines = reader.read(source)?;
        let tag = best_tag(reader, &join(lines));
        let text = build_text(lines, is_cjk_no_space(&tag));
        if text.is_empty() {
            continue;
        }
        let s = score(&text, &tag);
        debuglog::write(&format!("  엔진 {} 점수 {:.1} 글자수 {}", reader.name, s, text.chars().count()));
        if best.as_ref().is_none_or(|(_, b)| s > *b) {
            best = Some((OcrOutput { text, language: reader.name.clone(), note: String::new() }, s));
        }
    }
    Ok(best.map(|(o, _)| o).unwrap_or_else(|| OcrOutput { language: readers[0].name.clone(), ..Default::default() }))
}

/// 우선순위가 높은 언어부터 읽어, 그 언어의 글이 확실히 나오면 바로 그 결과를 쓴다(뒤 언어는 읽지 않아 빠르다).
/// 어느 언어도 확실하지 않으면 읽어 본 것 중 가장 잘 읽힌 것을 쓴다.
fn read_by_priority(readers: &[Reader], pairs: &[(usize, String)], source: &Source) -> Result<OcrOutput, String> {
    for (index, tag) in pairs {
        let reader = &readers[*index];
        let lines = reader.read(source)?;
        let text = build_text(lines, is_cjk_no_space(tag));
        let sure = is_confident(&text, tag);
        debuglog::write(&format!(
            "  우선순위 {}({}) {} 글자수 {}",
            tag,
            reader.name,
            if sure { "맞음" } else { "아님" },
            text.chars().count()
        ));
        if sure {
            return Ok(OcrOutput { text, language: reader.name.clone(), note: String::new() });
        }
    }
    read_best(readers, source)
}

/// 모든 수단으로 읽고, 같은 자리의 줄끼리 묶어 줄마다 가장 잘 읽힌 수단의 글을 고른다.
/// 한 화면에 여러 언어가 섞여 있을 때(예: 일본어 대사 + 러시아어 아이템 이름) 모두 뽑아낸다.
fn read_all(readers: &[Reader], source: &Source) -> Result<OcrOutput, String> {
    let mut all: Vec<(usize, &OcrLine)> = Vec::new();
    for (i, reader) in readers.iter().enumerate() {
        for line in reader.read(source)? {
            all.push((i, line));
        }
    }
    if all.is_empty() {
        return Ok(OcrOutput { language: readers[0].name.clone(), ..Default::default() });
    }

    // 세로로 절반 넘게 겹치고 가로로도 겹치는 줄은 같은 자리로 묶는다(이어지는 것끼리도 한 묶음)
    let mut group: Vec<usize> = (0..all.len()).collect();
    fn root(group: &mut [usize], i: usize) -> usize {
        if group[i] == i {
            return i;
        }
        let r = root(group, group[i]);
        group[i] = r;
        r
    }
    for a in 0..all.len() {
        for b in a + 1..all.len() {
            if same_place(all[a].1, all[b].1) {
                let ra = root(&mut group, a);
                let rb = root(&mut group, b);
                group[ra] = rb;
            }
        }
    }

    // 묶음을 처음 나온 순서대로 모은다
    let mut clusters: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..all.len() {
        let r = root(&mut group, i);
        match clusters.iter_mut().find(|(k, _)| *k == r) {
            Some((_, members)) => members.push(i),
            None => clusters.push((r, vec![i])),
        }
    }

    struct Chosen {
        line: OcrLine,
        reader: String,
        tag: String,
    }
    let mut chosen: Vec<Chosen> = Vec::new();
    for (_, members) in &clusters {
        // 묶음 안에서 수단마다 그 수단이 읽은 줄을 왼쪽부터 이어 붙여 점수를 매긴다. 점수가 같으면 앞 수단(우선순위)이 이긴다
        let mut reader_ids: Vec<usize> = members.iter().map(|&i| all[i].0).collect();
        reader_ids.sort();
        reader_ids.dedup();
        let mut best: Option<(f64, usize, usize, String, String, (f32, f32, f32, f32))> = None;
        for r in reader_ids {
            let mut lines: Vec<&OcrLine> = members.iter().filter(|&&i| all[i].0 == r).map(|&i| all[i].1).collect();
            lines.sort_by(|a, b| a.left.total_cmp(&b.left));
            let reader = &readers[r];
            let joined: String = lines.iter().map(|l| l.text.as_str()).collect();
            let tag = best_tag(reader, &joined);
            let sep = if is_cjk_no_space(&tag) { "" } else { " " };
            let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(sep);
            let s = score(&text, &tag);
            let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
            let mut bx = (lines[0].left, lines[0].top, lines[0].right, lines[0].bottom);
            for l in &lines[1..] {
                bx = OcrLine { left: bx.0, top: bx.1, right: bx.2, bottom: bx.3, text: String::new() }.union(l);
            }
            let better = match &best {
                None => true,
                Some((bs, bl, ..)) => s > *bs || (s == *bs && letters > *bl),
            };
            if better {
                best = Some((s, letters, r, text, tag, bx));
            }
        }
        if let Some((_, letters, r, text, tag, bx)) = best {
            if letters > 0 {
                chosen.push(Chosen {
                    line: OcrLine { left: bx.0, top: bx.1, right: bx.2, bottom: bx.3, text },
                    reader: readers[r].name.clone(),
                    tag,
                });
            }
        }
    }

    chosen.sort_by(|a, b| a.line.top.total_cmp(&b.line.top).then(a.line.left.total_cmp(&b.line.left)));
    let mut used: Vec<String> = Vec::new();
    for c in &chosen {
        if !used.contains(&c.reader) {
            used.push(c.reader.clone());
        }
    }
    debuglog::write(&format!("  모두 추출: 줄 {}개, 쓴 엔진 {}", chosen.len(), used.join("+")));
    let no_space = !chosen.is_empty() && chosen.iter().all(|c| is_cjk_no_space(&c.tag));
    let lines: Vec<OcrLine> = chosen.into_iter().map(|c| c.line).collect();
    Ok(OcrOutput { text: build_text(&lines, no_space), language: used.join("+"), note: String::new() })
}

fn same_place(a: &OcrLine, b: &OcrLine) -> bool {
    let vertical = a.bottom.min(b.bottom) - a.top.max(b.top);
    let horizontal = a.right.min(b.right) - a.left.max(b.left);
    horizontal > 0.0 && vertical > a.height().min(b.height()) * 0.5
}

fn join(lines: &[OcrLine]) -> String {
    lines.iter().map(|l| l.text.as_str()).collect()
}

/// 수단이 읽는 언어 중 이 글에 가장 잘 맞는 언어(같으면 앞의 것)
fn best_tag(reader: &Reader, text: &str) -> String {
    let mut best = reader.tags[0].clone();
    let mut best_score = score(text, &best);
    for tag in &reader.tags[1..] {
        let s = score(text, tag);
        if s > best_score {
            best = tag.clone();
            best_score = s;
        }
    }
    best
}

/// 해당 언어의 OCR 이 시스템에 설치돼 있는지
pub fn is_available(language: &str) -> bool {
    find_language(&system::languages(), language).is_some()
}

/// 그 언어의 글을 내장 OCR 로 읽을 수 있는지(전용 엔진이 없어도 알파벳을 쓰는 언어는 영어 엔진으로 읽는다)
pub fn can_read_system(language: &str) -> bool {
    is_available(language) || (script_of(language) == Script::Latin && is_available("en"))
}

/// 고른 엔진으로 그 언어의 글을 읽을 수 있는지
pub fn can_read(language: &str, settings: &OcrSettings) -> bool {
    (settings.engine == ENGINE_GEMINI && !settings.gemini_api_key.trim().is_empty())
        || (settings.engine == ENGINE_PADDLE && paddle_reads(script_of(language)) && paddle::is_installed())
        || can_read_system(language)
}

/// 앱의 언어 코드와 앞부분이 다른 내장 OCR 언어 태그(Windows·macOS 공통).
/// 여기 없는 언어는 코드가 곧 태그의 앞부분이다(ko → ko-KR, en → en-US)
const OCR_TAGS: [(&str, &str); 3] = [("zh-CN", "zh-Hans"), ("zh-TW", "zh-Hant"), ("tl", "fil")];

/// 앱의 언어 코드를 내장 OCR 언어 태그(또는 그 앞부분)로 바꾼다
fn ocr_tag(code: &str) -> &str {
    OCR_TAGS.iter().find(|(c, _)| c.eq_ignore_ascii_case(code)).map_or(code, |(_, tag)| tag)
}

/// "en" 으로 적어도 "en-US" 와 맞도록 앞부분으로 맞춘다
fn tag_matches(tag: &str, want: &str) -> bool {
    tag.eq_ignore_ascii_case(want) || tag.to_ascii_lowercase().starts_with(&format!("{}-", want.to_ascii_lowercase()))
}

/// 번역 언어 코드에 맞는 설치된 OCR 언어 태그
fn find_language(installed: &[system::Language], want: &str) -> Option<String> {
    let want = ocr_tag(want);
    installed.iter().find(|l| tag_matches(&l.tag, want)).map(|l| l.tag.clone())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Script {
    Latin,
    Hangul,
    Japanese,
    Chinese,
    Cyrillic,
    Thai,
}

/// 언어 태그(코드)가 쓰는 문자 종류
fn script_of(tag: &str) -> Script {
    let lang = tag.split('-').next().unwrap_or("").to_ascii_lowercase();
    match lang.as_str() {
        "ko" => Script::Hangul,
        "ja" => Script::Japanese,
        "zh" | "yue" => Script::Chinese,
        "ru" | "uk" | "bg" | "be" | "mk" | "kk" => Script::Cyrillic,
        "th" => Script::Thai,
        _ => Script::Latin,
    }
}

/// 글자 종류별 개수
#[derive(Default)]
struct Counts {
    hangul: usize,
    kana: usize,
    han: usize,
    cyrillic: usize,
    thai: usize,
    latin: usize,
    vietnamese: usize,
}

impl Counts {
    fn letters(&self) -> usize {
        self.hangul + self.kana + self.han + self.cyrillic + self.thai + self.latin
    }
}

fn count(text: &str) -> Counts {
    let mut n = Counts::default();
    for c in text.chars() {
        match c {
            '가'..='힣' | 'ㄱ'..='ㆎ' => n.hangul += 1,
            '\u{3040}'..='\u{30FF}' => n.kana += 1,
            '\u{4E00}'..='\u{9FFF}' => n.han += 1,
            '\u{0400}'..='\u{04FF}' => n.cyrillic += 1,
            '\u{0E00}'..='\u{0E7F}' => n.thai += 1,
            _ if c.is_alphabetic() && (c < '\u{0250}' || ('\u{1E00}'..='\u{1EFF}').contains(&c)) => {
                n.latin += 1;
                // 베트남어에만 주로 쓰이는 글자(성조 붙은 모음, đ ơ ư ă)
                if ('\u{1EA0}'..='\u{1EF9}').contains(&c) || matches!(c, 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư' | 'ă' | 'Ă') {
                    n.vietnamese += 1;
                }
            }
            _ => {}
        }
    }
    n
}

/// 인식 결과가 그 엔진의 언어다운 정도. 그 언어의 문자 수를 세되,
/// 알파벳이 아닌 문자에는 가중치를 준다(다른 문자를 영어 엔진으로 읽어 나온 엉뚱한 알파벳에 지지 않게).
fn score(text: &str, tag: &str) -> f64 {
    let n = count(text);
    const WEIGHT: f64 = 1.5;
    match script_of(tag) {
        Script::Hangul => n.hangul as f64 * WEIGHT,
        // 가나가 충분히 섞여 있으면 일본어, 한자 위주면 중국어 쪽이 이기게 한다.
        // 중국어 글을 일본어 엔진으로 읽으면 한자 몇 개가 가나로 잘못 읽히므로(실측: 12자 중 1자), 가나가 조금 있는 것만으로는 일본어로 보지 않는다
        Script::Japanese => {
            let enough_kana = n.kana + n.han > 0 && n.kana as f64 / (n.kana + n.han) as f64 >= 0.15;
            if enough_kana { (n.kana + n.han) as f64 * WEIGHT + 0.5 } else { n.han as f64 * WEIGHT - 0.5 }
        }
        Script::Chinese => n.han as f64 * WEIGHT,
        Script::Cyrillic => n.cyrillic as f64 * WEIGHT,
        Script::Thai => n.thai as f64 * WEIGHT,
        Script::Latin => {
            // 베트남어 엔진은 베트남어 글자가 실제로 있을 때만 영어 엔진보다 앞선다
            let is_vietnamese = tag.to_ascii_lowercase().starts_with("vi");
            n.latin as f64 + if is_vietnamese { n.vietnamese as f64 * 0.5 } else { 0.0 }
        }
    }
}

/// 우선순위 모드: 글이 그 언어의 글이라고 볼 만한지. 그 언어 문자가 2자 이상이고,
/// 알파벳 언어는 글자의 60% 이상, 그 밖의 언어는 다른 비알파벳 문자의 60% 이상이면서 알파벳의 절반 이상이어야 한다
/// (게임 화면의 HP·Lv 같은 영어 낱말은 섞여도 되지만, 다른 문자를 잘못 읽어 나온 알파벳 덩어리는 걸러 낸다)
fn is_confident(text: &str, tag: &str) -> bool {
    let n = count(text);
    let script = script_of(tag);
    let own = match script {
        Script::Hangul => n.hangul,
        Script::Japanese => n.kana + n.han,
        Script::Chinese => n.han,
        Script::Cyrillic => n.cyrillic,
        Script::Thai => n.thai,
        Script::Latin => n.latin,
    };
    if own < 2 {
        return false;
    }
    if script == Script::Latin {
        return own as f64 >= n.letters() as f64 * 0.6;
    }
    own as f64 >= (n.letters() - n.latin) as f64 * 0.6 && own * 2 >= n.latin
}

pub(crate) fn is_cjk_no_space(tag: &str) -> bool {
    let t = tag.to_ascii_lowercase();
    t.starts_with("ja") || t.starts_with("zh")
}

/// 일본어·중국어 엔진은 글자마다 공백을 넣으므로 한자·가나 사이 공백을 없앤다
pub(crate) fn remove_cjk_spaces(text: &str) -> String {
    fn cjk(c: char) -> bool {
        matches!(c, '\u{3040}'..='\u{30FF}' | '\u{4E00}'..='\u{9FFF}' | '\u{3000}'..='\u{303F}')
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' ' && i > 0 && i + 1 < chars.len() && cjk(chars[i - 1]) && cjk(chars[i + 1]) {
            continue;
        }
        out.push(c);
    }
    out
}

/// 줄 간격을 보고 같은 문단의 줄은 이어 붙이고, 간격이 넓으면 문단을 나눈다
fn build_text(lines: &[OcrLine], no_space: bool) -> String {
    let mut s = String::new();
    let mut prev_bottom: Option<f32> = None;
    for line in lines {
        if !s.is_empty() {
            let new_paragraph = prev_bottom.is_some_and(|b| line.top - b > line.height() * 0.7);
            s.push_str(if new_paragraph { "\n" } else if no_space { "" } else { " " });
        }
        s.push_str(&line.text);
        prev_bottom = Some(line.bottom);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(l: f32, t: f32, r: f32, b: f32, text: &str) -> OcrLine {
        OcrLine { left: l, top: t, right: r, bottom: b, text: text.into() }
    }

    #[test]
    fn scores_like_v1() {
        // 가나가 충분하면 일본어, 한자만이면 중국어가 이긴다
        assert!(score("設定を保存しました", "ja") > score("設定を保存しました", "zh-Hans"));
        assert!(score("设置已保存", "zh-Hans") > score("设置已保存", "ja"));
        assert!(score("Xin chào", "vi") == score("Xin chào", "en"));
        assert!(score("Việt Nam", "vi") > score("Việt Nam", "en"));
    }

    #[test]
    fn confidence_rules() {
        assert!(is_confident("HP 120 Lv.15 クエスト完了", "ja"));
        assert!(!is_confident("a", "en"));
        assert!(!is_confident("ABCDEFG 漢", "zh"));
        assert!(is_confident("Hello 世界", "en"));
    }

    #[test]
    fn joins_lines_into_paragraphs() {
        let lines = vec![line(0.0, 0.0, 50.0, 10.0, "a"), line(0.0, 11.0, 50.0, 21.0, "b"), line(0.0, 40.0, 50.0, 50.0, "c")];
        assert_eq!(build_text(&lines, false), "a b\nc");
        assert_eq!(build_text(&lines[..2], true), "ab");
    }

    #[test]
    fn removes_spaces_between_cjk_only() {
        assert_eq!(remove_cjk_spaces("設 定 を HP 1"), "設定を HP 1");
    }

    #[test]
    fn same_place_needs_overlap() {
        assert!(same_place(&line(0.0, 0.0, 10.0, 10.0, ""), &line(5.0, 3.0, 20.0, 12.0, "")));
        assert!(!same_place(&line(0.0, 0.0, 10.0, 10.0, ""), &line(11.0, 0.0, 20.0, 10.0, "")));
        assert!(!same_place(&line(0.0, 0.0, 10.0, 10.0, ""), &line(0.0, 6.0, 10.0, 16.0, "")));
    }

    #[test]
    fn finds_language_tags() {
        let installed = vec![
            system::Language { tag: "en-US".into(), display_name: String::new() },
            system::Language { tag: "zh-Hans-CN".into(), display_name: String::new() },
            system::Language { tag: "fil-PH".into(), display_name: String::new() },
        ];
        assert_eq!(find_language(&installed, "en").as_deref(), Some("en-US"));
        assert_eq!(find_language(&installed, "zh-CN").as_deref(), Some("zh-Hans-CN"));
        assert_eq!(find_language(&installed, "tl").as_deref(), Some("fil-PH"));
        assert_eq!(find_language(&installed, "ja"), None);
    }

    fn installed(tags: &[&str]) -> Vec<system::Language> {
        tags.iter().map(|t| system::Language { tag: t.to_string(), display_name: String::new() }).collect()
    }

    fn summary(readers: &[Reader]) -> Vec<(&str, String)> {
        readers.iter().map(|r| (r.name.as_str(), r.tags.join(","))).collect()
    }

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn single_language_engines_stay_separate() {
        let list = installed(&["ko", "en-US", "ja"]);
        let (readers, pairs) = readers_for(&list, &[], false, false);
        assert_eq!(summary(&readers), [("en-US", "en-US".into()), ("ko", "ko".into()), ("ja", "ja".into())]);
        assert!(pairs.is_empty());
        // 전용 엔진이 없는 알파벳 언어는 영어 엔진을 같이 쓴다
        let (readers, pairs) = readers_for(&list, &codes(&["ja", "fr", "en"]), false, false);
        assert_eq!(summary(&readers), [("ja", "ja".into()), ("en-US", "en-US".into())]);
        assert_eq!(pairs, [(0, "ja".to_string()), (1, "fr".to_string()), (1, "en".to_string())]);
    }

    #[test]
    fn multi_language_engine_is_grouped() {
        let list = installed(&["ko-KR", "en-US", "zh-Hans", "ja-JP", "th-TH"]);
        let (readers, _) = readers_for(&list, &[], false, true);
        assert_eq!(summary(&readers), [("vision", "en-US,ko-KR,zh-Hans,ja-JP,th-TH".into())]);
        let (readers, pairs) = readers_for(&list, &codes(&["ko", "zh-CN", "fr", "en"]), false, true);
        assert_eq!(summary(&readers), [("vision", "ko-KR,zh-Hans,en-US".into())]);
        assert!(pairs.iter().all(|(i, _)| *i == 0) && pairs.len() == 4);
        // PaddleOCR 을 쓰면 PaddleOCR 이 못 읽는 한글·태국 문자만 내장 OCR 이 맡는다
        let (readers, _) = readers_for(&list, &[], true, true);
        assert_eq!(summary(&readers)[2], ("vision", "ko-KR,th-TH".into()));
        assert_eq!(readers.len(), 3);
        let (readers, pairs) = readers_for(&list, &codes(&["ja", "ko"]), true, true);
        assert_eq!(summary(&readers)[1], ("vision", "ko-KR".into()));
        assert_eq!(pairs, [(0, "ja".to_string()), (1, "ko".to_string())]);
    }

    #[test]
    fn knows_scripts_of_vision_tags() {
        for (tag, script) in [
            ("ko-KR", Script::Hangul),
            ("ja-JP", Script::Japanese),
            ("zh-Hans", Script::Chinese),
            ("zh-Hant", Script::Chinese),
            ("yue-Hant", Script::Chinese),
            ("ru-RU", Script::Cyrillic),
            ("th-TH", Script::Thai),
            ("en-US", Script::Latin),
            ("vi-VT", Script::Latin),
        ] {
            assert_eq!(script_of(tag), script, "{tag}");
        }
    }
}
