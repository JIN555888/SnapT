<!--
  번역 기록 창(1.x HistoryForm). 왼쪽 목록에서 고르면 오른쪽에 원문과 번역문이 보인다.
  Rust 가 기록을 바꾸면 "history-changed" 이벤트를 보내므로 그때 다시 읽는다.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { api, errorText, type HistoryEntry, type Language } from "$lib/api";

  const win = getCurrentWebviewWindow();

  let items = $state<HistoryEntry[]>([]);
  // 기록을 한 번이라도 제대로 읽었는지(읽기 실패를 "기록 없음"으로 보이지 않게)
  let loaded = $state(false);
  let selectedIndex = $state(-1);
  let languages = $state<Language[]>([]);
  let engineNames = $state<Record<string, string>>({});
  // 모두 지우기 확인 중인지(1.x 의 확인 상자 대신 창 안에서 묻는다)
  let confirming = $state(false);
  // 복사 실패 같은 알림(1.x 는 메시지 상자로 보였다)
  let message = $state("");
  // 원문 칸이 차지하는 비율(두 칸 사이 막대를 끌어 바꾼다. 1.x SplitContainer 와 같다)
  let split = $state(0.5);
  let panes: HTMLDivElement | undefined = $state();

  /** 막대에 포커스가 있을 때 위·아래 화살표(Shift 는 크게)로 원문 칸 비율을 바꾼다 */
  function splitKey(e: KeyboardEvent) {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    const step = (e.shiftKey ? 0.15 : 0.05) * (e.key === "ArrowUp" ? -1 : 1);
    split = Math.min(0.9, Math.max(0.1, split + step));
  }

  /** 두 칸 사이 막대 끌기. 놓기·취소·캡처 잃음 모두 같은 정리를 한다 */
  function splitDown(e: PointerEvent) {
    if (!panes || e.button !== 0) return;
    e.preventDefault();
    const bar = e.currentTarget as HTMLElement;
    const id = e.pointerId;
    bar.setPointerCapture(id);
    const box = panes.getBoundingClientRect();
    const usable = box.height - 6;
    const min = 30;
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== id || usable <= min * 2) return;
      const y = Math.min(Math.max(ev.clientY - box.top - 3, min), usable - min);
      split = y / usable;
    };
    const end = (ev: PointerEvent) => {
      if (ev.pointerId !== id) return;
      bar.removeEventListener("pointermove", move);
      bar.removeEventListener("pointerup", end);
      bar.removeEventListener("pointercancel", end);
      bar.removeEventListener("lostpointercapture", end);
    };
    bar.addEventListener("pointermove", move);
    bar.addEventListener("pointerup", end);
    bar.addEventListener("pointercancel", end);
    bar.addEventListener("lostpointercapture", end);
  }

  let listEl: HTMLDivElement | undefined = $state();

  const selected = $derived(selectedIndex >= 0 && selectedIndex < items.length ? items[selectedIndex] : null);

  const info = $derived(
    selected
      ? `${formatTime(selected.Time, true)}   ${langName(selected.SourceLang)} → ${langName(selected.TargetLang)}   ${engineName(selected.Engine)}   (${selectedIndex + 1}/${items.length})`
      : "",
  );

  /** 1.x Theme.LangName: 코드가 같은 언어, 없으면 앞부분(zh-Hans → zh)이 같은 언어, 그것도 없으면 코드 그대로 */
  function langName(code: string): string {
    const lower = code.toLowerCase();
    const primary = lower.split("-")[0];
    return (
      languages.find((l) => l.code.toLowerCase() === lower)?.name ??
      languages.find((l) => l.code.toLowerCase().split("-")[0] === primary)?.name ??
      code
    );
  }

  /** 1.x Translator.EngineName: 모르는 번역기(빈 값 포함)는 Google 번역으로 본다 */
  function engineName(code: string): string {
    return engineNames[code.toLowerCase()] ?? engineNames["google"] ?? code;
  }

  /** ISO 8601 시각을 1.x 형식(yyyy-MM-dd HH:mm 또는 MM-dd HH:mm, 현지 시각)으로 */
  function formatTime(text: string, withYear: boolean): string {
    // 1.x(.NET)는 소수 초를 7자리까지 쓰므로 3자리로 줄여야 어느 웹뷰에서나 읽힌다
    const date = new Date(text.replace(/(\.\d{3})\d+/, "$1"));
    if (Number.isNaN(date.getTime())) return text;
    const two = (n: number) => String(n).padStart(2, "0");
    const day = `${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}:${two(date.getMinutes())}`;
    return withYear ? `${date.getFullYear()}-${day}` : day;
  }

  /** 목록 한 칸에 넣을 한 줄(줄바꿈을 빈칸으로, 120자까지) */
  function oneLine(text: string): string {
    const line = text.replace(/\r\n|\r|\n/g, " ").trim();
    return line.length > 120 ? line.slice(0, 120) : line;
  }

  function sameEntry(a: HistoryEntry, b: HistoryEntry): boolean {
    return (
      a.Time === b.Time &&
      a.Original === b.Original &&
      a.Translated === b.Translated &&
      a.SourceLang === b.SourceLang &&
      a.TargetLang === b.TargetLang &&
      a.Engine === b.Engine
    );
  }

  // 마지막으로 시작한 다시 읽기 번호(늦게 온 이전 응답은 버린다)
  let reloadSeq = 0;

  /** 기록을 다시 읽는다. 고르고 있던 기록이 남아 있으면 그대로 고르고, 없으면 맨 위를 고른다 */
  async function reload() {
    const mine = ++reloadSeq;
    let next: HistoryEntry[];
    try {
      next = await api.historyList();
    } catch (e) {
      if (mine !== reloadSeq) return;
      message = "번역 기록 읽기 실패: " + errorText(e);
      return;
    }
    if (mine !== reloadSeq) return;
    loaded = true;
    // 기다리는 사이 사용자가 고른 기록을 기준으로 다시 고른다
    const before = selected;
    items = next;
    let index = before ? next.findIndex((e) => sameEntry(e, before)) : -1;
    if (index < 0 && next.length > 0) index = 0;
    selectedIndex = index;
    if (next.length === 0) confirming = false;
  }

  async function select(index: number) {
    if (index < 0 || index >= items.length) return;
    selectedIndex = index;
    message = "";
    await tick();
    listEl?.querySelector(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" });
  }

  /** 목록에서 위·아래 화살표, Home·End, PageUp·PageDown 으로 고른다(1.x ListBox 와 같게) */
  function onListKey(e: KeyboardEvent) {
    if (items.length === 0) return;
    const page = Math.max(1, Math.floor((listEl?.clientHeight ?? 46) / 46) - 1);
    const current = Math.max(0, selectedIndex);
    let next: number;
    switch (e.key) {
      case "ArrowDown":
        next = selectedIndex < 0 ? 0 : current + 1;
        break;
      case "ArrowUp":
        next = current - 1;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = items.length - 1;
        break;
      case "PageDown":
        next = current + page;
        break;
      case "PageUp":
        next = current - page;
        break;
      default:
        return;
    }
    e.preventDefault();
    select(Math.min(items.length - 1, Math.max(0, next)));
  }

  async function copy(text: string) {
    if (text.length === 0) return;
    try {
      await writeText(text);
      message = "";
    } catch (e) {
      message = "복사 실패: " + errorText(e);
    }
  }

  async function deleteSelected() {
    if (!selected) return;
    try {
      await api.historyRemove($state.snapshot(selected));
    } catch (e) {
      message = "삭제 실패: " + errorText(e);
    }
  }

  async function clearAll() {
    confirming = false;
    try {
      await api.historyClear();
    } catch (e) {
      message = "지우기 실패: " + errorText(e);
    }
  }

  onMount(() => {
    let disposed = false;
    const off = win.listen("history-changed", () => reload());
    (async () => {
      try {
        const [langs, translate] = await Promise.all([api.languages(), api.translateInfo()]);
        if (disposed) return;
        languages = langs;
        engineNames = Object.fromEntries(translate.engines.map((e) => [e.code.toLowerCase(), e.name]));
      } catch (e) {
        // 이름을 못 받아도 코드로 보이면 되므로 기록은 계속 읽는다
        message = errorText(e);
      }
      await reload();
      // 글 상자가 아니라 목록이 먼저 포커스를 받게 한다(1.x 와 같게)
      listEl?.focus();
    })();

    // Esc: 확인 중이면 확인을 닫고, 아니면 창을 닫는다
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (confirming) confirming = false;
      else win.close();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      disposed = true;
      window.removeEventListener("keydown", onKey);
      off.then((f) => f());
    };
  });
