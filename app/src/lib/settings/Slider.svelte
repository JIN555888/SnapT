<!-- 값 막대(1.x ValueSlider): 막대로 끌거나 옆 칸에 숫자를 적는다. 범위를 벗어난 숫자는 범위 안으로 맞춘다 -->
<script lang="ts">
  import { clamp } from "./defaults";

  interface Props {
    value: number;
    min: number;
    max: number;
    step: number;
    /** 값 뒤에 붙일 단위(예: px, pt, %) */
    unit: string;
  }

  let { value = $bindable(), min, max, step, unit }: Props = $props();

  // 숫자 칸에 적은 값을 단위(step)에 맞춰 범위 안으로
  function commit(text: string) {
    const n = Number(text);
    if (!Number.isFinite(n) || text.trim() === "") return;
    const decimals = step < 1 ? 1 : 0;
    value = Number(clamp(n, min, max).toFixed(decimals));
  }
</script>

<div class="slider">
  <input
    type="range"
    aria-label="막대로 조절"
    {min}
    {max}
    {step}
    {value}
    oninput={(e) => (value = Number((e.currentTarget as HTMLInputElement).value))}
  />
  <input
    class="num"
    type="number"
    aria-label="숫자로 입력"
    {min}
    {max}
    {step}
    {value}
    onchange={(e) => {
      const el = e.currentTarget as HTMLInputElement;
      commit(el.value);
      el.value = String(value);
    }}
  />
  <span class="unit">{unit}</span>
</div>

<style>
  .slider {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    max-width: 320px;
  }
  input[type="range"] {
    flex: 1;
    min-width: 80px;
    accent-color: var(--accent);
  }
  .num {
    width: 64px;
    text-align: right;
  }
  .unit {
    width: 20px;
    color: var(--sub);
    font-size: 12px;
  }
</style>
