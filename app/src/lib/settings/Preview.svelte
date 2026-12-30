<!--
  오른쪽 미리보기: 실제 결과 창과 같은 모양(ResultCard)에 예시 글을 넣어, 고치고 있는 설정을 바로 보인다.
  결과 창이 미리보기 칸보다 크면 칸에 맞게 줄여 보인다.
-->
<script lang="ts">
  import ResultCard from "../ResultCard.svelte";
  import type { AppConfig, Language } from "../api";
  import { resultSize } from "../theme";

  interface Props {
    config: AppConfig;
    languages: Language[];
  }

  let { config, languages }: Props = $props();

  const original = "The quick brown fox jumps over the lazy dog.\nPress the hotkey and drag to select a region.";
  const translated = "날렵한 갈색 여우가 게으른 개를 뛰어넘습니다.\n단축키를 누르고 끌어서 영역을 선택하세요.";

  let areaWidth = $state(0);
  let areaHeight = $state(0);
  let size = $derived(resultSize(config));
  const margin = 16;
  let scale = $derived(
    areaWidth > 0 && areaHeight > 0
      ? Math.min(1, (areaWidth - margin * 2) / size.width, (areaHeight - margin * 2) / size.height)
      : 1,
  );
</script>

<div class="preview">
  <div class="title">
    미리보기 (불투명도·창 위치·자동 닫힘은 실제 창에만 적용){#if scale < 0.995}<span class="zoom">
        · {Math.round(scale * 100)}% 로 줄여 보임</span
      >{/if}
  </div>
  <div class="area" bind:clientWidth={areaWidth} bind:clientHeight={areaHeight}>
    <div class="frame" style:width="{size.width * scale}px" style:height="{size.height * scale}px">
      <!-- 예시 카드의 단추는 동작하지 않으므로 Tab·화면 읽기에서 뺀다 -->
      <div
        class="card"
        inert
        aria-hidden="true"
        style:width="{size.width}px"
        style:height="{size.height}px"
        style:transform="scale({scale})"
      >
        <ResultCard
          {config}
          {languages}
          preview={true}
          {original}
          {translated}
          status="영어(감지) → 한국어"
          engineName="Google 번역"
          source={config.SourceLang}
          target={config.TargetLang}
          opacity={100}
        />
      </div>
    </div>
  </div>
</div>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
  }
  .title {
    flex: none;
    padding: 8px 10px;
    color: var(--sub);
    font-size: 12px;
    line-height: 1.4;
  }
  .zoom {
    color: var(--accent);
  }
  .area {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 6px;
    background: #101012;
  }
  .frame {
    position: relative;
    flex: none;
  }
  .card {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: top left;
  }
</style>
