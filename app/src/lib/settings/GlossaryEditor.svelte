<!--
  용어집 편집 표(1.x GlossaryEditor). 맨 위 칸 제목(원문 | 번역), 그 아래 입력 줄, 그 아래 낱말 목록.
  낱말은 한 번에 하나씩 추가하고, 줄 끝의 ✕ 로 지운다. 설정에는 "원문=번역" 줄로 적는다.
-->
<script lang="ts">
  import { foldKey, parseGlossary } from "./defaults";

  interface Props {
    lines: string[];
  }

  let { lines = $bindable() }: Props = $props();

  let terms = $derived(parseGlossary(lines));
  let source = $state("");
  let target = $state("");
  let selected = $state(-1);
  let error = $state("");
  let sourceBox: HTMLInputElement | undefined = $state();
  let targetBox: HTMLInputElement | undefined = $state();
  let list: HTMLDivElement | undefined = $state();

  /** 입력 줄의 낱말을 목록에 넣는다. 같은 원문이 이미 있으면 번역만 바꾼다 */
  function add() {
    const s = source.trim();
    const t = target.trim();
    if (!s) return sourceBox?.focus();
    if (!t) return targetBox?.focus();
    // 저장 형식이 "원문=번역" 이라 원문에는 등호를 쓸 수 없다
    if (s.includes("=")) {
      error = "원문에는 = 를 쓸 수 없습니다";
      sourceBox?.focus();
      return;
    }
    const next = terms.map((x) => `${x.source}=${x.target}`);
    const key = foldKey(s);
    const at = terms.findIndex((x) => foldKey(x.source) === key);
    let index: number;
    if (at >= 0) {
      next[at] = `${s}=${t}`;
      index = at;
    } else {
      next.push(`${s}=${t}`);
      index = next.length - 1;
    }
    lines = next;
    selected = -1;
    source = "";
    target = "";
    error = "";
    sourceBox?.focus(); // 이어서 다음 낱말을 바로 적을 수 있게
    // 추가·수정한 줄이 보이게 내린다
    requestAnimationFrame(() => list?.children[index]?.scrollIntoView({ block: "nearest" }));
  }

  function removeAt(index: number) {
    if (index < 0 || index >= terms.length) return;
    lines = terms.filter((_, i) => i !== index).map((x) => `${x.source}=${x.target}`);
    selected = -1;
    source = "";
    target = "";
    error = "";
  }

  /** 목록에서 고른 낱말을 입력 줄에 불러온다(고친 뒤 추가를 누르면 바뀐다) */
  function select(index: number) {
    selected = index;
    source = terms[index].source;
    target = terms[index].target;
    error = "";
  }

  function onEnter(e: KeyboardEvent) {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    add();
  }
</script>

<div class="glossary">
  <div class="grid head">
    <div>원문</div>
    <div>번역</div>
    <div></div>
  </div>
  <div class="grid input">
    <input bind:this={sourceBox} bind:value={source} placeholder="예: Mana Potion" onkeydown={onEnter} />
    <input bind:this={targetBox} bind:value={target} placeholder="예: 마나 물약" onkeydown={onEnter} />
    <button class="btn primary" onclick={add}>추가</button>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="list"
    role="listbox"
    tabindex="0"
    bind:this={list}
    onkeydown={(e) => {
      if (e.key === "Delete") removeAt(selected);
      else if (e.key === "ArrowDown" && selected < terms.length - 1) select(selected + 1);
      else if (e.key === "ArrowUp" && selected > 0) select(selected - 1);
    }}
  >
    {#each terms as term, i (term.source)}
      <div
        class="grid item"
        class:alt={i % 2 === 1}
        class:selected={i === selected}
        role="option"
        aria-selected={i === selected}
        tabindex="-1"
        onclick={() => select(i)}
        onkeydown={() => {}}
      >
        <span class="cell" title={term.source}>{term.source}</span>
        <span class="cell" title={term.target}>{term.target}</span>
        <button
          class="remove"
          title="지우기"
          onclick={(e) => {
            e.stopPropagation();
            removeAt(i);
          }}>✕</button
        >
      </div>
    {/each}
  </div>
  <div class="footer" class:error={!!error}>
    {error || (terms.length === 0 ? "아직 낱말이 없습니다" : `낱말 ${terms.length}개`)}
  </div>
</div>

<style>
  .glossary {
    display: flex;
    flex-direction: column;
    width: 100%;
    max-width: 520px;
    height: 320px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--field);
    overflow: hidden;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr 64px;
    align-items: center;
  }
  .grid > :global(*) {
    min-width: 0;
  }
  .head {
    flex: none;
    height: 30px;
    background: #22242a;
    color: var(--sub);
    font-weight: 700;
    border-bottom: 1px solid var(--line);
  }
  .head > div {
    padding-left: 10px;
  }
  .head > div + div,
  .item > .cell + .cell,
  .item > .remove {
    border-left: 1px solid var(--line);
  }
  .input {
    flex: none;
    gap: 6px;
    padding: 6px;
    border-bottom: 1px solid var(--line);
  }
  .input input {
    width: 100%;
    box-sizing: border-box;
    background: var(--card);
  }
  .input .btn {
    padding: 0;
    height: 30px;
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    outline: none;
  }
  .item {
    height: 28px;
    border-bottom: 1px solid var(--line);
    cursor: pointer;
    position: relative;
  }
  .item.alt {
    background: #30333b;
  }
  .item.selected {
    background: #3e4862;
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .cell {
    height: 100%;
    line-height: 28px;
    padding: 0 10px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text);
  }
  .remove {
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--sub);
    font-size: 12px;
    cursor: pointer;
  }
  .remove:hover {
    color: var(--danger);
  }
  .footer {
    flex: none;
    height: 28px;
    line-height: 28px;
    padding-left: 8px;
    background: #22242a;
    color: var(--sub);
    font-size: 12px;
    border-top: 1px solid var(--line);
  }
  .footer.error {
    color: var(--danger);
  }
</style>
