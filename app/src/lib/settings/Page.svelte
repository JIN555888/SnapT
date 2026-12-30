<!-- 설정 분류 하나(제목·설명 + 항목). 고르지 않은 분류는 숨겨 두기만 한다(내려받기 같은 진행 상태 유지) -->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    description: string;
    visible: boolean;
    children: Snippet;
  }

  let { title, description, visible, children }: Props = $props();
</script>

<section class="page" hidden={!visible}>
  <header class="head">
    <h2>{title}</h2>
    <p class="desc">{description}</p>
  </header>
  <!-- 항목은 둥근 카드 안에. 카드 안의 구분선(Separator)은 카드를 여러 개로 나눈 것처럼 보인다 -->
  <div class="card">
    {@render children()}
  </div>
</section>

<style>
  .page {
    padding: 22px 24px 36px;
  }
  .page[hidden] {
    display: none;
  }
  .head {
    margin: 0 2px 14px;
  }
  h2 {
    margin: 0 0 4px;
    color: var(--text);
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.2px;
  }
  .desc {
    margin: 0;
    color: var(--sub);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .card {
    padding: 14px 18px;
    border: 1px solid var(--card-line);
    border-radius: var(--radius);
    background: var(--card);
  }
</style>
