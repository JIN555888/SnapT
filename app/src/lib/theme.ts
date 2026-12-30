// 색·글꼴·크기 계산 도우미(1.x Theme 와 같은 규칙)

import type { AppConfig } from "./api";

/** 결과 창 각 줄의 높이(CSS 픽셀 = 100% 배율 픽셀) */
export const ROW = { title: 32, lang: 40, bottom: 44, grip: 6, pane: 4, splitter: 6 };

/** "#RRGGBB" 를 읽는다. 틀린 글이면 기본색 */
export function color(text: string | undefined, fallback: string): string {
  const t = (text ?? "").trim();
  return /^#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$/.test(t) ? t : fallback;
}

function rgb(hex: string): [number, number, number] {
  let h = hex.replace("#", "");
  if (h.length === 3) h = h.split("").map((c) => c + c).join("");
  return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
}

/** WCAG 상대 휘도(0~1) */
function luminance(hex: string): number {
  const [r, g, b] = rgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** 두 색의 WCAG 대비(1~21) */
export function contrastRatio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** 배경 위에서 잘 보이는 글자 색(흰 글자와 어두운 글자 중 대비가 큰 쪽. 기본 파랑 #4F8CFF 는 어두운 글자).
 *  둘 다 4.5:1 에 못 미치는 중간 밝기 배경이면 검정을 쓴다 */
export function contrastText(hex: string): string {
  const candidates = ["#FFFFFF", "#1E1F24"];
  const best = candidates.reduce((a, b) => (contrastRatio(hex, a) >= contrastRatio(hex, b) ? a : b));
  return contrastRatio(hex, best) >= 4.5 ? best : contrastRatio(hex, "#000000") >= contrastRatio(hex, best) ? "#000000" : best;
}

/** fg 를 bg 위에서 대비가 ratio 이상이 되도록 밝히거나 어둡게 한다(작은 강조 글자용. 이미 충분하면 그대로) */
export function readableOn(fg: string, bg: string, ratio = 4.5): string {
  if (contrastRatio(fg, bg) >= ratio) return fg;
  const towardWhite = luminance(bg) < 0.18;
  const [r, g, b] = rgb(fg);
  for (let step = 1; step <= 20; step++) {
    const t = step / 20;
    const mix = (v: number) => Math.round(towardWhite ? v + (255 - v) * t : v * (1 - t));
    const out = `#${[r, g, b].map((v) => mix(v).toString(16).padStart(2, "0")).join("")}`;
    if (contrastRatio(out, bg) >= ratio) return out;
  }
  return towardWhite ? "#FFFFFF" : "#000000";
}

/** 색을 조금 밝게(마우스를 올렸을 때) */
export function lighten(hex: string, amount = 0.3): string {
  const [r, g, b] = rgb(hex).map((v) => Math.round(v + (255 - v) * amount));
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

/** 1.x 는 글자 크기를 포인트로 적었다 → CSS 픽셀 */
export function pt(size: number): string {
  return `${(size * 96) / 72}px`;
}

export function fontFamily(name: string): string {
  const safe = (name || "").replace(/"/g, "");
  return `"${safe}", "Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans KR", sans-serif`;
}

/** 둘 다 끈 설정이면 번역 칸은 보인다 */
export function showsTranslated(c: AppConfig): boolean {
  return c.ShowTranslated || !c.ShowOriginal;
}

/** 설정의 가로·칸 세로와 표시 항목으로 정한 결과 창 크기(CSS 픽셀) */
export function resultSize(c: AppConfig): { width: number; height: number } {
  const orig = c.ShowOriginal;
  const trans = showsTranslated(c);
  let h = ROW.grip * 2 + ROW.pane * 2;
  if (c.ShowTitleBar) h += ROW.title;
  if (c.ShowLanguageRow) h += ROW.lang;
  if (c.ShowBottomBar) h += ROW.bottom;
  if (orig) h += c.OriginalHeight;
  if (trans) h += c.TranslatedHeight;
  if (orig && trans) h += ROW.splitter;
  return { width: c.WindowWidth, height: h };
}
