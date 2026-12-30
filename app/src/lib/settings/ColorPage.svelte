<!-- 색: 결과 창 각 부분의 색, 번역기 이름·손잡이·영역 선택 선 -->
<script lang="ts">
  import type { AppConfig } from "../api";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Hint from "./Hint.svelte";
  import Separator from "./Separator.svelte";
  import Slider from "./Slider.svelte";
  import ColorField from "./ColorField.svelte";

  interface Props {
    config: AppConfig;
    visible: boolean;
    /** 크기·글자·색·표시 항목을 처음 값으로 */
    onResetAppearance: () => void;
  }

  let { config = $bindable(), visible, onResetAppearance }: Props = $props();
</script>

<Page title="색" description="결과 창 각 부분의 색" {visible}>
  <Row label="창 배경"><ColorField bind:value={config.BackgroundColor} fallback="#1E1F24" /></Row>
  <Row label="원문·번역 칸 배경"><ColorField bind:value={config.CardColor} fallback="#2A2C33" /></Row>
  <Row label="강조(칸 제목·복사 버튼)"><ColorField bind:value={config.AccentColor} fallback="#4F8CFF" /></Row>
  <Row label="보조 글자(제목·상태)"><ColorField bind:value={config.LabelColor} fallback="#969BA8" /></Row>
  <Row label="언어 목록·버튼 배경"><ColorField bind:value={config.FieldColor} fallback="#363942" /></Row>
  <Separator />
  <Row label="번역기 이름 표시"><ColorField bind:value={config.EngineBadgeColor} fallback="#4F8CFF" /></Row>
  <Row label="번역기 이름 글자 크기">
    <Slider bind:value={config.EngineBadgeFontSize} min={6} max={20} step={0.5} unit="pt" />
  </Row>
  <Separator />
  <Row label="창 이동 손잡이"><ColorField bind:value={config.DragHandleColor} fallback="#FFCC40" /></Row>
  <Row label="창 이동 손잡이 크기"><Slider bind:value={config.DragHandleSize} min={8} max={40} step={1} unit="px" /></Row>
  <Hint text="손잡이는 제목 줄을 숨겼을 때 보입니다" />
  <Separator />
  <Row label="영역 고를 때 선"><ColorField bind:value={config.SelectionColor} fallback="#00AEFF" /></Row>
  <Row label="영역 고를 때 선 두께">
    <Slider bind:value={config.SelectionLineWidth} min={1} max={10} step={1} unit="px" />
  </Row>
  <Row label="영역 고를 때 화면 어둡게"><Slider bind:value={config.SelectionDim} min={0} max={90} step={1} unit="%" /></Row>
  <Hint text="0 % 면 화면을 어둡게 하지 않습니다" />
  <Separator />
  <Row label="크기·글자·색·표시 항목"><button class="btn" onclick={onResetAppearance}>기본 모양으로</button></Row>
</Page>
