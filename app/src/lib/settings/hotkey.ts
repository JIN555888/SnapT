// 단축키 칸에서 누른 키를 1.x(WinForms Keys) 이름으로 바꾼다. Rust hotkey.rs 가 읽는 이름과 같다.

/** 브라우저 키 코드(KeyboardEvent.code) → 설정에 적는 키 이름 */
const NAMED: Record<string, string> = {
  Backquote: "Oemtilde",
  Minus: "OemMinus",
  Equal: "Oemplus",
  Comma: "Oemcomma",
  Period: "OemPeriod",
  Slash: "OemQuestion",
  BracketLeft: "OemOpenBrackets",
  BracketRight: "Oem6",
  Backslash: "Oem5",
  Semicolon: "Oem1",
  Quote: "Oem7",
  PrintScreen: "PrintScreen",
  Insert: "Insert",
  Delete: "Delete",
  Backspace: "Back",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Space: "Space",
  Pause: "Pause",
  ScrollLock: "Scroll",
  CapsLock: "Capital",
  NumLock: "NumLock",
  Enter: "Enter",
  NumpadEnter: "Enter",
  Tab: "Tab",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ArrowUp: "Up",
  ArrowDown: "Down",
  Escape: "Escape",
  NumpadMultiply: "Multiply",
  NumpadAdd: "Add",
  NumpadSubtract: "Subtract",
  NumpadDivide: "Divide",
  NumpadDecimal: "Decimal",
};

/** 보조키(이것만 누른 상태는 아직 조합이 끝나지 않은 것) */
const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "ShiftLeft",
  "ShiftRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
]);

export function isModifierCode(code: string): boolean {
  return MODIFIER_CODES.has(code) || code === "";
}

export function isFunctionKey(name: string): boolean {
  return /^F([1-9]|1[0-9]|2[0-4])$/.test(name);
}

/** 키 코드를 설정에 적는 이름으로. 단축키로 쓸 수 없는 키면 null */
export function keyName(code: string): string | null {
  let m = /^Key([A-Z])$/.exec(code);
  if (m) return m[1];
  // 1.x 는 숫자 키(D0~D9)를 숫자만 적었다(예: Ctrl+1)
  m = /^Digit([0-9])$/.exec(code);
  if (m) return m[1];
  m = /^Numpad([0-9])$/.exec(code);
  if (m) return `NumPad${m[1]}`;
  m = /^F([0-9]{1,2})$/.exec(code);
  if (m && isFunctionKey(`F${m[1]}`)) return `F${m[1]}`;
  return NAMED[code] ?? null;
}

/** 설정에 적는 Win 키 이름(macOS 는 Cmd) */
function winName(os: string): string {
  return os === "macos" ? "Cmd" : "Win";
}

/** macOS 에서 전역 단축키로 걸 수 없는 키(global-hotkey 의 macOS 키 표에 없다) */
const MAC_UNSUPPORTED = new Set(["Pause", "Scroll", "F21", "F22", "F23", "F24"]);

/** 이 운영체제에서 전역 단축키로 걸 수 있는 키인지 */
export function isSupportedKey(name: string, os: string): boolean {
  return os !== "macos" || !MAC_UNSUPPORTED.has(name);
}

/** 안내 글에 적는 보조키 목록 */
export function modifierNames(os: string): string {
  return os === "macos" ? "⌃(Control)·⌥(Option)·⇧(Shift)·⌘(Command)" : "Ctrl·Alt·Shift·Win";
}

/** 보조키 이름(Rust hotkey.rs 가 읽는 별칭 포함) → Mac 기호 */
const MAC_SYMBOLS: Record<string, string> = {
  ctrl: "⌃",
  control: "⌃",
  alt: "⌥",
  option: "⌥",
  shift: "⇧",
  win: "⌘",
  windows: "⌘",
  cmd: "⌘",
  command: "⌘",
  super: "⌘",
  meta: "⌘",
};

/** 설정에 적힌 단축키를 화면에 보일 글로. macOS 는 "⌃⌥⇧⌘키", 그 밖은 그대로(보이기만 하고 저장하지 않는다) */
export function displayHotkey(text: string, os: string): string {
  if (os !== "macos") return text;
  const symbols = new Set<string>();
  const keys: string[] = [];
  for (const part of text.split("+").map((s) => s.trim()).filter(Boolean)) {
    const symbol = MAC_SYMBOLS[part.toLowerCase()];
    if (symbol) symbols.add(symbol);
    else keys.push(part);
  }
  // 형식이 틀린 글은 고쳐 보이지 않는다
  if (keys.length !== 1) return text;
  return [..."⌃⌥⇧⌘"].filter((s) => symbols.has(s)).join("") + keys[0];
}

/** 누른 키 조합을 설정에 적는 "Ctrl+Alt+Shift+Win+키" 순서의 글로(저장용) */
export function comboText(e: KeyboardEvent, name: string, os: string): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push(winName(os));
  parts.push(name);
  return parts.join("+");
}

// 단축키 칸이 Rust 에 확인을 묻는 중인 요청(저장이 확인 전의 옛 조합을 읽지 않게 기다린다)
const pendingChecks = new Set<Promise<unknown>>();

/** 단축키 확인 요청을 기록해 둔다(끝나면 저절로 빠진다) */
export function trackHotkeyCheck<T>(request: Promise<T>): Promise<T> {
  pendingChecks.add(request);
  const done = () => pendingChecks.delete(request);
  request.then(done, done);
  return request;
}

// 마지막으로 누른 조합이 거절된 단축키 칸(칸마다 따로 기록. 거절된 채로 저장하지 않게)
const rejectedBoxes = new Set<symbol>();

/** 단축키 칸의 마지막 입력이 거절됐는지 기록한다 */
export function setHotkeyRejected(box: symbol, rejected: boolean) {
  if (rejected) rejectedBoxes.add(box);
  else rejectedBoxes.delete(box);
}

/** 거절된 단축키 입력이 남아 있는지 */
export function hasRejectedHotkey(): boolean {
  return rejectedBoxes.size > 0;
}

// 설정 초기화 번호. 초기화 전에 시작한 확인 결과는 버린다
let resetEpoch = 0;

/** 설정 초기화: 모든 칸의 거절 표시를 지우고 진행 중인 확인 결과를 무효로 한다 */
export function clearHotkeyRejections() {
  rejectedBoxes.clear();
  resetEpoch++;
}

export function hotkeyEpoch(): number {
  return resetEpoch;
}

/** 진행 중인 단축키 확인이 모두 끝날 때까지 기다린다 */
export async function hotkeyChecksDone(): Promise<void> {
  while (pendingChecks.size > 0) {
    await Promise.allSettled([...pendingChecks]);
  }
}
