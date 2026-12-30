<!-- 창 안 확인 상자(window.confirm 대신). Enter = 확인, Esc = 취소 -->
<script lang="ts">
  import { onMount } from "svelte";
  import { modal } from "./modal";

  interface Props {
    message: string;
    okText?: string;
    cancelText?: string;
    onOk: () => void;
    onCancel: () => void;
  }

  let { message, okText = "확인", cancelText = "취소", onOk, onCancel }: Props = $props();

  let ok: HTMLButtonElement | undefined = $state();
  // 떠 있는 동안 뒤쪽 화면은 포커스·클릭을 받지 않는다(modal)
  onMount(() => ok?.focus());
</script>

<div class="backdrop" role="presentation" use:modal>
  <div
    class="dialog"
    role="alertdialog"
    aria-modal="true"
    aria-label="SnapTranslate"
    tabindex="-1"
    onkeydown={(e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onCancel();
      }
    }}
  >
    <div class="title">SnapTranslate</div>
    <div class="message">{message}</div>
    <div class="buttons">
      <button class="btn primary" bind:this={ok} onclick={onOk}>{okText}</button>
      {#if cancelText}<button class="btn" onclick={onCancel}>{cancelText}</button>{/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.55);
  }
  .dialog {
    width: min(440px, calc(100vw - 48px));
    padding: 18px 20px 16px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--card);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5);
    outline: none;
  }
  .title {
    margin-bottom: 10px;
    color: var(--sub);
    font-size: 12px;
    font-weight: 700;
  }
  .message {
    color: var(--text);
    line-height: 1.6;
    white-space: pre-line;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
