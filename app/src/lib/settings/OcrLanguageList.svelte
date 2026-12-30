<!--
  글자 인식 "읽을 언어" 목록. 체크한 언어가 우선순위 순서로 위에, 나머지는 기본 순서로 아래에 보인다.
  설정(OcrLanguages)에는 체크한 언어만 순서대로 적는다.
-->
<script lang="ts">
  import type { Language } from "../api";

  interface Props {
    value: string[];
    languages: Language[];
  }

  let { value = $bindable(), languages }: Props = $props();

  let checked = $derived(value.filter((code) => languages.some((l) => l.code === code)));
  let items = $derived([
    ...checked.map((code) => ({ code, name: languages.find((l) => l.code === code)?.name ?? code, on: true })),
    ...languages.filter((l) => !checked.includes(l.code)).map((l) => ({ code: l.code, name: l.name, on: false })),
  ]);
  let selected = $state<string | null>(null);
  let selectedIndex = $derived(selected ? checked.indexOf(selected) : -1);

  function toggle(code: string) {
    selected = code;
    value = checked.includes(code) ? checked.filter((c) => c !== code) : [...checked, code];
  }

  /** 고른 언어를 위(-1)·아래(+1)로 옮긴다. 순서는 체크한 언어끼리만 의미가 있다 */
  function move(step: number) {
    const from = selectedIndex;
    const to = from + step;
    if (from < 0 || to < 0 || to >= checked.length) return;
    const next = [...checked];
    [next[from], next[to]] = [next[to], next[from]];
    value = next;
  }
</script>

<div class="wrap">
  <div class="list" role="listbox" aria-label="읽을 언어">
    {#each items as item (item.code)}
      <div
        class="item"
        class:selected={item.code === selected}
        role="option"
        aria-selected={item.code === selected}
        tabindex="-1"
        onclick={() => (selected = item.code)}
        onkeydown={(e) => {
          if (e.key === " ") {
            e.preventDefault();
            toggle(item.code);
          }
        }}
      >
        <input
          type="checkbox"
          checked={item.on}
          onclick={(e) => e.stopPropagation()}
          onchange={() => toggle(item.code)}
        />
        <span>{item.name}</span>
        {#if item.on}<span class="rank">{checked.indexOf(item.code) + 1}</span>{/if}
      </div>
    {/each}
  </div>
  <div class="buttons">
    <button class="btn" disabled={selectedIndex <= 0} onclick={() => move(-1)}>▲ 위로</button>
    <button class="btn" disabled={selectedIndex < 0 || selectedIndex >= checked.length - 1} onclick={() => move(1)}
      >▼ 아래로</button
    >
  </div>
</div>

<style>
  .wrap {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .list {
    width: 220px;
    height: 250px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--field);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 8px;
    color: var(--text);
    cursor: pointer;
  }
  .item:hover {
    background: #3d414b;
  }
  .item.selected {
    background: #3e4862;
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .item input {
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  .rank {
    margin-left: auto;
    color: var(--accent);
    font-size: 11px;
    font-weight: 700;
  }
  .buttons {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .buttons .btn {
    width: 90px;
  }
</style>
