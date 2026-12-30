<!-- 언어 목록. 설정에 목록에 없는 코드가 있으면 그 코드도 항목으로 보인다(1.x Theme.SelectLang) -->
<script lang="ts">
  import type { Language } from "../api";

  interface Props {
    value: string;
    languages: Language[];
    /** 맨 위에 "자동 감지" */
    withAuto?: boolean;
  }

  let { value = $bindable(), languages, withAuto = false }: Props = $props();

  let unknown = $derived(
    value && !(withAuto && value === "auto") && !languages.some((l) => l.code === value) ? value : null,
  );
</script>

<select bind:value>
  {#if withAuto}<option value="auto">자동 감지</option>{/if}
  {#each languages as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
  {#if unknown}<option value={unknown}>{unknown}</option>{/if}
</select>

<style>
  select {
    width: 220px;
  }
</style>
