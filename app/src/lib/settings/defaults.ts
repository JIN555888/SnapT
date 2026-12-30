// 설정 창에서 쓰는 기본값·정리 도우미(Rust config.rs 의 AppConfig::default()·normalize() 와 같은 값)

import type { AppConfig } from "../api";

/** 번역기 코드(Rust translate.rs 와 같다) */
export const GOOGLE = "google";
export const MYMEMORY = "mymemory";
export const GEMINI = "gemini";
const ALL_ENGINES = [GOOGLE, MYMEMORY, GEMINI];

/** 운영체제마다 다른 기본 글꼴(Rust config.rs 와 같은 값) */
function defaultFont(os: string): string {
  if (os === "windows") return "맑은 고딕";
  if (os === "macos") return "Apple SD Gothic Neo";
  return "Noto Sans CJK KR";
}

/**
 * 처음 설치했을 때의 설정. 운영체제마다 다른 값(단축키, 글꼴)과
 * Gemini 기본 모델은 Rust 에서 받은 값으로 채운다.
 */
export function defaultConfig(os: string, defaultGeminiModel: string): AppConfig {
  return {
    // macOS 의 ⌘⇧Q 는 로그아웃이므로 화면 캡처 단축키(⌘⇧3·4·5) 옆의 ⌘⇧2 를 쓴다
    Hotkey: os === "macos" ? "Cmd+Shift+2" : "Win+Shift+Q",
    RepeatHotkey: "",
    ClipboardHotkey: "",
    LastRegion: "",
    TargetLang: "ko",
    AltTargetLang: "en",
    TranslateOrder: [GOOGLE, MYMEMORY, GEMINI],
    GeminiApiKey: "",
    GeminiModel: defaultGeminiModel,
    SaveHistory: false,
    Glossary: [],
    CopyTranslation: false,
    ReuseWindow: true,
    KeepFocusOnApp: true,
    CloseOnEsc: true,
    DebugLog: false,
    ShowStartupNotice: false,
    CheckUpdateOnStart: true,
    SourceLang: "auto",
    OcrEngine: "paddle",
    OcrMode: "best",
    OcrLanguages: [],
    Opacity: 95,
    WindowWidth: 560,
    OriginalHeight: 100,
    TranslatedHeight: 170,
    PositionMode: "Selection",
    PositionX: 100,
    PositionY: 100,
    AutoCloseSeconds: 60,
    OriginalFontSize: 9.5,
    TranslatedFontSize: 12.0,
    OriginalColor: "#969BA8",
    TranslatedColor: "#ECEEF2",
    FontName: defaultFont(os),
    BackgroundColor: "#1E1F24",
    CardColor: "#2A2C33",
    AccentColor: "#4F8CFF",
    LabelColor: "#969BA8",
    FieldColor: "#363942",
    EngineBadgeColor: "#4F8CFF",
    DragHandleColor: "#FFCC40",
    SelectionColor: "#00AEFF",
    SelectionLineWidth: 2,
    SelectionDim: 43,
    EngineBadgeFontSize: 8.5,
    DragHandleSize: 17,
    ShowTitleBar: true,
    ShowLanguageRow: true,
    ShowBottomBar: true,
    ShowCaptions: true,
    ShowOriginal: true,
    ShowTranslated: true,
    ShowSettingsPreview: true,
    ShowEngine: true,
    ShowDragHandle: true,
  };
}

/** "기본 모양으로" 가 되돌리는 항목(1.x AppConfig.CopyAppearanceFrom 과 같다) */
export const APPEARANCE_KEYS = [
  "Opacity",
  "WindowWidth",
  "OriginalHeight",
  "TranslatedHeight",
  "OriginalFontSize",
  "TranslatedFontSize",
  "OriginalColor",
  "TranslatedColor",
  "FontName",
  "BackgroundColor",
  "CardColor",
  "AccentColor",
  "LabelColor",
  "FieldColor",
  "EngineBadgeColor",
  "DragHandleColor",
  "EngineBadgeFontSize",
  "DragHandleSize",
  "SelectionColor",
  "SelectionLineWidth",
  "SelectionDim",
  "ShowDragHandle",
  "ShowTitleBar",
  "ShowLanguageRow",
  "ShowBottomBar",
  "ShowCaptions",
  "ShowOriginal",
  "ShowTranslated",
  "ShowEngine",
] as const satisfies readonly (keyof AppConfig)[];

