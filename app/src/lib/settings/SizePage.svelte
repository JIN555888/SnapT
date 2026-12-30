<!-- 크기: 결과 창의 불투명도와 가로·세로 크기 -->
<script lang="ts">
  import { MIN_PANE_HEIGHT, MIN_WIDTH, type AppConfig } from "../api";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Hint from "./Hint.svelte";
  import Separator from "./Separator.svelte";
  import Slider from "./Slider.svelte";

  interface Props {
    config: AppConfig;
    visible: boolean;
  }

  let { config = $bindable(), visible }: Props = $props();
</script>

<Page title="크기" description="결과 창의 불투명도와 가로·세로 크기" {visible}>
  <Row label="불투명도"><Slider bind:value={config.Opacity} min={30} max={100} step={1} unit="%" /></Row>
  <Hint text="불투명도는 미리보기에 반영되지 않습니다(실제 결과 창에만 적용)" />
  <Separator />
  <!-- 크기는 10 단위로 움직인다 -->
  <Row label="결과 창 가로"><Slider bind:value={config.WindowWidth} min={MIN_WIDTH} max={2000} step={10} unit="px" /></Row>
  <Row label="원문 칸 세로">
    <Slider bind:value={config.OriginalHeight} min={MIN_PANE_HEIGHT} max={1000} step={10} unit="px" />
  </Row>
  <Row label="번역 칸 세로">
    <Slider bind:value={config.TranslatedHeight} min={MIN_PANE_HEIGHT} max={1200} step={10} unit="px" />
  </Row>
  <Hint text="결과 창 가장자리·가운데 막대를 끌어도 바뀝니다" />
</Page>
