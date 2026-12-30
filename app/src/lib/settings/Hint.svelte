<!-- 입력 아래의 작은 안내 글 -->
<script lang="ts">
  interface Props {
    text: string;
    /** 항목 이름 칸 없이 처음부터 쓴다 */
    wide?: boolean;
  }

  let { text, wide = false }: Props = $props();
</script>

<div class="hint" class:wide>{text}</div>

<style>
  .hint {
    margin: 0 0 4px calc(var(--label-w) + 14px);
    color: var(--sub);
    font-size: 12px;
    line-height: 1.45;
    white-space: pre-wrap;
  }
  .wide {
    margin-left: 0;
  }
</style>
