<!--
  화면 오른쪽 아래에 뜨는 알림(트레이 풍선 알림 대신). 누를 수 있는 알림이면 누르면 할 일을 Rust 가 한다.
  포커스를 가져오지 않는 창이라 마우스로만 다룬다.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { api, type NoticeShow } from "$lib/api";

  let notice = $state<NoticeShow | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let hovering = false;
  // 마우스를 누른 때의 알림 번호(누르는 사이 다른 알림으로 바뀌었으면 놓아도 아무것도 하지 않는다)
  let pressedId: number | null = null;

  function show(n: NoticeShow) {
    // 이벤트와 조회가 엇갈려 와도 가장 최근 알림만 보인다
    if (notice && n.id < notice.id) return;
    notice = n;
    arm();
  }

  // 마우스가 알림 위에 있는 동안은 닫지 않는다
  function arm() {
    clearTimeout(timer);
    if (notice && notice.timeout > 0) {
      const id = notice.id;
      timer = setTimeout(() => {
        if (!hovering) api.noticeDismiss(id);
      }, notice.timeout);
    }
  }

  onMount(() => {
    const off = getCurrentWebviewWindow().listen<NoticeShow>("notice-show", (e) => show(e.payload));
    // 리스너를 단 뒤 지금 떠 있는 알림을 받아 온다(창이 준비되기 전에 보낸 알림을 놓치지 않게)
    off
      .then(() => api.noticeReady())
      .then((n) => {
        if (n) show(n);
      });
    return () => {
      clearTimeout(timer);
      off.then((f) => f());
    };
  });

  const icons: Record<string, string> = { info: "i", warning: "!", error: "×", update: "↑" };
</script>

{#if notice}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="notice {notice.kind}"
    class:clickable={notice.clickable}
    onpointerdown={() => (pressedId = notice?.id ?? null)}
    onclick={() => {
      if (!notice || pressedId !== notice.id) return;
      if (notice.clickable) api.noticeClick(notice.id);
      else api.noticeDismiss(notice.id);
    }}
    onmouseenter={() => (hovering = true)}
    onmouseleave={() => {
      hovering = false;
      arm();
    }}
  >
    <div class="icon">{icons[notice.kind] ?? "i"}</div>
    <div class="body">
      <div class="title">SnapTranslate</div>
      <div class="text">{notice.text}</div>
    </div>
    <button
      class="close"
      title="닫기"
      onclick={(e) => {
        e.stopPropagation();
        if (notice && pressedId === notice.id) api.noticeDismiss(notice.id);
      }}>×</button
    >
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    margin: 0;
    background: transparent;
    overflow: hidden;
    font-family: "Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans KR", sans-serif;
    -webkit-user-select: none;
    user-select: none;
  }
  .notice {
    position: fixed;
    inset: 4px;
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 12px 10px 12px 14px;
    border-radius: 10px;
    background: #1d1f24;
    border: 1px solid #2a2d34;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
    color: #eceef2;
    box-sizing: border-box;
    animation: rise 0.18s ease-out;
  }
  .clickable {
    cursor: pointer;
  }
  .clickable:hover {
    border-color: #4f8cff;
  }
  .icon {
    flex: none;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 700;
    font-size: 14px;
    background: #4f8cff;
    color: #fff;
  }
  .warning .icon {
    background: #e0a800;
  }
  .error .icon {
    background: #e5484d;
  }
  .update .icon {
    background: #30a46c;
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  .title {
    font-size: 12px;
    font-weight: 700;
    color: #969ba8;
    margin-bottom: 3px;
  }
  .text {
    font-size: 13px;
    line-height: 1.4;
    white-space: pre-line;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
  }
  .close {
    flex: none;
    border: 0;
    background: transparent;
    color: #969ba8;
    font-size: 18px;
    line-height: 1;
    cursor: pointer;
    padding: 0 4px;
  }
  .close:hover {
    color: #fff;
  }
  /* 운영체제에서 움직임 줄이기를 켰으면 떠오르는 효과를 쓰지 않는다 */
  @media (prefers-reduced-motion: reduce) {
    .notice {
      animation: none;
    }
  }
  @keyframes rise {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
