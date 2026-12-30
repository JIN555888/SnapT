<!--
  영역 고르기 화면. 모니터마다 하나씩 떠서 단축키를 누른 순간 찍은 화면을 배경으로 보이고,
  끌어서 고른 영역을 Rust 로 넘긴다(좌표는 그 모니터 그림 기준 물리 픽셀).
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { api } from "$lib/api";

  interface OverlayStart {
    index: number;
    token: number;
    width: number;
    height: number;
    color: string;
    lineWidth: number;
    dim: number;
  }

  const HINT = "끌어서 번역할 영역을 고르세요   ·   Esc 또는 오른쪽 클릭: 취소";

  let start = $state<OverlayStart | null>(null);
  let src = $state("");
  let ready = $state(false);
  let dragging = $state(false);
  let mac = $state(false);
  // 고른 영역(CSS 픽셀)
  let x0 = 0;
  let y0 = 0;
  let sel = $state({ x: 0, y: 0, w: 0, h: 0 });
  let viewWidth = $state(1);
  let viewHeight = $state(1);

  // CSS 픽셀 → 그림(물리) 픽셀 배율(가로·세로 따로)
  let ratio = $derived(start ? start.width / viewWidth : 1);
  let ratioY = $derived(start ? start.height / viewHeight : 1);
  let dimAlpha = $derived(start ? Math.min(90, Math.max(0, start.dim)) / 100 : 0.43);
  let lineWidth = $derived(start ? Math.min(10, Math.max(1, start.lineWidth)) / ratio : 2);
  /** 고른 영역을 그림(물리) 픽셀로: 양 끝점을 각각 바꾼 뒤 차로 폭·높이를 구한다(따로 반올림하면 끝이 1픽셀 어긋난다) */
  function toImageRect() {
    const w = start?.width ?? 0;
    const h = start?.height ?? 0;
    const left = Math.max(0, Math.min(w, Math.round(sel.x * ratio)));
    const top = Math.max(0, Math.min(h, Math.round(sel.y * ratioY)));
    const right = Math.max(0, Math.min(w, Math.round((sel.x + sel.w) * ratio)));
    const bottom = Math.max(0, Math.min(h, Math.round((sel.y + sel.h) * ratioY)));
    return { x: left, y: top, width: right - left, height: bottom - top };
  }
  // 크기 안내도 실제로 잘라 낼 크기와 같은 계산으로
  let sizeText = $derived.by(() => {
    const r = toImageRect();
    return `${r.width} × ${r.height}`;
  });

  onMount(() => {
    const win = getCurrentWebviewWindow();
    api.appInfo().then(
      (info) => (mac = info.os === "macos"),
      () => {},
    );
    const begin = (s: OverlayStart) => {
      if (start && start.token === s.token) return;
      start = s;
      ready = false;
      dragging = false;
      sel = { x: 0, y: 0, w: 0, h: 0 };
      // 같은 주소면 지난 그림을 다시 쓰므로 선택 화면 번호를 붙인다
      src = `${convertFileSrc(String(s.index), "snapshot")}?t=${s.token}`;
    };
    const startListener = win.listen<OverlayStart>("overlay-start", (e) => begin(e.payload));
    // 창이 막 만들어져 시작 이벤트를 놓쳤을 수 있으므로, 리스너를 단 뒤 진행 중인 선택을 받아 온다
    startListener.then(() => api.overlayCurrent()).then((s) => {
      if (s) begin(s);
    });
    const unlisteners = [
      startListener,
      win.listen("overlay-end", () => {
        start = null;
        src = "";
        dragging = false;
      }),
    ];
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && start) api.overlayCancel(start.token);
    };
    window.addEventListener("keydown", onKey);
    return () => {
      unlisteners.forEach((p) => p.then((f) => f()));
      window.removeEventListener("keydown", onKey);
    };
  });

  function loaded() {
    if (!start) return;
    ready = true;
    api.overlayReady(start.token);
  }

  function down(e: PointerEvent) {
    // Mac 에서는 Ctrl+클릭이 오른쪽 클릭이다
    if (e.button === 2 || (mac && e.button === 0 && e.ctrlKey)) {
      if (start) api.overlayCancel(start.token);
      return;
    }
    if (e.button !== 0 || !start) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    dragging = true;
    x0 = e.clientX;
    y0 = e.clientY;
    sel = { x: x0, y: y0, w: 0, h: 0 };
  }

  function move(e: PointerEvent) {
    if (!dragging) return;
    const x = Math.max(0, Math.min(e.clientX, viewWidth));
    const y = Math.max(0, Math.min(e.clientY, viewHeight));
    sel = { x: Math.min(x0, x), y: Math.min(y0, y), w: Math.abs(x - x0), h: Math.abs(y - y0) };
  }

  function up(e: PointerEvent) {
    if (!dragging || e.button !== 0 || !start) return;
    // 마지막 pointermove 가 아니라 버튼을 놓은 자리로 정한다
    move(e);
    dragging = false;
    const r = toImageRect();
    api.overlayPick(start.token, r.x, r.y, r.width, r.height);
  }
</script>

<svelte:window bind:innerWidth={viewWidth} bind:innerHeight={viewHeight} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="overlay"
  class:ready
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  oncontextmenu={(e) => e.preventDefault()}
>
  {#if src}
    <img {src} alt="" draggable="false" onload={loaded} />
  {/if}
  {#if sel.w > 0 && sel.h > 0}
    <div
      class="selection"
      style:left="{sel.x}px"
      style:top="{sel.y}px"
      style:width="{sel.w}px"
      style:height="{sel.h}px"
      style:box-shadow="0 0 0 {lineWidth}px {start?.color ?? '#00AEFF'}, 0 0 0 100000px rgba(0,0,0,{dimAlpha})"
    ></div>
    {#if dragging}
      <div
        class="pill size"
        style:left="{Math.max(4, Math.min(sel.x + sel.w, viewWidth - 4))}px"
        style:top="{sel.y + sel.h + lineWidth + 36 > viewHeight ? Math.max(4, sel.y + sel.h - lineWidth - 36) : sel.y + sel.h + lineWidth + 6}px"
      >
        {sizeText}
      </div>
    {/if}
  {:else}
    <div class="shade" style:background="rgba(0,0,0,{dimAlpha})"></div>
    {#if !dragging && ready}
      <div class="pill hint" class:mac>{HINT}</div>
    {/if}
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    margin: 0;
    overflow: hidden;
    background: #000;
    -webkit-user-select: none;
    user-select: none;
  }
  .overlay {
    position: fixed;
    inset: 0;
    cursor: crosshair;
    overflow: hidden;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
    pointer-events: none;
  }
  .shade {
    position: absolute;
    inset: 0;
  }
  .selection {
    position: absolute;
    pointer-events: none;
  }
  .pill {
    position: absolute;
    padding: 6px 12px;
    border-radius: 999px;
    background: rgba(28, 30, 36, 0.88);
    color: #fff;
    font: 14px "Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans KR", sans-serif;
    white-space: pre;
    pointer-events: none;
  }
  .hint {
    top: 24px;
    left: 50%;
    transform: translateX(-50%);
  }
  /* 메뉴 막대(노치가 있는 화면은 더 높다)에 가리지 않게 */
  .hint.mac {
    top: 56px;
  }
  .size {
    transform: translateX(-100%);
  }
</style>