</script>

<div class="root">
  <div
    class="list"
    role="listbox"
    tabindex="0"
    aria-label="번역 기록"
    aria-activedescendant={selected ? `item-${selectedIndex}` : undefined}
    bind:this={listEl}
    onkeydown={onListKey}
  >
    {#each items as entry, i}
      <div
        id="item-{i}"
        class="item"
        class:selected={i === selectedIndex}
        role="option"
        tabindex="-1"
        aria-selected={i === selectedIndex}
        data-index={i}
        onmousedown={(e) => {
          // 1.x ListBox 처럼 누르는 순간 고르고, 포커스는 목록에 둔다(키 처리는 목록이 한다)
          e.preventDefault();
          listEl?.focus();
          select(i);
        }}
      >
        <div class="top">{oneLine(entry.Translated)}</div>
        <div class="bottom">{formatTime(entry.Time, false)}  {oneLine(entry.Original)}</div>
      </div>
    {/each}
  </div>

  <div class="right">
    <div class="info">{info}</div>

    {#if items.length === 0}
      <div class="empty">{loaded ? "아직 번역 기록이 없습니다." : ""}</div>
    {:else}
      <div class="panes" bind:this={panes}>
        <textarea class="original" readonly value={selected?.Original ?? ""} aria-label="원문" style:flex-grow={split}></textarea>
        <!-- 키보드로도 위·아래 화살표로 칸 높이를 바꿀 수 있다(값을 가진 separator 는 포커스를 받는 조작 요소다) -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="splitter"
          role="separator"
          aria-orientation="horizontal"
          aria-label="원문·번역 칸 나누기"
          aria-valuenow={Math.round(split * 100)}
          aria-valuemin={10}
          aria-valuemax={90}
          tabindex="0"
          title="끌어서 칸 높이 조절"
          onpointerdown={splitDown}
          onkeydown={splitKey}
        ></div>
        <textarea class="translated" readonly value={selected?.Translated ?? ""} aria-label="번역" style:flex-grow={1 - split}></textarea>
      </div>
    {/if}

    {#if confirming}
      <div class="confirm" role="alertdialog" aria-label="모두 지우기 확인">
        <span>번역 기록 {items.length}건을 모두 지울까요? 되돌릴 수 없습니다.</span>
        <button type="button" class="primary" onclick={clearAll}>확인</button>
        <button type="button" onclick={() => (confirming = false)}>취소</button>
      </div>
    {:else if message}
      <div class="message">{message}</div>
    {/if}

    <div class="buttons">
      <button type="button" disabled={items.length === 0 || confirming} onclick={() => (confirming = true)}>모두 지우기</button>
      <button type="button" disabled={!selected || confirming} onclick={deleteSelected}>이 기록 삭제</button>
      <button type="button" disabled={!selected} onclick={() => copy(selected?.Original ?? "")}>원문 복사</button>
      <button type="button" class="primary" disabled={!selected} onclick={() => copy(selected?.Translated ?? "")}>번역 복사</button>
    </div>
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    margin: 0;
    height: 100%;
    overflow: hidden;
    background: #141518;
  }

  .root {
    box-sizing: border-box;
    display: flex;
    height: 100vh;
    padding: 14px;
    background: #141518;
    color: #eceef2;
    font-family: "Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans KR", sans-serif;
    /* 1.x 9.5pt */
    font-size: 12.67px;
    color-scheme: dark;
  }

  /* ---- 왼쪽 목록 ---- */

  .list {
    flex: 0 0 320px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid #2a2d34;
    border-radius: 10px;
    background: #1d1f24;
    outline: none;
  }

  .item {
    position: relative;
    box-sizing: border-box;
    height: 46px;
    padding: 4px 8px 0 12px;
    border-radius: 7px;
    cursor: default;
    -webkit-user-select: none;
    user-select: none;
  }

  .item.selected {
    background: rgba(79, 140, 255, 0.14);
  }

  /* 고른 칸 왼쪽의 파란 막대 */
  .item.selected::before {
    content: "";
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 3px;
    border-radius: 2px;
    background: #4f8cff;
  }

  .list:focus-visible .item.selected {
    box-shadow: inset 0 0 0 1px #4f8cff;
  }

  /* 고른 기록이 없어도 목록에 포커스가 있음을 보인다 */
  .list:focus-visible {
    border-color: #4f8cff;
  }

  .top,
  .bottom {
    overflow: hidden;
    white-space: pre;
    text-overflow: ellipsis;
  }

  .top {
    height: 20px;
    line-height: 20px;
  }

  .bottom {
    height: 18px;
    line-height: 18px;
    color: #969ba8;
    /* 1.x 8.5pt */
    font-size: 11.33px;
  }

  /* ---- 오른쪽 ---- */

  .right {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding-left: 14px;
  }

  .info {
    flex: 0 0 26px;
    line-height: 26px;
    color: #969ba8;
    white-space: pre;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .empty {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #969ba8;
  }

  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .splitter {
    flex: 0 0 6px;
    cursor: row-resize;
    touch-action: none;
  }

  textarea:focus-visible {
    border-color: #4f8cff;
  }

  textarea {
    flex: 1 1 0;
    /* 창을 줄여도 두 칸이 한 줄 이상은 보이게 한다 */
    box-sizing: border-box;
    min-height: 30px;
    margin: 0;
    padding: 8px 10px;
    border: 1px solid #2a2d34;
    border-radius: 10px;
    outline: none;
    resize: none;
    background: #1d1f24;
    font: inherit;
    overflow-y: auto;
  }

  .original {
    color: #969ba8;
  }

  .translated {
    color: #eceef2;
    /* 1.x 11pt */
    font-size: 14.67px;
  }

  .confirm,
  .message {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 8px;
  }

  .confirm span {
    flex: 1;
  }

  .message {
    color: #969ba8;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 8px;
  }

  button {
    height: 30px;
    padding: 0 14px;
    border: 1px solid #353943;
    border-radius: 7px;
    background: #272a31;
    color: #eceef2;
    font: inherit;
    cursor: pointer;
  }

  button:hover:not(:disabled) {
    background: #30343c;
  }

  button:active:not(:disabled) {
    background: #22252b;
  }

  /* 밝은 파랑 위의 흰 글자는 대비가 모자라(3.2:1) 어두운 글자를 쓴다(5:1 이상) */
  button.primary {
    border-color: #4f8cff;
    background: #4f8cff;
    color: #101318;
    font-weight: 600;
  }

  button:focus-visible,
  .splitter:focus-visible {
    outline: 2px solid #4f8cff;
    outline-offset: 1px;
  }

  button.primary:hover:not(:disabled) {
    background: #689eff;
  }

  button.primary:active:not(:disabled) {
    background: #4f8cff;
  }

  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