/** 번역기 1·2·3순위를 정리한다(Rust translate::normalize_slots 와 같은 규칙) */
export function normalizeSlots(order: string[]): string[] {
  const slots: string[] = [];
  for (const raw of order) {
    if (slots.length === ALL_ENGINES.length) break;
    const lower = (raw ?? "").toLowerCase();
    const engine = ALL_ENGINES.includes(lower) ? lower : "";
    slots.push(slots.includes(engine) ? "" : engine);
  }
  while (slots.length < ALL_ENGINES.length) slots.push("");
  if (slots[0] === "") {
    const next = slots.findIndex((s) => s !== "");
    if (next < 0) slots[0] = GOOGLE;
    else {
      slots[0] = slots[next];
      slots[next] = "";
    }
  }
  return slots;
}

/** 용어집 한 줄 */
export interface Term {
  source: string;
  target: string;
}

/**
 * 대소문자를 무시하고 비교할 때 쓰는 값. .NET OrdinalIgnoreCase·Rust translate.rs fold_char 와 같이
 * 글자마다 대문자로 바꾸고, 대문자가 두 글자 이상이 되는 글자(ß 등)는 그대로 둔다.
 * .NET 과 다른 글자(터키어 ı, 아래 첨자 이오타가 붙은 그리스 글자)는 fold_char 와 같이 따로 맞춘다
 */
export function foldKey(text: string): string {
  return Array.from(text, (c) => {
    const code = c.codePointAt(0) ?? 0;
    if (code === 0x0131) return c;
    if ((code >= 0x1f80 && code <= 0x1f87) || (code >= 0x1f90 && code <= 0x1f97) || (code >= 0x1fa0 && code <= 0x1fa7))
      return String.fromCodePoint(code + 8);
    if (code === 0x1fb3) return "ᾼ";
    if (code === 0x1fc3) return "ῌ";
    if (code === 0x1ff3) return "ῼ";
    const upper = c.toUpperCase();
    return Array.from(upper).length === 1 ? upper : c;
  }).join("");
}

/** "원문=번역" 줄을 읽는다(틀린 줄·같은 원문은 버린다. 1.x Translator.ParseGlossary 와 같다) */
export function parseGlossary(lines: string[]): Term[] {
  const terms: Term[] = [];
  for (const line of lines ?? []) {
    const at = line.indexOf("=");
    if (at <= 0) continue;
    const source = line.slice(0, at).trim();
    const target = line.slice(at + 1).trim();
    if (!source || !target) continue;
    const key = foldKey(source);
    if (terms.some((t) => foldKey(t.source) === key)) continue;
    terms.push({ source, target });
  }
  return terms;
}

/** 편집 표에 보일 순서(원문 가나다순, 대소문자 무시)로 정리한 줄. 1.x GlossaryEditor.SetLines 와 같다 */
export function sortedGlossaryLines(lines: string[]): string[] {
  return parseGlossary(lines)
    .sort((a, b) => {
      const x = foldKey(a.source);
      const y = foldKey(b.source);
      return x < y ? -1 : x > y ? 1 : 0;
    })
    .map((t) => `${t.source}=${t.target}`);
}

/** 창 위치 방식. 1.x 는 대소문자를 가리지 않고 읽었으므로 정식 이름으로 맞춘다 */
export function normalizePositionMode(mode: string): string {
  const modes = ["Selection", "TopLeft", "TopRight", "BottomLeft", "BottomRight", "Custom"];
  return modes.find((m) => m.toLowerCase() === (mode ?? "").toLowerCase()) ?? "Selection";
}

/** 범위 안으로 맞춘다 */
export function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}
