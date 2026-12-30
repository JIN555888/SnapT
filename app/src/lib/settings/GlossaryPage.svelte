<!-- 용어집: 정해 둔 낱말은 항상 같은 말로 번역 -->
<script lang="ts">
  import type { AppConfig } from "../api";
  import Page from "./Page.svelte";
  import Hint from "./Hint.svelte";
  import GlossaryEditor from "./GlossaryEditor.svelte";

  interface Props {
    config: AppConfig;
    visible: boolean;
  }

  let { config = $bindable(), visible }: Props = $props();
</script>

<Page title="용어집" description="정해 둔 낱말은 항상 같은 말로 번역" {visible}>
  <p class="lead">원문과 번역을 적고 추가를 누르세요 (Enter 로도 추가)</p>
  <GlossaryEditor bind:lines={config.Glossary} />
  <div class="gap"></div>
  <Hint wide text="줄을 누르면 위 칸에 불러와 고칠 수 있습니다. 줄 끝의 ✕ 로 지웁니다." />
  <Hint
    wide
    text={"게임 고유 명사, 캐릭터 이름처럼 번역이 매번 달라지는 낱말에 씁니다.\n대소문자는 구분하지 않습니다. Gemini 에서 가장 정확하게 적용됩니다."}
  />
</Page>

<style>
  .lead {
    margin: 4px 0 8px;
    color: var(--text);
  }
  .gap {
    height: 6px;
  }
</style>
