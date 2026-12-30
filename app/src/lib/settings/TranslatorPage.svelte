<!-- 번역기: 번역에 쓸 서비스와 우선순위, Gemini API 키 -->
<script lang="ts">
  import { api, type AppConfig } from "../api";
  import type { SettingsEnv } from "./env";
  import { GEMINI, GOOGLE, MYMEMORY } from "./defaults";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Hint from "./Hint.svelte";
  import Separator from "./Separator.svelte";

  interface Props {
    config: AppConfig;
    env: SettingsEnv;
    visible: boolean;
  }

  let { config = $bindable(), env, visible }: Props = $props();

  const engines = [
    { code: GOOGLE, name: "Google 번역" },
    { code: MYMEMORY, name: "MyMemory" },
    { code: GEMINI, name: "Gemini (AI, API 키 필요)" },
  ];

  let showKey = $state(false);
  let keyUrl = $derived(env.translate?.geminiKeyUrl ?? "https://aistudio.google.com/apikey");
  let defaultModel = $derived(env.translate?.defaultGeminiModel ?? "");
</script>

<Page title="번역기" description="번역에 쓸 서비스와 우선순위" {visible}>
  {#each [0, 1, 2] as slot (slot)}
    <Row label="{slot + 1}순위">
      <select bind:value={config.TranslateOrder[slot]} style="width: 220px">
        {#each engines as e (e.code)}<option value={e.code}>{e.name}</option>{/each}
        <!-- 1순위는 반드시 고른다 -->
        {#if slot > 0}<option value="">사용 안 함</option>{/if}
      </select>
    </Row>
  {/each}
  <Hint text="1순위부터 쓰고, 실패하면 다음 순위로 넘어갑니다" />
  <Hint text={'한 번역기만 쓰려면 2·3순위를 "사용 안 함"으로 두세요'} />
  <Hint text="같은 번역기를 두 번 고르면 뒤의 것은 무시됩니다" />
  <Separator />
  <Hint wide text="Google 번역: 키 없이 사용. 많이 쓰면 잠시 막힐 수 있음" />
  <Hint wide text="MyMemory: 키 없이 사용. 하루 약 5,000자까지" />
  <Hint wide text="Gemini: AI 번역. 문맥·게임 용어에 강함. 무료 API 키 필요" />
  <Hint wide text="Gemini 응답: 보통 1~3초, 붐비면 최대 30초" />
  <Hint wide text="인식한 글자는 번역한 서비스로 전송됩니다" />
  <Separator />

  <Row label="Gemini API 키">
    <!-- 화면을 공유하거나 찍을 때 키가 보이지 않게 가린다 -->
    <input
      class="key"
      type={showKey ? "text" : "password"}
      spellcheck="false"
      autocomplete="off"
      bind:value={config.GeminiApiKey}
    />
    <button class="btn" onclick={() => (showKey = !showKey)}>{showKey ? "숨기기" : "보기"}</button>
  </Row>
  <Row><button class="btn" onclick={() => api.openUrl(keyUrl)}>키 발급 페이지 열기</button></Row>
  <Hint text="1. 단추를 눌러 Google 계정으로 로그인" />
  <Hint text={'2. "Create API key" (API 키 만들기)를 누름'} />
  <Hint text="3. 만들어진 키를 복사해 위 칸에 붙여 넣고 저장" />
  <Hint text="무료 등급에는 하루 사용량 한도가 있습니다" />
  <Hint text="키는 이 컴퓨터의 config.json 에만 저장됩니다" />
  <Row label="Gemini 모델">
    <input class="key" type="text" spellcheck="false" placeholder={defaultModel} bind:value={config.GeminiModel} />
    <button
      class="btn"
      disabled={!defaultModel || config.GeminiModel === defaultModel}
      onclick={() => (config.GeminiModel = defaultModel)}>기본값</button
    >
  </Row>
  <Hint text={`보통은 기본값(${defaultModel})을 그대로 두세요. 비우면 기본값을 씁니다`} />
</Page>

<style>
  .key {
    width: 260px;
    font-family: Consolas, "Cascadia Mono", Menlo, monospace;
  }
</style>
