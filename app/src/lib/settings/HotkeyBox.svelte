<!--
  단축키 칸(1.x CreateHotkeyBox / OnHotkeyKeyDown). 칸을 누른 뒤 키 조합을 누르면 "Ctrl+Alt+T" 형식으로 들어간다.
  설정 창이 떠 있는 동안 Rust 가 전역 단축키를 풀어 두므로 지금 쓰는 조합을 눌러도 캡처가 시작되지 않는다.
-->
<script lang="ts">
  import { api } from "../api";
  import { onDestroy } from "svelte";
  import {
    comboText,
    displayHotkey,
    hotkeyEpoch,
    isFunctionKey,
    isModifierCode,
    isSupportedKey,
    keyName,
    modifierNames,
    setHotkeyRejected,
    trackHotkeyCheck,
  } from "./hotkey";

  interface Props {
    value: string;
    os: string;
    /** 비워 둘 수 있는 칸(Delete·Backspace 로 비운다) */
    optional?: boolean;
    say: (text: string, error?: boolean) => void;
  }

  let { value = $bindable(), os, optional = false, say }: Props = $props();

  // 늦게 끝난 확인 결과가 새로 누른 조합을 덮지 않게
  let seq = 0;
  // 이 칸의 마지막 입력이 거절됐으면 저장을 막는다
  const box = Symbol("hotkey");
  onDestroy(() => setHotkeyRejected(box, false));

  /** 거절했다고 알리고 기록한다 */
  function reject(text: string) {
    setHotkeyRejected(box, true);
    say(text, true);
  }

  async function onKeyDown(e: KeyboardEvent) {
    // Tab(보조키 없이)은 다음 칸으로, Esc 는 창의 취소로 넘긴다
    if (e.code === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey) return;
    if (e.code === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;

    const plain = !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
    // 캡처 단축키 말고는 Delete·Backspace 로 비울 수 있다(쓰지 않음)
    if (optional && plain && (e.code === "Delete" || e.code === "Backspace")) {
      seq++;
      value = "";
      setHotkeyRejected(box, false);
      say("");
      return;
    }
    // 보조키만 누른 상태는 아직 조합이 끝나지 않은 것
    if (isModifierCode(e.code)) return;
    // 판정할 새 입력이다. 바로 거절하는 경우에도 번호를 올려, 앞서 누른 조합의 늦은 확인 결과가 거절 표시를 지우지 않게 한다
    const mine = ++seq;
    const epoch = hotkeyEpoch();

    const name = keyName(e.code);
    if (!name) {
      reject("이 키는 단축키로 쓸 수 없습니다. 다른 키를 고르세요.");
      return;
    }
    if (!isSupportedKey(name, os)) {
      reject("이 키는 macOS 에서 단축키로 쓸 수 없습니다. 다른 키를 고르세요.");
      return;
    }
    if (plain && !isFunctionKey(name)) {
      reject(`${modifierNames(os)} 중 하나 이상과 함께 누르세요.`);
      return;
    }

    const text = comboText(e, name, os);
    const shown = displayHotkey(text, os);
    // 확인하는 사이 다른 키를 눌렀거나 설정을 초기화했으면 이 결과는 버린다
    const stale = () => mine !== seq || epoch !== hotkeyEpoch();
    try {
      const check = await trackHotkeyCheck(api.hotkeyCheck(text));
      if (stale()) return;
      if (!check.valid || !check.available) {
        // 형식은 맞지만 걸 수 없으면 다른 프로그램이 쓰고 있는 조합이다
        reject(check.valid ? `${shown} 는 다른 프로그램이 쓰고 있습니다. 다른 조합을 고르세요.` : `${shown} 는 등록할 수 없습니다. 다른 조합을 고르세요.`);
        return;
      }
    } catch {
      // 확인 명령을 못 부르면(브라우저에서 열었을 때 등) 저장할 때 다시 확인한다
      if (stale()) return;
    }
    value = text;
    setHotkeyRejected(box, false);
    say("");
  }
</script>

<input
  class="hotkey"
  type="text"
  readonly
  spellcheck="false"
  placeholder={optional ? "사용 안 함" : ""}
  value={displayHotkey(value, os)}
  onkeydown={onKeyDown}
/>

<style>
  .hotkey {
    width: 220px;
    text-align: center;
    cursor: pointer;
    caret-color: transparent;
  }
  .hotkey:focus {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px rgba(79, 140, 255, 0.25);
  }
</style>
