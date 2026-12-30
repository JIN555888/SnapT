<!-- 색 고르기: 색 상자 + "#RRGGBB" 글 칸. 글 칸에 틀린 값을 적으면 설정은 바꾸지 않는다 -->
<script lang="ts">
  interface Props {
    value: string;
    /** 설정 값이 틀렸을 때 보일 색 */
    fallback: string;
  }

  let { value = $bindable(), fallback }: Props = $props();

  const HEX = /^#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$/;

  // 색 상자는 "#rrggbb" 만 받는다
  function sixDigits(text: string): string {
    const t = (text ?? "").trim();
    if (!HEX.test(t)) return fallback.toLowerCase();
    if (t.length === 4) return ("#" + t.slice(1).split("").map((c) => c + c).join("")).toLowerCase();
    return t.toLowerCase();
  }

  let text = $state("");
  let invalid = $state(false);
  // 바깥에서 값이 바뀌면(초기화 등) 글 칸도 따라간다
  $effect(() => {
    text = value;
    invalid = false;
  });

  function onText(t: string) {
    text = t;
    const trimmed = t.trim();
    invalid = !HEX.test(trimmed);
    if (!invalid) value = trimmed.toUpperCase();
  }
</script>

<div class="color">
  <input
    type="color"
    value={sixDigits(value)}
    oninput={(e) => (value = (e.currentTarget as HTMLInputElement).value.toUpperCase())}
  />
  <input
    class="hex"
    class:invalid
    type="text"
    spellcheck="false"
    maxlength="7"
    value={text}
    oninput={(e) => onText((e.currentTarget as HTMLInputElement).value)}
    onblur={() => {
      text = value;
      invalid = false;
    }}
  />
</div>

<style>
  .color {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  input[type="color"] {
    width: 46px;
    height: 28px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--field);
    cursor: pointer;
  }
  .hex {
    width: 90px;
    font-family: Consolas, "Cascadia Mono", Menlo, monospace;
    text-transform: uppercase;
  }
  .hex.invalid {
    border-color: var(--danger);
  }
</style>
