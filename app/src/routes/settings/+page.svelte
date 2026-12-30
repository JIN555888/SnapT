<!--
  설정 창(1.x SettingsForm). 왼쪽 분류 메뉴, 가운데 항목, 오른쪽 미리보기(실제 결과 창과 같은 모양).
  설정 사본을 고치다가 저장을 누르면 Rust 에 넘기고 창을 닫는다. 취소하면 바꾼 것은 버린다.
  미리보기 숨기기와 진단 기록 켜기/끄기는 1.x 처럼 저장 단추와 관계없이 바로 적용한다.
-->
<script lang="ts">
  import "$lib/settings/settings.css";
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
  import { api, errorText, type AppConfig } from "$lib/api";
  import type { SettingsEnv } from "$lib/settings/env";
  import { clearHotkeyRejections, displayHotkey, hasRejectedHotkey, hotkeyChecksDone } from "$lib/settings/hotkey";
  import {
    APPEARANCE_KEYS,
    defaultConfig,
    normalizePositionMode,
    normalizeSlots,
    sortedGlossaryLines,
  } from "$lib/settings/defaults";
  import ConfirmDialog from "$lib/settings/ConfirmDialog.svelte";
  import Preview from "$lib/settings/Preview.svelte";
  import BehaviorPage from "$lib/settings/BehaviorPage.svelte";
  import OcrPage from "$lib/settings/OcrPage.svelte";
  import TranslatorPage from "$lib/settings/TranslatorPage.svelte";
  import GlossaryPage from "$lib/settings/GlossaryPage.svelte";
  import SizePage from "$lib/settings/SizePage.svelte";
  import TextPage from "$lib/settings/TextPage.svelte";
  import ColorPage from "$lib/settings/ColorPage.svelte";
  import DisplayPage from "$lib/settings/DisplayPage.svelte";
  import AboutPage from "$lib/settings/AboutPage.svelte";

  const win = getCurrentWebviewWindow();

  // 1.x 와 같은 분류·순서
  const pages = ["동작", "글자 인식", "번역기", "용어집", "크기", "글자", "색", "표시 항목", "정보"];
  // 분류 아이콘(선으로 그린 24px 아이콘의 내용. 순서는 pages 와 같다)
  const icons = [
    '<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M7 15h10"/>',
    '<path d="M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2M7 8h8M7 12h10M7 16h6"/>',
    '<path d="m5 8 6 6M4 14l6-6 2-3M2 5h12M7 2h1M22 22l-5-10-5 10M14 18h6"/>',
    '<path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5a2.5 2.5 0 0 1 0-5H20"/>',
    '<path d="M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3"/>',
    '<path d="M4 7V4h16v3M9 20h6M12 4v16"/>',
    '<circle cx="13.5" cy="6.5" r="1"/><circle cx="17.5" cy="10.5" r="1"/><circle cx="8.5" cy="7.5" r="1"/><circle cx="6.5" cy="12.5" r="1"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.9 0 1.6-.7 1.6-1.7 0-.4-.2-.8-.4-1.1-.3-.3-.4-.7-.4-1.1 0-.9.7-1.7 1.7-1.7H16c3.1 0 5.6-2.5 5.6-5.6C21.6 6 17.5 2 12 2z"/>',
    '<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
    '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/>',
  ];
  const svg = (body: string) =>
    `<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
  let selected = $state(0);

  let config = $state<AppConfig | null>(null);
  // 마지막으로 저장된 상태(바꾼 것이 있는지 비교용)
  let savedJson = $state("");
  // 기본값으로 되돌린 항목(연 때의 값과 같아도 저장한다. 그 사이 다른 창이 바꾼 값을 기본값으로 되돌리게).
  // 저장하지 않은 변경으로도 센다(취소할 때 묻게)
  const resetKeys = new SvelteSet<keyof AppConfig>();
  let autostart = $state(false);
  let autostartSaved = $state(false);
  let saving = $state(false);
  let downloading = $state(false);
  let loadError = $state("");

  let message = $state("");
  let messageError = $state(false);

  interface DialogState {
    message: string;
    okText: string;
    cancelText: string;
    resolve: (ok: boolean) => void;
  }
  let dialog = $state<DialogState | null>(null);

  function ask(text: string, okText = "확인", cancelText = "취소"): Promise<boolean> {
    // 이미 떠 있는 확인 상자는 취소로 닫는다
    dialog?.resolve(false);
    return new Promise((resolve) => {
      dialog = { message: text, okText, cancelText, resolve };
    });
  }

  function answer(ok: boolean) {
    const d = dialog;
    dialog = null;
    d?.resolve(ok);
  }

  function say(text: string, error = false) {
    message = text;
    messageError = error;
  }

  const env: SettingsEnv = $state({ os: "windows", info: null, languages: [], translate: null, ask, say });

  let dirty = $derived(config !== null && (JSON.stringify(config) !== savedJson || autostart !== autostartSaved || resetKeys.size > 0));
  let showPreview = $derived(config?.ShowSettingsPreview ?? true);

  let content: HTMLElement | undefined = $state();

  function selectPage(index: number) {
    selected = index;
    if (content) content.scrollTop = 0;
  }

  /** 바로 저장한 항목을 "저장된 상태"에도 반영한다(취소할 때 바뀐 것으로 보지 않게) */
  function markSaved<K extends keyof AppConfig>(key: K, value: AppConfig[K]) {
    const saved = JSON.parse(savedJson) as AppConfig;
    saved[key] = value;
    savedJson = JSON.stringify(saved);
  }

  function copyKey<K extends keyof AppConfig>(to: AppConfig, from: AppConfig, key: K) {
    to[key] = from[key];
  }

  function defaults(): AppConfig {
    return defaultConfig(env.os, env.translate?.defaultGeminiModel ?? "");
  }

  // ---- 바로 적용하는 항목 ----

  /** 미리보기를 숨기거나 보이고, 그 선택을 바로 저장한다(다음에 설정 창을 열 때도 유지) */
  async function togglePreview() {
    if (!config) return;
    const show = !config.ShowSettingsPreview;
    config.ShowSettingsPreview = show;
    try {
      await api.updateConfig({ ShowSettingsPreview: show });
      // 저장에 성공했을 때만 "저장된 상태"로 본다(실패하면 취소할 때 바뀐 것으로 묻는다)
      markSaved("ShowSettingsPreview", show);
    } catch (e) {
      say("config.json 저장 실패: " + errorText(e), true);
    }
  }

  /** 진단 기록을 켜거나 끈다. 저장 단추와 관계없이 바로 적용하고 설정 파일에도 적는다 */
  async function setDebugLog(on: boolean) {
    if (!config) return;
    config.DebugLog = on;
    try {
      await api.updateConfig({ DebugLog: on });
      markSaved("DebugLog", on);
    } catch (e) {
      config.DebugLog = !on;
      say("config.json 저장 실패: " + errorText(e), true);
    }
  }

  // ---- 초기화 ----

  /**
   * 모든 설정을 처음 설치했을 때의 값으로 되돌린다(저장을 눌러야 실제로 적용된다).
   * 사용자가 직접 넣은 자료(Gemini API 키, 용어집)와 설정 창에 없는 값(지난 영역, Gemini 모델)은 그대로 둔다.
   */
  async function resetAll() {
    if (!config) return;
    const yes = await ask(
      "모든 설정을 처음 값으로 되돌릴까요?\n\n" +
        "· 단축키, 언어, 번역기 순위, 창 위치·크기·글자·색, 표시 항목이 기본값이 됩니다.\n" +
        "· Gemini API 키와 용어집은 그대로 둡니다.\n" +
        "· 저장을 눌러야 적용됩니다. 취소를 누르면 되돌리지 않습니다.",
    );
    if (!yes || !config) return;
    const next = defaults();
    next.GeminiApiKey = config.GeminiApiKey;
    next.Glossary = config.Glossary;
    next.ShowSettingsPreview = config.ShowSettingsPreview;
    next.LastRegion = config.LastRegion;
    next.GeminiModel = config.GeminiModel || next.GeminiModel;
    for (const key of Object.keys(next) as (keyof AppConfig)[]) {
      if (!["GeminiApiKey", "Glossary", "ShowSettingsPreview", "LastRegion", "GeminiModel", "DebugLog"].includes(key)) resetKeys.add(key);
    }
    config = next;
    // 단축키 칸에 남은 거절 표시와 확인 중인 결과를 지운다(기본 단축키는 저장할 때 다시 확인한다)
    clearHotkeyRejections();
    // 자동 실행은 설정 파일이 아니라 운영체제 등록 상태이므로 따로 끈다(기본값은 끔)
    autostart = false;
    say("기본값으로 되돌렸습니다. 저장을 눌러야 적용됩니다.");
  }

  /** 크기·글자·색·표시 항목을 처음 값으로 되돌린다(저장을 눌러야 실제로 적용된다) */
  function resetAppearance() {
    if (!config) return;
    const d = defaults();
    for (const key of APPEARANCE_KEYS) {
      copyKey(config, d, key);
      resetKeys.add(key);
    }
  }

  // ---- 저장·닫기 ----

  async function closeWindow() {
    // 창을 닫으면 내려받기를 멈춘다(1.x 와 같다. X 단추로 닫으면 Rust 가 창이 없어질 때 멈춘다)
    if (downloading) await api.paddleCancel().catch(() => {});
    await win.close();
  }

  /** 연 뒤로 바꾼 항목만 고른다(다른 창이 그 사이 바꾼 값·지난 영역을 덮지 않게) */
  function changedFields(next: AppConfig): Partial<AppConfig> {
    const saved = JSON.parse(savedJson) as AppConfig;
    const patch: Record<string, unknown> = {};
    for (const key of Object.keys(next) as (keyof AppConfig)[]) {
      if (key === "LastRegion") continue;
      if (resetKeys.has(key) || JSON.stringify(next[key]) !== JSON.stringify(saved[key])) patch[key] = next[key];
    }
    return patch as Partial<AppConfig>;
  }

  async function save() {
    if (!config || saving) return;
    saving = true;
    try {
      // 방금 누른 단축키를 확인하는 중이면 끝난 뒤의 값으로 저장한다
      await hotkeyChecksDone();
      await tick();
      if (!config) return;
      // 방금 누른 조합이 거절됐으면 옛 조합으로 저장하지 않고 창을 열어 둔다
      if (hasRejectedHotkey()) {
        selectPage(0);
        say("거절된 단축키가 있습니다. 다른 조합을 누르세요(원래 쓰던 조합을 다시 눌러도 됩니다).", true);
        return;
      }
      const hotkey = config.Hotkey.trim();
      const extras = [config.RepeatHotkey.trim(), config.ClipboardHotkey.trim()];
      if (!hotkey) {
        selectPage(0);
        say("단축키를 지정하세요.", true);
        return;
      }
      // 지금 저장된 조합을 그대로 두면 "등록 가능" 검사는 하지 않는다(전역 단축키를 못 쓰는 환경·다른 앱이 쓰는 경우에도
      // 다른 설정은 저장할 수 있게. 트레이 메뉴로도 캡처할 수 있다). 바꾼 조합만 등록할 수 있는지 본다
      const before = JSON.parse(savedJson || "{}") as Partial<AppConfig>;
      const kept = (text: string, old: string | undefined) => text.toLowerCase() === (old ?? "").trim().toLowerCase();
      const main = await api.hotkeyCheck(hotkey);
      if (!main.valid || (!main.available && !kept(hotkey, before.Hotkey))) {
        selectPage(0);
        say(`${displayHotkey(hotkey, env.os)} 는 등록할 수 없습니다. 다른 조합을 고르세요.`, true);
        return;
      }
      // 세 단축키 중 같은 조합이 있으면 하나만 동작하므로 막는다
      // "Win+Shift+Q" 와 "Shift+Win+Q" 처럼 순서만 다른 같은 조합도 같게 본다
      const used = [main.canonical.toLowerCase()];
      const olds = [before.RepeatHotkey, before.ClipboardHotkey];
      for (const [i, extra] of extras.entries()) {
        if (!extra) continue;
        const check = await api.hotkeyCheck(extra);
        if (!check.valid || (!check.available && !kept(extra, olds[i]))) {
          selectPage(0);
          say(`${displayHotkey(extra, env.os)} 는 등록할 수 없습니다. 다른 조합을 고르세요.`, true);
          return;
        }
        if (used.includes(check.canonical.toLowerCase())) {
          selectPage(0);
          say(`${displayHotkey(extra, env.os)} 를 두 곳에 지정했습니다. 단축키는 서로 달라야 합니다.`, true);
          return;
        }
        used.push(check.canonical.toLowerCase());
      }

      // 자동 실행은 실제 등록 상태와 다를 때만 바꾼다
      if (autostart !== autostartSaved) {
        try {
          if (autostart) await enable();
          else await disable();
          autostartSaved = autostart;
        } catch (e) {
          say("자동 실행 설정 실패: " + errorText(e), true);
          return;
        }
      }

      const next: AppConfig = {
        ...$state.snapshot(config),
        Hotkey: hotkey,
        RepeatHotkey: extras[0],
        ClipboardHotkey: extras[1],
        GeminiApiKey: config.GeminiApiKey.trim(),
      };
      try {
        await api.updateConfig(changedFields(next));
      } catch (e) {
        say("config.json 저장 실패: " + errorText(e), true);
        return;
      }
      savedJson = JSON.stringify(config);
      await closeWindow();
    } catch (e) {
      say(errorText(e), true);
    } finally {
      saving = false;
    }
  }

  async function cancel() {
    if (dirty && !(await ask("저장하지 않고 닫을까요?", "저장하지 않고 닫기", "계속 편집"))) return;
    await closeWindow();
  }

  onMount(() => {
    (async () => {
      try {
        const [c, info, languages, translate, auto] = await Promise.all([
          api.getConfig(),
          api.appInfo(),
          api.languages(),
          api.translateInfo(),
          isEnabled().catch(() => false),
        ]);
        env.os = info.os;
        env.info = info;
        env.languages = languages;
        env.translate = translate;
        // 편집 화면이 보이는 모양으로 먼저 정리해 둔다(열기만 하고 닫을 때 바뀐 것으로 보지 않게)
        c.TranslateOrder = normalizeSlots(c.TranslateOrder);
        c.Glossary = sortedGlossaryLines(c.Glossary);
        c.PositionMode = normalizePositionMode(c.PositionMode);
        savedJson = JSON.stringify(c);
        config = c;
        autostart = autostartSaved = auto;
      } catch (e) {
        loadError = "설정을 읽지 못했습니다: " + errorText(e);
      }
    })();

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !dialog && !e.defaultPrevented) {
        e.preventDefault();
        cancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
</script>

<div class="settings">
  {#if config}
    <div class="main">
      <nav class="nav controls">
        <div class="brand">
          <img src="/favicon.png" alt="" width="26" height="26" />
          <div class="brand-text">
            <div class="brand-name">SnapTranslate</div>
            <div class="brand-sub">설정</div>
          </div>
        </div>
        {#each pages as title, i (title)}
          <button
            class="nav-item"
            class:selected={i === selected}
            aria-current={i === selected ? "page" : undefined}
            title={title}
            onclick={() => selectPage(i)}
          >
            <span class="nav-icon" aria-hidden="true">{@html svg(icons[i])}</span>
            <span class="nav-label">{title}</span>
          </button>
        {/each}
      </nav>

      <!-- 저장하는 동안에는 편집을 막는다(보낸 값 뒤에 고친 값까지 저장된 것으로 보고 창을 닫지 않게) -->
      <main class="content controls" class:wide={!showPreview} bind:this={content} inert={saving} aria-busy={saving}>
        <BehaviorPage bind:config bind:autostart {env} visible={selected === 0} />
        <OcrPage bind:config bind:downloading {env} visible={selected === 1} />
        <TranslatorPage bind:config {env} visible={selected === 2} />
        <GlossaryPage bind:config visible={selected === 3} />
        <SizePage bind:config visible={selected === 4} />
        <TextPage bind:config os={env.os} visible={selected === 5} />
        <ColorPage bind:config visible={selected === 6} onResetAppearance={resetAppearance} />
        <DisplayPage bind:config visible={selected === 7} />
        <AboutPage bind:config {env} visible={selected === 8} onDebugLog={setDebugLog} />
      </main>

      <!-- 미리보기 접기/펴기. 항목 영역과 미리보기 사이의 서랍 손잡이 -->
      <div class="toggle-host">
        <button
          class="toggle"
          title={showPreview ? "미리보기 숨기기" : "미리보기 보이기"}
          aria-label={showPreview ? "미리보기 숨기기" : "미리보기 보이기"}
          onclick={togglePreview}>{showPreview ? "◀" : "▶"}</button
        >
      </div>

      {#if showPreview}
        <aside class="preview-host">
          <Preview {config} languages={env.languages} />
        </aside>
      {/if}
    </div>

    <footer class="footer controls">
      <span class="message" class:error={messageError} title={message}>{message}</span>
      <button class="btn" disabled={saving} onclick={resetAll}>설정 초기화</button>
      <button class="btn primary" disabled={saving} onclick={save}>저장</button>
      <button class="btn" disabled={saving} onclick={cancel}>취소</button>
    </footer>
  {:else}
    <div class="loading">{loadError || "설정을 불러오는 중…"}</div>
  {/if}

  {#if dialog}
    <div class="controls">
      <ConfirmDialog
        message={dialog.message}
        okText={dialog.okText}
        cancelText={dialog.cancelText}
        onOk={() => answer(true)}
        onCancel={() => answer(false)}
      />
    </div>
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    margin: 0;
    height: 100%;
    overflow: hidden;
    background: #141518;
  }
  .settings {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    -webkit-user-select: none;
    user-select: none;
  }
  .main {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .nav {
    flex: none;
    width: 176px;
    box-sizing: border-box;
    padding: 16px 10px 10px;
    overflow-y: auto;
    background: var(--nav);
    border-right: 1px solid var(--card-line);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 2px 8px 18px;
  }
  .brand img {
    border-radius: 7px;
  }
  .brand-name {
    color: var(--text);
    font-size: 13.5px;
    font-weight: 700;
  }
  .brand-sub {
    color: var(--sub);
    font-size: 11.5px;
  }
  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 38px;
    margin-bottom: 2px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--sub);
    font: inherit;
    font-size: 13.5px;
    text-align: left;
    cursor: pointer;
    transition: background 0.12s, color 0.12s;
  }
  .nav-icon {
    display: inline-flex;
    opacity: 0.9;
  }
  .nav-item:hover {
    background: var(--field);
    color: var(--text);
  }
  /* 고른 분류는 강조 색으로 옅게 칠한다 */
  .nav-item.selected {
    background: var(--accent-soft);
    color: #cfe0ff;
    font-weight: 700;
  }
  .nav-item.selected .nav-icon {
    color: var(--accent);
    opacity: 1;
  }
  .nav-item:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .content {
    flex: 1 1 0;
    min-width: 420px;
    max-width: 660px;
    overflow-y: auto;
    background: var(--back);
    -webkit-user-select: text;
    user-select: text;
  }
  .content.wide {
    max-width: none;
  }
  .toggle-host {
    flex: none;
    width: 26px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .toggle {
    width: 18px;
    height: 64px;
    padding: 0;
    border: 0;
    border-radius: 9px;
    /* 주변 회색과 겹치지 않게 가라앉힌 파랑(누를 수 있는 것임이 보이게) */
    background: #243a66;
    color: #fff;
    font-size: 10px;
    cursor: pointer;
    transition: background 0.12s;
  }
  .toggle:hover {
    background: var(--accent);
  }
  .preview-host {
    flex: 1 1 0;
    min-width: 220px;
    padding: 12px 12px 0 0;
  }
  .footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 16px;
    border-top: 1px solid var(--card-line);
    background: var(--nav);
  }
  .message {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--sub);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .message.error {
    color: var(--danger);
  }
  .footer .btn {
    min-width: 76px;
  }
  /* 좁은 창(최소 720px)에서도 미리보기까지 잘리지 않게: 왼쪽 분류는 아이콘만, 항목 이름 열·최소 폭을 줄인다 */
  @media (max-width: 900px) {
    .nav {
      width: 60px;
      padding: 16px 8px 10px;
    }
    .brand {
      justify-content: center;
      padding: 2px 0 18px;
    }
    .brand-text,
    .nav-label {
      display: none;
    }
    .nav-item {
      justify-content: center;
      padding: 0;
    }
    .content {
      min-width: 360px;
      --label-w: 116px;
    }
    .preview-host {
      min-width: 200px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .nav-item,
    .toggle {
      transition: none;
    }
  }
  .loading {
    margin: auto;
    color: var(--sub);
  }
</style>
