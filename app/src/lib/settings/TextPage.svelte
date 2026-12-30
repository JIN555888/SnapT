<!-- 글자: 원문·번역 글꼴과 글자 크기·색 -->
<script lang="ts">
  import type { AppConfig } from "../api";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Separator from "./Separator.svelte";
  import Slider from "./Slider.svelte";
  import ColorField from "./ColorField.svelte";

  interface Props {
    config: AppConfig;
    /** windows, macos, linux */
    os: string;
    visible: boolean;
  }

  let { config = $bindable(), os, visible }: Props = $props();

  // 웹 화면에서는 설치된 글꼴 목록을 읽을 수 없으므로 자주 쓰는 글꼴을 보기로 준다(다른 이름도 적을 수 있다)
  const windowsFonts = [
    "맑은 고딕",
    "Malgun Gothic",
    "나눔고딕",
    "나눔바른고딕",
    "나눔스퀘어",
    "굴림",
    "돋움",
    "바탕",
    "궁서",
    "Pretendard",
    "Noto Sans KR",
    "Noto Serif KR",
    "Apple SD Gothic Neo",
    "Segoe UI",
    "Arial",
    "Verdana",
    "Tahoma",
    "Consolas",
    "Meiryo",
    "Yu Gothic",
    "Microsoft YaHei",
  ];
  const macFonts = [
    "Apple SD Gothic Neo",
    "AppleMyungjo",
    "나눔고딕",
    "Pretendard",
    "Noto Sans KR",
    "Noto Serif KR",
    "SF Pro",
    "Helvetica Neue",
    "Arial",
    "Verdana",
    "Menlo",
    "Hiragino Sans",
    "PingFang SC",
  ];
  const linuxFonts = [
    "Noto Sans CJK KR",
    "Noto Serif CJK KR",
    "나눔고딕",
    "나눔바른고딕",
    "나눔스퀘어",
    "Pretendard",
    "Noto Sans KR",
    "Noto Serif KR",
    "DejaVu Sans",
    "Liberation Sans",
  ];
  let fonts = $derived(os === "windows" ? windowsFonts : os === "macos" ? macFonts : linuxFonts);
</script>

<Page title="글자" description="원문·번역 글꼴과 글자 크기·색" {visible}>
  <Row label="글꼴">
    <input
      class="font"
      type="text"
      list="settings-fonts"
      spellcheck="false"
      value={config.FontName}
      oninput={(e) => {
        const name = (e.currentTarget as HTMLInputElement).value;
        if (name.trim()) config.FontName = name.trim();
      }}
      onblur={(e) => ((e.currentTarget as HTMLInputElement).value = config.FontName)}
    />
    <datalist id="settings-fonts">
      {#each fonts as f (f)}<option value={f}></option>{/each}
    </datalist>
  </Row>
  <Separator />
  <Row label="원문 크기"><Slider bind:value={config.OriginalFontSize} min={6} max={40} step={0.5} unit="pt" /></Row>
  <Row label="원문 색"><ColorField bind:value={config.OriginalColor} fallback="#969BA8" /></Row>
  <Separator />
  <Row label="번역 크기"><Slider bind:value={config.TranslatedFontSize} min={6} max={40} step={0.5} unit="pt" /></Row>
  <Row label="번역 색"><ColorField bind:value={config.TranslatedColor} fallback="#ECEEF2" /></Row>
</Page>

<style>
  .font {
    width: 220px;
  }
</style>
