<!-- 글자 인식: 화면 글자를 읽는 엔진과 언어, PaddleOCR 모델 내려받기, 시스템 OCR 언어 설치 -->
<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { api, errorText, type AppConfig, type OcrStatus } from "../api";
  import type { SettingsEnv } from "./env";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Hint from "./Hint.svelte";
  import Separator from "./Separator.svelte";
  import OcrLanguageList from "./OcrLanguageList.svelte";

  interface Props {
    config: AppConfig;
    env: SettingsEnv;
    visible: boolean;
    /** 내려받는 중인지(창을 닫을 때 멈추려고 바깥에 알린다) */
    downloading?: boolean;
  }

  let { config = $bindable(), env, visible, downloading = $bindable(false) }: Props = $props();

  let status = $state<OcrStatus | null>(null);
  let paddleText = $state("");
  let installMenu = $state(false);
  let installing = $state(false);

  let systemName = $derived(status?.systemName ?? (env.os === "windows" ? "Windows" : env.os === "macos" ? "macOS" : "시스템"));
  // 상태를 받기 전에는 운영체제로 짐작한다(내장 OCR 은 Windows 와 macOS 에 있다)
  let systemSupported = $derived(status?.systemSupported ?? (env.os === "windows" || env.os === "macos"));
  // PaddleOCR 이 못 읽어 내장 OCR 이 맡는 언어(태국어는 운영체제 버전에 따라 내장 OCR 도 못 읽는다)
  let systemOnly = $derived(
    status?.systemCanRead.some(([code, ok]) => code === "th" && ok) ? "한국어·태국어" : "한국어",
  );
  let paddleSize = $derived(status?.paddleSize ?? "약 40 MB");

  let engines = $derived([
    ...(systemSupported ? [{ code: "windows", name: `${systemName} 내장` }] : []),
    { code: "paddle", name: "PaddleOCR (기본, 더 정확)" },
    { code: "gemini", name: "Gemini (AI, 그림 전송)" },
  ]);

  const modes = [
    { code: "best", name: "가장 잘 읽힌 언어 하나" },
    { code: "priority", name: "우선순위대로" },
    { code: "all", name: "모두 추출 (줄마다)" },
  ];

  /** 번역 언어 코드와 OCR 언어 태그가 다른 것(중국어·필리핀어)을 맞춰 설치됐는지 본다(1.x OcrService.FindLanguage) */
  function installed(check: string): boolean {
    let want = check.toLowerCase();
    if (want === "zh-cn") want = "zh-hans";
    else if (want === "zh-tw") want = "zh-hant";
    else if (want === "tl") want = "fil";
    return (status?.systemLanguages ?? []).some((l) => {
      const tag = l.tag.toLowerCase();
      return tag === want || tag.startsWith(want + "-");
    });
  }

  let installable = $derived((status?.installable ?? []).filter((l) => !installed(l.check)));

  async function refresh() {
    try {
      status = await api.ocrStatus();
    } catch (e) {
      env.say("글자 인식 상태를 읽지 못했습니다: " + errorText(e), true);
    }
  }

  async function download() {
    if (downloading) return;
    downloading = true;
    paddleText = "내려받기 준비 중…";
    try {
      await api.paddleDownload();
      paddleText = "";
    } catch (e) {
      paddleText = "내려받기 실패: " + errorText(e);
    } finally {
      downloading = false;
      await refresh();
    }
  }

  /** 관리자 권한 창에서 설치를 실행하고, 그 창이 닫히면 "읽을 수 있는 언어"를 다시 읽어 보여 준다 */
  async function install(capability: string, name: string) {
    installMenu = false;
    const yes = await env.ask(
      `${name} 글자 인식 기능을 Windows 에 설치할까요?\n\n관리자 권한 확인 창이 뜨고, 설치 창(PowerShell)이 열립니다.`,
      "설치",
      "취소",
    );
    if (!yes) return;
    installing = true;
    env.say(`${name} 설치 창이 닫힐 때까지 기다리는 중…`);
    try {
      const started = await api.installOcrLanguage(capability);
      if (!started) {
        env.say("설치를 취소했습니다(관리자 권한 필요).", true);
        return;
      }
      await refresh();
      env.say("설치 창이 닫혔습니다. 목록에 안 보이면 프로그램을 다시 시작하세요.");
    } catch (e) {
      env.say("설치하지 못했습니다: " + errorText(e), true);
    } finally {
      installing = false;
    }
  }

  onMount(() => {
    refresh();
    const win = getCurrentWebviewWindow();
    const offs = [
      win.listen<string>("paddle-progress", (e) => {
        if (downloading) paddleText = e.payload;
      }),
      win.listen("ocr-changed", () => refresh()),
    ];
    const closeMenu = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest(".install")) installMenu = false;
    };
    window.addEventListener("mousedown", closeMenu);
    return () => {
      window.removeEventListener("mousedown", closeMenu);
      offs.forEach((p) => p.then((f) => f()).catch(() => {}));
    };
  });
