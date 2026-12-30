// Rust 명령(src-tauri/src/commands.rs)을 부르는 함수와 주고받는 자료 모양

import { invoke } from "@tauri-apps/api/core";

/** 설정(config.json). 1.x 와 같은 이름(PascalCase) */
export interface AppConfig {
  Hotkey: string;
  RepeatHotkey: string;
  ClipboardHotkey: string;
  LastRegion: string;
  TargetLang: string;
  AltTargetLang: string;
  /** 번역기 1·2·3순위(google, mymemory, gemini, "" = 사용 안 함) */
  TranslateOrder: string[];
  GeminiApiKey: string;
  GeminiModel: string;
  SaveHistory: boolean;
  /** 한 줄에 "원문=번역" */
  Glossary: string[];
  CopyTranslation: boolean;
  ReuseWindow: boolean;
  KeepFocusOnApp: boolean;
  CloseOnEsc: boolean;
  DebugLog: boolean;
  ShowStartupNotice: boolean;
  CheckUpdateOnStart: boolean;
  SourceLang: string;
  /** windows(시스템 내장), paddle, gemini */
  OcrEngine: string;
  /** best, priority, all */
  OcrMode: string;
  OcrLanguages: string[];
  Opacity: number;
  WindowWidth: number;
  OriginalHeight: number;
  TranslatedHeight: number;
  /** Selection, TopLeft, TopRight, BottomLeft, BottomRight, Custom */
  PositionMode: string;
  PositionX: number;
  PositionY: number;
  AutoCloseSeconds: number;
  OriginalFontSize: number;
  TranslatedFontSize: number;
  OriginalColor: string;
  TranslatedColor: string;
  FontName: string;
  BackgroundColor: string;
  CardColor: string;
  AccentColor: string;
  LabelColor: string;
  FieldColor: string;
  EngineBadgeColor: string;
  DragHandleColor: string;
  SelectionColor: string;
  SelectionLineWidth: number;
  SelectionDim: number;
  EngineBadgeFontSize: number;
  DragHandleSize: number;
  ShowTitleBar: boolean;
  ShowLanguageRow: boolean;
  ShowBottomBar: boolean;
  ShowCaptions: boolean;
  ShowOriginal: boolean;
  ShowTranslated: boolean;
  ShowSettingsPreview: boolean;
  ShowEngine: boolean;
  ShowDragHandle: boolean;
}

export const MIN_WIDTH = 120;
export const MIN_PANE_HEIGHT = 20;

export interface AppInfo {
  name: string;
  version: string;
  description: string;
  copyright: string;
  license: string;
  repoUrl: string;
  releasesUrl: string;
  blogUrl: string;
  /** windows, macos, linux */
  os: string;
  configPath: string;
}

export interface Language {
  code: string;
  name: string;
}

export interface TranslateInfo {
  engines: { code: string; name: string }[];
  defaultGeminiModel: string;
  geminiKeyUrl: string;
}

export interface OcrStatus {
  systemSupported: boolean;
  systemName: string;
  systemLanguages: { tag: string; name: string }[];
  systemCanRead: [string, boolean][];
  paddleInstalled: boolean;
  paddleSize: string;
  paddleFolder: string;
  installable: { check: string; capability: string; name: string }[];
}

/** 화면 기록 권한(macOS). 다른 운영체제는 needed=false, granted=true */
export interface ScreenAccess {
  needed: boolean;
  granted: boolean;
}

export interface OcrOutput {
  text: string;
  language: string;
  note: string;
}

export interface TranslateOutput {
  text: string;
  sourceLang: string;
  targetLang: string;
  engine: string;
}

export interface TranslateTry {
  requestId: number;
  engine: string;
  engineName: string;
  failed: string | null;
  failedName: string | null;
}

export interface JobInfo {
  id: number;
  kind: "capture" | "text";
  text: string;
}

export interface UpdateResult {
  available: boolean;
  latestVersion: string;
  url: string;
  message: string;
  downloadUrl: string;
}

