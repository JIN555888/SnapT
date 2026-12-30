<!-- 표시 항목: 결과 창에서 보일 부분 -->
<script lang="ts">
  import type { AppConfig } from "../api";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Hint from "./Hint.svelte";
  import Separator from "./Separator.svelte";

  interface Props {
    config: AppConfig;
    visible: boolean;
  }

  let { config = $bindable(), visible }: Props = $props();
</script>

<Page title="표시 항목" description="결과 창에서 보일 부분" {visible}>
  <Row label="내용"><label class="check"><input type="checkbox" bind:checked={config.ShowOriginal} />원문 칸</label></Row>
  <Row><label class="check"><input type="checkbox" bind:checked={config.ShowTranslated} />번역 칸</label></Row>
  <Hint text="둘 다 끄면 번역 칸은 보입니다" />
  <Separator />
  <Row label="그 밖의 부분"><label class="check"><input type="checkbox" bind:checked={config.ShowTitleBar} />제목 줄</label></Row>
  <Row><label class="check"><input type="checkbox" bind:checked={config.ShowLanguageRow} />언어 선택 줄</label></Row>
  <Row>
    <label class="check"><input type="checkbox" bind:checked={config.ShowBottomBar} />아래 줄(상태·투명도·버튼)</label>
  </Row>
  <Row><label class="check"><input type="checkbox" bind:checked={config.ShowCaptions} />칸 제목(원문/번역)</label></Row>
  <Row>
    <label class="check"><input type="checkbox" bind:checked={config.ShowEngine} />번역기 이름 (오른쪽 아래)</label>
  </Row>
  <Row>
    <label class="check"><input type="checkbox" bind:checked={config.ShowDragHandle} />창 이동 손잡이 (왼쪽 위)</label>
  </Row>
  <Hint text="손잡이는 제목 줄을 숨겼을 때만 보입니다" />
  <Hint text="숨긴 뒤에는 결과 창 우클릭 메뉴로 다시 켤 수 있습니다" />
</Page>