</script>

<Page title="글자 인식" description="화면 글자를 읽는 엔진과 언어" {visible}>
  <Row label="인식 엔진">
    <select bind:value={config.OcrEngine} style="width: 220px">
      {#each engines as e (e.code)}<option value={e.code}>{e.name}</option>{/each}
    </select>
  </Row>
  {#if systemSupported}
    <Hint text={`${systemName} 내장: 설치 없이 바로 사용. PC 안에서 처리`} />
  {/if}
  <Hint text="PaddleOCR: 중국어·일본어·러시아어·알파벳을 더 정확히 읽음" />
  <Hint
    text={systemSupported
      ? `  PC 안에서 처리. ${systemOnly}는 ${systemName} 내장으로 읽음`
      : "  PC 안에서 처리. 한국어·태국어는 읽지 못함"}
  />
  <Hint text="Gemini: AI 가 읽음. 번역기의 Gemini API 키를 씀" />
  <Hint text="  캡처한 화면 그림이 Google 서버로 전송됩니다" />
  {#if systemSupported}
    <Hint text={`고른 엔진을 못 쓰면 ${systemName} 내장으로 대신 읽음`} />
  {/if}
  <Row label="PaddleOCR 모델">
    {#if downloading}
      <button class="btn" onclick={() => api.paddleCancel()}>취소</button>
      <span class="status">{paddleText}</span>
    {:else if status?.paddleInstalled}
      <span class="status ok">설치됨</span>
    {:else}
      <button class="btn" onclick={download}>모델 내려받기</button>
      <span class="status">{paddleText || `없음 (${paddleSize})`}</span>
    {/if}
  </Row>
  <Hint text={`처음 한 번 내려받음(${paddleSize}, modelscope.cn)`} />
  <Hint
    text={env.os === "windows" || !status?.paddleFolder
      ? "프로그램 폴더의 ocr-models 에 저장됩니다"
      : `${status.paddleFolder} 에 저장됩니다`}
  />
  <Separator />

  <Row label="여러 언어">
    <select bind:value={config.OcrMode} style="width: 220px">
      {#each modes as m (m.code)}<option value={m.code}>{m.name}</option>{/each}
    </select>
  </Row>
  <Hint text="가장 잘 읽힌 언어 하나: 언어마다 읽어 보고 가장 맞는 결과" />
  <Hint text="우선순위대로: 위 언어부터 읽고, 맞으면 바로 씀" />
  <Hint text="모두 추출: 언어가 섞인 화면을 줄마다 맞는 언어로" />
  <Row label="읽을 언어" top>
    <OcrLanguageList bind:value={config.OcrLanguages} languages={env.languages} />
  </Row>
  <Hint text="체크한 언어만 읽음. 위에 있을수록 우선순위가 높음" />
  <Hint text="언어 이름을 누른 뒤 위로·아래로 단추로 순서를 바꿉니다" />
  <Hint text="하나도 체크하지 않으면 읽을 수 있는 모든 언어로" />
  <Hint text="결과 창에서 원문 언어를 고르면 그 언어로만 읽음" />

  {#if systemSupported}
    <Separator />
    <Row label={`${systemName} 인식 언어`} top>
      <span class="value langs">
        {#if status}
          {status.systemLanguages.length > 0 ? status.systemLanguages.map((l) => l.name).join(", ") : "없음"}
        {:else}
          확인 중…
        {/if}
      </span>
    </Row>
    {#if env.os === "windows"}
      <Row>
        <div class="install">
          <button class="btn" disabled={installing} onclick={() => (installMenu = !installMenu)}>언어 추가 설치…</button>
          {#if installMenu}
            <div class="menu" role="menu">
              {#each installable as l (l.capability)}
                <button class="menu-item" role="menuitem" onclick={() => install(l.capability, l.name)}>{l.name}</button>
              {:else}
                <div class="menu-item disabled">설치할 수 있는 언어가 모두 설치돼 있습니다</div>
              {/each}
            </div>
          {/if}
        </div>
      </Row>
      <Hint text="Windows 내장은 중국어·일본어 등을 설치해야 읽음" />
      <Hint text="필리핀어·베트남어 등은 영어 인식으로 읽습니다" />
    {/if}
  {/if}
</Page>

<style>
  .status {
    color: var(--sub);
  }
  .status.ok {
    color: var(--text);
  }
  .langs {
    max-width: 300px;
  }
  .install {
    position: relative;
  }
  .menu {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 20;
    min-width: 200px;
    padding: 4px 0;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: #2f323a;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  }
  .menu-item {
    display: block;
    width: 100%;
    padding: 7px 14px;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }
  .menu-item:hover:not(.disabled) {
    background: var(--accent);
    color: #fff;
  }
  .menu-item.disabled {
    color: var(--sub);
    cursor: default;
  }
</style>