export interface HistoryEntry {
  Time: string;
  Original: string;
  Translated: string;
  SourceLang: string;
  TargetLang: string;
  Engine: string;
}

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<AppConfig>("save_config", { config }),
  /** 일부 값만 바꿔 저장(예: { WindowWidth: 600 }) */
  updateConfig: (patch: Partial<AppConfig>) => invoke<AppConfig>("update_config", { patch }),
  appInfo: () => invoke<AppInfo>("app_info"),
  languages: () => invoke<Language[]>("languages"),
  translateInfo: () => invoke<TranslateInfo>("translate_info"),
  /** 형식이 맞는지(valid), 실제로 걸 수 있는지(available, 다른 프로그램이 쓰면 false) */
  hotkeyCheck: (text: string) => invoke<{ valid: boolean; available: boolean; canonical: string }>("hotkey_check", { text }),
  ocrStatus: () => invoke<OcrStatus>("ocr_status"),
  canRead: (language: string) => invoke<boolean>("can_read", { language }),
  paddleDownload: () => invoke<void>("paddle_download"),
  paddleCancel: () => invoke<void>("paddle_cancel"),
  installOcrLanguage: (capability: string) => invoke<boolean>("install_ocr_language", { capability }),
  screenAccess: () => invoke<ScreenAccess>("screen_access"),
  /** 처음이면 운영체제 허용 창을 띄우고, 시스템 설정의 화면 기록 항목을 연다 */
  screenAccessRequest: () => invoke<void>("screen_access_request"),

  // 모니터 번호는 Rust 가 부른 창의 이름으로 정한다. token = 이번 선택 번호(지난 선택의 늦은 요청을 거른다)
  overlayReady: (token: number) => invoke<void>("overlay_ready", { token }),
  overlayPick: (token: number, x: number, y: number, width: number, height: number) =>
    invoke<void>("overlay_pick", { token, x, y, width, height }),
  overlayCancel: (token: number) => invoke<void>("overlay_cancel", { token }),
  /** 이 선택 화면 창이 맡은 진행 중인 선택(없으면 null) */
  overlayCurrent: () =>
    invoke<{ index: number; token: number; width: number; height: number; color: string; lineWidth: number; dim: number } | null>(
      "overlay_current",
    ),

  resultJob: () => invoke<JobInfo | null>("result_job"),
  /** 이 일(jobId)이 아직 이 창의 일이면 설정한 자리에 놓고 보인다 */
  /** 놓았으면 앱이 창을 옮긴 자리 목록, 그 사이 일이 바뀌었으면 null */
  resultPlace: (jobId: number) => invoke<[number, number][] | null>("result_place", { jobId }),
  /** 결과 창을 닫는다(같은 창에 계속 표시면 숨긴다). 그 사이 새 일이 들어왔으면 하지 않고 false */
  resultClose: (jobId: number | null) => invoke<boolean>("result_close", { jobId }),
  /** languages 가 비면 설정의 언어 목록. 일이 바뀌었으면 "superseded" 오류 */
  recognize: (jobId: number, languages: string[]) =>
    invoke<{ output: OcrOutput; elapsedMs: number }>("recognize", { jobId, languages }),
  translate: (requestId: number, text: string, source: string, target: string, altTarget: string | null) =>
    invoke<TranslateOutput>("translate_text", { requestId, text, source, target, altTarget }),

  noticeReady: () => invoke<NoticeShow | null>("notice_ready"),
  noticeClick: (id: number) => invoke<void>("notice_click", { id }),
  noticeDismiss: (id: number) => invoke<void>("notice_dismiss", { id }),

  openSettings: () => invoke<void>("open_settings"),
  openHistory: () => invoke<void>("open_history"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  checkUpdate: () => invoke<UpdateResult>("check_update"),
  installUpdate: (update: UpdateResult) => invoke<void>("install_update", { update }),

  historyList: () => invoke<HistoryEntry[]>("history_list"),
  historyRemove: (entry: HistoryEntry) => invoke<void>("history_remove", { entry }),
  historyClear: () => invoke<void>("history_clear"),
  /** 결과 창이 보인 번역을 기록에 남긴다(설정의 "번역 기록 저장"이 꺼져 있으면 남기지 않는다) */
  historyAdd: (original: string, translated: string, sourceLang: string, targetLang: string, engine: string) =>
    invoke<void>("history_add", { original, translated, sourceLang, targetLang, engine }),
  /** 설정 창이 떠 있는지 */
  settingsOpen: () => invoke<boolean>("settings_open"),

  logRead: () => invoke<string>("log_read"),
  logClear: () => invoke<void>("log_clear"),
  logPath: () => invoke<string>("log_path"),
};

export interface NoticeShow {
  /** 알림 번호(닫기·누르기에 같이 보낸다) */
  id: number;
  text: string;
  /** info, warning, error, update */
  kind: string;
  /** 0 이면 저절로 닫히지 않는다 */
  timeout: number;
  clickable: boolean;
}

/** 오류를 사람이 읽을 글로 */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
