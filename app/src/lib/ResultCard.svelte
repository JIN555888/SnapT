<!--
  결과 창의 모양(제목 줄·언어 줄·원문/번역 칸·아래 줄). 결과 창과 설정 창 미리보기가 같이 쓴다.
  preview 면 모양만 보이고 동작(끌기·크기 조절)은 하지 않는다.
-->
<script lang="ts">
  import type { AppConfig, Language } from "./api";
  import { ROW, color, contrastText, fontFamily, lighten, pt, readableOn, showsTranslated } from "./theme";

  interface Props {
    config: AppConfig;
    languages: Language[];
    preview?: boolean;
    /** macOS 인지(글자 크기 휠의 보조 키, 가장자리 끌기 방식이 다르다) */
    mac?: boolean;
    original: string;
    translated: string;
    /** 번역 칸에 번역문이 아니라 안내 글(진행 상태·오류)이 들어 있는지 */
    translatedIsNote?: boolean;
    /** 안내 글 뒤에 움직이는 점을 보일지(일하는 중) */
    busy?: boolean;
    status: string;
    engineName?: string;
    source: string;
    target: string;
    opacity: number;
    canRetranslate?: boolean;
    canCopy?: boolean;
    onSource?: (code: string) => void;
    onTarget?: (code: string) => void;
    onOriginalInput?: (text: string) => void;
    onRetranslate?: () => void;
    onSpeak?: () => void;
    onCopy?: () => void;
    onClose?: () => void;
    onSettings?: () => void;
    /** 투명도 막대를 움직이는 중(commit=false) / 놓았을 때(commit=true) */
    onOpacity?: (value: number, commit: boolean) => void;
    /** 원문·번역 칸 사이 막대를 끌었을 때(놓으면 commit) */
    onSplit?: (originalHeight: number, commit: boolean) => void;
    /** Ctrl(macOS 는 Cmd) + 휠로 글자 크기 바꾸기 */
    onFontWheel?: (which: "original" | "translated", step: number) => void;
    onDragStart?: () => void;
    /** 가장자리를 눌렀을 때. macOS 는 포인터를 잡아야 하므로 pointerdown, 그 밖은 mousedown 을 넘긴다 */
    onResizeStart?: (direction: string, e: MouseEvent) => void;
    onContextMenu?: (e: MouseEvent) => void;
  }

  let {
    config,
    languages,
    preview = false,
    mac = false,
    original,
    translated,
    translatedIsNote = false,
    busy = false,
    status,
    engineName = "",
    source,
    target,
    opacity,
    canRetranslate = false,
    canCopy = false,
    onSource,
    onTarget,
    onOriginalInput,
    onRetranslate,
    onSpeak,
    onCopy,
    onClose,
    onSettings,
    onOpacity,
    onSplit,
    onFontWheel,
    onDragStart,
    onResizeStart,
    onContextMenu,
  }: Props = $props();

  /** 목록에 없는 언어(예: 설정에 직접 적은 "it")를 쓰고 있으면 그 코드도 목록에 넣는다(1.x 와 같이 지금 값이 보이게) */
  function withCurrent(list: Language[], code: string): Language[] {
    if (!code || code === "auto" || list.some((l) => l.code === code)) return list;
    return [...list, { code, name: code }];
  }

  let back = $derived(color(config.BackgroundColor, "#1E1F24"));
  let card = $derived(color(config.CardColor, "#2A2C33"));
  let accent = $derived(color(config.AccentColor, "#4F8CFF"));
  let label = $derived(color(config.LabelColor, "#969BA8"));
  let field = $derived(color(config.FieldColor, "#363942"));
  let badge = $derived(color(config.EngineBadgeColor, accent));
  let showOriginal = $derived(config.ShowOriginal);
  let showTranslated = $derived(showsTranslated(config));

  let body: HTMLDivElement | undefined = $state();

  // 원문·번역 칸 사이 막대 끌기
  function splitDown(e: PointerEvent) {
    if (preview || !body) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const top = body.getBoundingClientRect().top + ROW.pane;
    const total = body.clientHeight - ROW.pane * 2 - ROW.splitter;
    const id = e.pointerId;
    const at = (ev: PointerEvent) => Math.round(Math.min(Math.max(ev.clientY - top, 20), total - 20));
    let last = at(e);
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== id) return;
      last = at(ev);
      onSplit?.(last, false);
    };
    // 놓기·취소·캡처 잃음 모두 같은 정리를 한 번만 한다(끌기가 끝난 뒤 막대를 지나기만 해도 높이가 바뀌지 않게)
    let done = false;
    const end = (ev: PointerEvent) => {
      if (ev.pointerId !== id || done) return;
      done = true;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", end);
      el.removeEventListener("pointercancel", end);
      el.removeEventListener("lostpointercapture", end);
      if (ev.type === "pointerup") last = at(ev);
      onSplit?.(last, true);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", end);
    el.addEventListener("lostpointercapture", end);
  }

  // 제목 줄을 숨겨도 창을 옮길 수 있게 칸 여백·칸 제목도 끌 수 있게 한다
  function dragFrom(e: MouseEvent) {
    if (preview || e.button !== 0) return;
    const t = e.target as HTMLElement;
    if (t.closest("textarea, select, button, input, .text")) return;
    onDragStart?.();
  }

  // 칸 나누기 막대에 포커스가 있을 때 위·아래 화살표(Shift 는 크게)로 원문 칸 높이를 바꾼다
  function splitKey(e: KeyboardEvent) {
    if (preview || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    const step = (e.shiftKey ? 40 : 10) * (e.key === "ArrowUp" ? -1 : 1);
    onSplit?.(config.OriginalHeight + step, true);
  }

  function wheel(which: "original" | "translated", e: WheelEvent) {
    // macOS 의 Ctrl + 휠은 화면 확대라 Cmd 를 쓴다
    if (!(mac ? e.metaKey : e.ctrlKey) || preview) return;
    e.preventDefault();
    onFontWheel?.(which, e.deltaY < 0 ? 0.5 : -0.5);
  }

  const edges = ["North", "South", "East", "West", "NorthEast", "NorthWest", "SouthEast", "SouthWest"];
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="window"
  class:preview
  style:--back={back}
  style:--card={card}
  style:--accent={accent}
  style:--caption={readableOn(accent, card)}
  style:--label={label}
  style:--field={field}
  style:--field-text={contrastText(field)}
  style:--field-hover={lighten(field)}
  style:--field-hover-text={contrastText(lighten(field))}
  style:--accent-text={contrastText(accent)}
  style:--accent-hover={lighten(accent)}
  style:--accent-hover-text={contrastText(lighten(accent))}
  style:opacity={preview ? 1 : opacity / 100}
  style:font-family={fontFamily(config.FontName)}
  onmousedown={dragFrom}
  oncontextmenu={(e) => {
    if (preview) return;
    if ((e.target as HTMLElement).closest("textarea")) return;
    e.preventDefault();
    onContextMenu?.(e);
  }}
>
  {#if config.ShowTitleBar}
    <div class="title" style:height="{ROW.title}px">
      <span class="logo" aria-hidden="true"></span>
      <span class="name">SnapTranslate</span>
      {#if config.CloseOnEsc}<span class="hint">· Esc 닫기</span>{/if}
      <span class="spacer"></span>
      <button class="icon" title="설정" aria-label="설정" onclick={() => onSettings?.()}>⚙</button>
      <button class="icon close" title="닫기" aria-label="닫기" onclick={() => onClose?.()}>✕</button>
    </div>
  {:else}
    <button class="icon close float" title="닫기" aria-label="닫기" onclick={() => onClose?.()}>✕</button>
    {#if config.ShowDragHandle}
      <div
        class="dot"
        title="끌어서 창 옮기기"
        style:width="{config.DragHandleSize}px"
        style:height="{config.DragHandleSize}px"
        style:background={color(config.DragHandleColor, "#FFCC40")}
      ></div>
    {/if}
  {/if}

  {#if config.ShowLanguageRow}
    <div class="lang" style:height="{ROW.lang}px">
      <select aria-label="원문 언어" value={source} disabled={preview} onchange={(e) => onSource?.((e.target as HTMLSelectElement).value)}>
        <option value="auto">자동 감지</option>
        {#each withCurrent(languages, source) as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
      </select>
      <span class="arrow" aria-hidden="true">→</span>
      <select aria-label="번역 언어" value={target} disabled={preview} onchange={(e) => onTarget?.((e.target as HTMLSelectElement).value)}>
        {#each withCurrent(languages, target) as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
      </select>
    </div>
  {/if}

  <div class="body" bind:this={body}>
    {#if showOriginal}
      <div
        class="pane"
        style:height={showTranslated ? `${config.OriginalHeight}px` : undefined}
        style:flex={showTranslated ? "none" : "1"}
      >
        {#if config.ShowCaptions}<div class="caption">원문</div>{/if}
        <textarea
          class="text"
          aria-label="원문"
          spellcheck="false"
          readonly={preview}
          value={original}
          style:color={color(config.OriginalColor, "#969BA8")}
          style:font-size={pt(config.OriginalFontSize)}
          oninput={(e) => onOriginalInput?.((e.target as HTMLTextAreaElement).value)}
          onwheel={(e) => wheel("original", e)}
        ></textarea>
      </div>
    {/if}
    {#if showOriginal && showTranslated}
      <!-- 키보드로도 위·아래 화살표로 칸 높이를 바꿀 수 있다(값을 가진 separator 는 포커스를 받는 조작 요소다) -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="splitter"
        role="separator"
        aria-orientation="horizontal"
        aria-label="원문·번역 칸 나누기"
        aria-valuenow={config.OriginalHeight}
        aria-valuemin={20}
        aria-valuemax={config.OriginalHeight + config.TranslatedHeight - 20}
        tabindex={preview ? -1 : 0}
        style:height="{ROW.splitter}px"
        onpointerdown={splitDown}
        onkeydown={splitKey}
      ></div>
    {/if}
    {#if showTranslated}
      <div class="pane grow">
        {#if config.ShowCaptions}<div class="caption">번역</div>{/if}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="text translated"
          role="region"
          aria-label="번역"
          aria-live="polite"
          style:color={translatedIsNote ? label : color(config.TranslatedColor, "#ECEEF2")}
          style:font-size={pt(config.TranslatedFontSize)}
          onwheel={(e) => wheel("translated", e)}
        >
          {translated}{#if busy}<span class="busy"><i></i><i></i><i></i></span>{/if}
        </div>
      </div>
    {/if}
    {#if config.ShowEngine && engineName && !translatedIsNote}
      <div class="badge" style:background={badge} style:color={contrastText(badge)} style:font-size={pt(config.EngineBadgeFontSize)}>
        번역기 · {engineName}
      </div>
    {/if}
  </div>

  {#if config.ShowBottomBar}
    <div class="bottom" style:height="{ROW.bottom}px">
      <span class="status">{status}</span>
      <span class="opacity-label" aria-hidden="true">투명도</span>
      <input
        type="range"
        aria-label="투명도"
        min="30"
        max="100"
        value={opacity}
        disabled={preview}
        oninput={(e) => onOpacity?.(Number((e.target as HTMLInputElement).value), false)}
        onchange={(e) => onOpacity?.(Number((e.target as HTMLInputElement).value), true)}
      />
      <button class="btn" onclick={() => onSpeak?.()} disabled={!preview && !canCopy}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M11 5 6 9H2v6h4l5 4V5zM15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14" /></svg>읽기
      </button>
      <button class="btn" onclick={() => onRetranslate?.()} disabled={!preview && !canRetranslate}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21 12a9 9 0 1 1-3-6.7L21 8M21 3v5h-5" /></svg>다시 번역
      </button>
      <button class="btn primary" onclick={() => onCopy?.()} disabled={!preview && !canCopy}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2" /><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1" /></svg>복사
      </button>
    </div>
  {/if}

  {#if !preview}
    {#each edges as edge (edge)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="edge {edge}"
        onpointerdown={(e) => { if (mac && e.button === 0) onResizeStart?.(edge, e); }}
        onmousedown={(e) => { e.stopPropagation(); if (!mac && e.button === 0) onResizeStart?.(edge, e); }}
      ></div>
    {/each}
  {/if}
</div>

<style>
  .window {
    position: relative;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    padding: 6px;
    background: var(--back);
    color: var(--label);
    border-radius: 12px;
    border: 1px solid rgba(255, 255, 255, 0.09);
    overflow: hidden;
    -webkit-user-select: none;
    user-select: none;
    font-size: 13px;
  }
  .preview {
    pointer-events: none;
  }
  .title {
    flex: none;
    display: flex;
    align-items: center;
    padding-left: 6px;
    gap: 6px;
    cursor: default;
  }
  .logo {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 8px var(--accent);
  }
  .name {
    font-weight: 700;
    font-size: 12px;
    letter-spacing: 0.2px;
  }
  .hint {
    font-size: 12px;
  }
  .spacer {
    flex: 1;
  }
  .icon {
    width: 32px;
    height: 26px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--label);
    font-size: 13px;
    cursor: pointer;
  }
  .icon:hover {
    background: var(--field);
  }
  .icon.close:hover {
    background: #e5484d;
    color: #fff;
  }
  .icon:focus-visible,
  .btn:focus-visible,
  select:focus-visible,
  .splitter:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  /* 제목 줄이 없을 때의 닫기: 24px 이상, 크기 조절 가장자리보다 위에 둬 누르면 늘 닫히게 한다 */
  .float {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 26px;
    height: 24px;
    font-size: 11px;
    z-index: 6;
  }
  .dot {
    position: absolute;
    top: 3px;
    left: 3px;
    border-radius: 50%;
    cursor: move;
    z-index: 3;
  }
  .lang {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px 6px 0;
  }
  select {
    width: 150px;
    height: 30px;
    padding: 0 8px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 7px;
    background: var(--field);
    color: var(--field-text);
    font: inherit;
    font-size: 13px;
  }
  .arrow {
    color: var(--label);
  }
  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 4px;
  }
  /* 칸이 아주 낮아도 글이 한 줄은 보이게, 칸 높이에 따라 제목·여백을 줄인다(아래 @container) */
  .pane {
    container-type: size;
    display: flex;
    flex-direction: column;
    min-height: 20px;
    padding: 0;
    background: var(--card);
    border: 1px solid rgba(255, 255, 255, 0.04);
    border-radius: 9px;
    box-sizing: border-box;
    overflow: hidden;
  }
  .pane:focus-within {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .grow {
    flex: 1;
  }
  .caption {
    flex: none;
    margin: 8px 6px 0 12px;
    height: 22px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.6px;
    /* 작은 글자이므로 칸 배경 위에서 4.5:1 이 되게 맞춘 강조색 */
    color: var(--caption);
  }
  .text {
    flex: 1;
    min-height: 0;
    margin: 0 6px 8px 12px;
    padding: 0 6px 0 0;
    border: 0;
    outline: none;
    resize: none;
    background: transparent;
    font: inherit;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-y: auto;
    -webkit-user-select: text;
    user-select: text;
    scrollbar-width: thin;
    scrollbar-color: var(--field) transparent;
  }
  /* scrollbar-color 를 모르는 WebKit(macOS)용. 아는 웹뷰는 위의 값을 쓰고 이것은 무시한다 */
  .text::-webkit-scrollbar {
    width: 10px;
    height: 10px;
  }
  .text::-webkit-scrollbar-thumb {
    border: 2px solid transparent;
    border-radius: 6px;
    background: var(--field) padding-box;
  }
  .text::-webkit-scrollbar-track {
    background: transparent;
  }
  .caption + .text {
    margin-top: 0;
  }
  .pane > .text:first-child {
    margin-top: 8px;
  }
  @container (max-height: 64px) {
    .caption {
      display: none;
    }
    .pane > .text,
    .pane > .text:first-child {
      margin: 2px 4px 2px 8px;
    }
  }
  .translated {
    cursor: text;
  }
  .splitter {
    flex: none;
    cursor: row-resize;
  }
  .badge {
    position: absolute;
    right: 18px;
    bottom: 10px;
    padding: 2px 8px;
    border-radius: 999px;
    font-weight: 700;
    pointer-events: none;
  }
  .bottom {
    flex: none;
    container: bottom / inline-size;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 2px 0 6px;
  }
  .status {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .opacity-label {
    font-size: 12px;
  }
  input[type="range"] {
    width: 100px;
    accent-color: var(--accent);
  }
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: var(--field);
    color: var(--field-text);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition: background 0.12s;
  }
  /* 좁은 창에서는 덜 쓰는 것부터 뺀다(아이콘 → 투명도 → 읽기·다시 번역). 뺀 동작은 오른쪽 클릭 메뉴에도 있다 */
  @container bottom (max-width: 480px) {
    .btn svg {
      display: none;
    }
  }
  @container bottom (max-width: 380px) {
    .opacity-label,
    input[type="range"] {
      display: none;
    }
  }
  @container bottom (max-width: 250px) {
    .btn:not(.primary) {
      display: none;
    }
  }
  @container bottom (max-width: 150px) {
    .status {
      display: none;
    }
    .btn {
      flex: 1;
      justify-content: center;
      padding: 0 6px;
    }
  }
  .btn svg {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .btn:hover:not(:disabled) {
    background: var(--field-hover);
    color: var(--field-hover-text);
  }
  .btn.primary {
    background: var(--accent);
    color: var(--accent-text);
  }
  .btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
    color: var(--accent-hover-text);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .busy {
    display: inline-flex;
    gap: 4px;
    margin-left: 6px;
    vertical-align: middle;
  }
  .busy i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--field);
    animation: blink 0.9s infinite;
  }
  .busy i:nth-child(1) {
    --on: #ffcc40;
  }
  .busy i:nth-child(2) {
    --on: #e5484d;
    animation-delay: 0.3s;
  }
  .busy i:nth-child(3) {
    --on: #30a46c;
    animation-delay: 0.6s;
  }
  /* 움직임 줄이기를 켰으면 깜박이지 않고 세 점을 그대로 보인다(진행 중임은 상태 글로도 알린다) */
  @media (prefers-reduced-motion: reduce) {
    .busy i {
      animation: none;
      background: var(--on);
    }
    .btn {
      transition: none;
    }
  }
  @keyframes blink {
    0%,
    33% {
      background: var(--on);
    }
    34%,
    100% {
      background: var(--field);
    }
  }
  .edge {
    position: absolute;
    z-index: 5;
  }
  .North,
  .South {
    left: 8px;
    right: 8px;
    height: 6px;
    cursor: ns-resize;
  }
  .North {
    top: 0;
  }
  .South {
    bottom: 0;
  }
  .East,
  .West {
    top: 8px;
    bottom: 8px;
    width: 6px;
    cursor: ew-resize;
  }
  .East {
    right: 0;
  }
  .West {
    left: 0;
  }
  .NorthEast,
  .NorthWest,
  .SouthEast,
  .SouthWest {
    width: 8px;
    height: 8px;
  }
  .NorthWest {
    top: 0;
    left: 0;
    cursor: nwse-resize;
  }
  .SouthEast {
    bottom: 0;
    right: 0;
    cursor: nwse-resize;
  }
  .NorthEast {
    top: 0;
    right: 0;
    cursor: nesw-resize;
  }
  .SouthWest {
    bottom: 0;
    left: 0;
    cursor: nesw-resize;
  }
</style>
