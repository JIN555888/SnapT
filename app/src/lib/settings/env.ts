// 설정 창의 각 페이지가 함께 쓰는 정보와 도우미

import type { AppInfo, Language, TranslateInfo } from "../api";

export interface SettingsEnv {
  /** windows, macos, linux */
  os: string;
  info: AppInfo | null;
  languages: Language[];
  translate: TranslateInfo | null;
  /** 창 안 확인 상자. 확인을 누르면 true */
  ask: (message: string, okText?: string, cancelText?: string) => Promise<boolean>;
  /** 아래 줄 안내 문구(오류면 빨간 글) */
  say: (text: string, error?: boolean) => void;
}

/** 언어 코드의 이름(목록에 없으면 코드 그대로) */
export function langName(languages: Language[], code: string): string {
  if (code === "auto") return "자동 감지";
  return languages.find((l) => l.code.toLowerCase() === code.toLowerCase())?.name ?? code;
}
