<!-- 설정 한 줄: 왼쪽 항목 이름 + 오른쪽 입력. 이름이 비면 위 줄에 이어지는 입력 -->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label?: string;
    /** 입력이 여러 줄로 높을 때 이름을 위에 붙인다 */
    top?: boolean;
    children: Snippet;
  }

  let { label = "", top = false, children }: Props = $props();
  // 화면 읽기 프로그램이 입력마다 이 줄의 이름을 읽게, 입력들을 이름 붙은 묶음으로 둔다
  const id = $props.id();

  /**
   * 이 줄 안의 입력·선택 상자마다 줄 이름을 이름으로 붙인다(양식 목록에서도 입력별로 구별되게).
   * 입력에 자기 이름(aria-label)이 있으면 "줄 이름 + 자기 이름"으로 읽힌다. 글자가 붙은 체크 상자(label 안)는 그대로 둔다.
   * 조건에 따라 나중에 생기는 입력도 붙인다
   */
  function nameInputs(node: HTMLElement, labelId: string | undefined) {
    let n = 0;
    const apply = () => {
      if (!labelId) return;
      for (const el of node.querySelectorAll<HTMLElement>("input, select, textarea")) {
        if (el.hasAttribute("aria-labelledby") || el.closest("label")) continue;
        if (el.hasAttribute("aria-label")) {
          if (!el.id) el.id = `${labelId}-in${n++}`;
          el.setAttribute("aria-labelledby", `${labelId} ${el.id}`);
        } else {
          el.setAttribute("aria-labelledby", labelId);
        }
      }
    };
    apply();
    const observer = new MutationObserver(apply);
    observer.observe(node, { childList: true, subtree: true });
    return { destroy: () => observer.disconnect() };
  }
</script>

<div class="row" class:top>
  <div class="label" id="{id}-label">{label}</div>
  <div class="control" role="group" aria-labelledby={label ? `${id}-label` : undefined} use:nameInputs={label ? `${id}-label` : undefined}>
    {@render children()}
  </div>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 34px;
    margin: 2px 0;
  }
  .row.top {
    align-items: flex-start;
  }
  .top .label {
    padding-top: 7px;
  }
  .label {
    flex: none;
    width: var(--label-w);
    color: var(--sub);
    line-height: 1.3;
  }
  .control {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
</style>
