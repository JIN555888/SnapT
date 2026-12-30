<!-- 정보: 버전, 저작권, 사용한 오픈소스, 업데이트, 문제 신고용 진단 기록 -->
<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { api, errorText, type AppConfig, type OcrStatus, type UpdateResult } from "../api";
  import type { SettingsEnv } from "./env";
  import { modal } from "./modal";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Hint from "./Hint.svelte";
  import Separator from "./Separator.svelte";

  interface Props {
    config: AppConfig;
    env: SettingsEnv;
    visible: boolean;
    /** 진단 기록을 켜거나 끈다(저장 단추와 관계없이 바로 적용) */
    onDebugLog: (on: boolean) => Promise<void>;
  }

  let { config = $bindable(), env, visible, onDebugLog }: Props = $props();

  let info = $derived(env.info);
  let ocr = $state<OcrStatus | null>(null);
  // 상태를 받기 전이나 못 받았을 때는 운영체제로 짐작한다
  let systemOcr = $derived.by(() => {
    if (ocr) return ocr.systemSupported ? ocr.systemName : "";
    return env.os === "windows" ? "Windows" : env.os === "macos" ? "macOS" : "";
  });
  let updateText = $state("");
  let checking = $state(false);
  let update = $state<UpdateResult | null>(null);
  let installing = $state(false);
  let logText = $state("");
  let logView = $state<string | null>(null);
  let viewer: HTMLDivElement | undefined = $state();

  // 기록 보기 창이 뜨면 Esc 가 그 창을 닫도록 포커스를 옮긴다
  $effect(() => {
    if (logView !== null) viewer?.focus();
  });

  // ---- 업데이트 ----

  async function checkNow() {
    checking = true;
    update = null;
    updateText = "확인 중…";
    try {
      const result = await api.checkUpdate();
      updateText = result.message;
      if (result.available) update = result;
    } catch (e) {
      updateText = "확인 실패: " + errorText(e);
    } finally {
      checking = false;
    }
  }

  /** 새 버전이면 설치할지 묻고, 내려받아 설치한 뒤 다시 시작한다(1.x UpdateService.RunInteractiveAsync) */
  async function installNow() {
    if (!update) return;
    if (!update.downloadUrl) {
      if (!(await env.ask(`${update.message}\n자동 설치용 파일을 찾지 못했습니다. 내려받기 화면을 열까요?`, "열기", "취소"))) return;
      // 화면이 들고 있는 주소가 아니라 앱이 확인해 기억해 둔 주소를 연다(그 사이 버전이 바뀌었으면 다시 확인하라고 알린다)
      try {
        await api.installUpdate(update);
      } catch (e) {
        updateText = errorText(e);
      }
      return;
    }
    const yes = await env.ask(
      `${update.message}\n(현재 ${info?.version ?? ""})\n\n지금 업데이트할까요?\n내려받아 설치한 뒤 프로그램을 다시 시작합니다. 설정은 그대로 유지됩니다.`,
      "업데이트",
      "취소",
    );
    if (!yes) return;
    installing = true;
    updateText = "업데이트 준비 중…";
    try {
      await api.installUpdate(update);
    } catch (e) {
      installing = false;
      updateText = "업데이트 실패: " + errorText(e);
    }
  }

  // ---- 진단 기록 ----

  async function logStatus() {
    try {
      const [text, path] = await Promise.all([api.logRead(), api.logPath()]);
      const state = config.DebugLog ? "기록 중" : "꺼짐";
      const name = path.split(/[\\/]/).pop() ?? path;
      const kb = new Blob([text]).size / 1024;
      logText = `${state} · ${text.length > 0 ? `${name} (${kb.toFixed(1).replace(/\.0$/, "")} KB)` : "기록 파일 없음"}`;
    } catch (e) {
      logText = "기록 상태를 읽지 못했습니다: " + errorText(e);
    }
  }

  async function toggleLog(on: boolean) {
    await onDebugLog(on);
    await logStatus();
  }

  /** 탐색기를 열어 기록 파일을 고른 채로 보여 준다(그대로 끌어다 보내면 된다) */
  async function openLogLocation() {
    try {
      const text = await api.logRead();
      const path = text.length > 0 ? await api.logPath() : "";
      if (path) {
        await revealItemInDir(path);
      } else if (text.length > 0) {
        // 기록 속 키를 가리지 못했으면 원본을 첨부하지 않게 위치를 열지 않는다
        logText = "기록 파일을 정리하지 못해 위치를 열지 않았습니다. 진단 기록을 참고하세요.";
      } else {
        // 기록 파일이 없으면 아무 파일도 고르지 않는다(설정 파일에는 API 키가 있어 잘못 첨부해 보내지 않게)
        logText = "아직 기록 파일이 없습니다. 체크한 뒤 문제를 다시 일으켜 보세요.";
      }
    } catch (e) {
      logText = "폴더를 열지 못했습니다: " + errorText(e);
    }
  }

  /** 기록 내용을 클립보드에 복사한다(댓글·메일에 바로 붙여 넣을 수 있게) */
  async function copyLog() {
    try {
      const text = await api.logRead();
      if (text.length === 0) {
        logText = "복사할 기록이 없습니다.";
        return;
      }
      await writeText(text);
      logText = `기록을 복사했습니다 (${text.length.toLocaleString()}자). 붙여 넣어 보내 주세요.`;
    } catch (e) {
      logText = "복사 실패: " + errorText(e);
    }
  }

  async function viewLog() {
    try {
      const text = await api.logRead();
      logView = text.length > 0 ? text : "기록이 없습니다.";
    } catch (e) {
      logText = "기록을 읽지 못했습니다: " + errorText(e);
    }
  }

  async function clearLog() {
    try {
      await api.logClear();
    } catch (e) {
      logText = "기록을 지우지 못했습니다: " + errorText(e);
      return;
    }
    await logStatus();
  }

  onMount(() => {
    api
      .ocrStatus()
      .then((s) => (ocr = s))
      .catch(() => {});
    const off = getCurrentWebviewWindow().listen<string>("update-progress", (e) => {
      updateText = e.payload;
      if (e.payload.startsWith("업데이트 실패")) installing = false;
    });
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  });

  // 처음 보일 때와 기록을 켜고 끌 때 상태를 다시 읽는다
  $effect(() => {
    if (visible) logStatus();
  });
</script>

<Page title="정보" description="버전, 저작권, 업데이트" {visible}>
  <div class="hero">
    <img class="logo" src="/favicon.png" alt="" />
    <div>
      <div class="name">{info?.name ?? "SnapTranslate"}</div>
      <div class="version">버전 {info?.version ?? ""}</div>
    </div>
  </div>
  <p class="description">{info?.description ?? ""}</p>
  <Separator />
  <Row label="버전"><span class="value">{info?.version ?? ""}</span></Row>
  <Row label="저작권"><span class="value">{info?.copyright ?? ""}</span></Row>
  <Row label="라이선스"><span class="value">{info?.license ?? ""}</span></Row>
  <Row label="글자 인식">
    <span class="value"
      >{systemOcr ? `${systemOcr} 내장 OCR · PaddleOCR (PC 안에서 처리)` : "PaddleOCR (PC 안에서 처리)"}</span
    >
  </Row>
  <Row><span class="value">Gemini (고르면 화면 그림이 전송됨)</span></Row>
  <Row label="번역"><span class="value">Google 번역 · MyMemory · Gemini (글자가 전송됨)</span></Row>
  <Row label="오픈소스"><span class="value">Tauri, Svelte (MIT · Apache-2.0)</span></Row>
  <Row><span class="value">ONNX Runtime, ort (MIT · Apache-2.0)</span></Row>
  <Row><span class="value">PaddleOCR 모델 (Apache-2.0)</span></Row>
  <Row><span class="value">image, imageproc, xcap, reqwest 등 (MIT · Apache-2.0)</span></Row>
  {#if info?.repoUrl}
    <Row>
      <button class="btn" onclick={() => api.openUrl(`${info?.repoUrl}/blob/main/THIRD-PARTY-NOTICES.md`)}
        >사용한 오픈소스 고지 보기</button
      >
    </Row>
  {/if}
  <Separator />
  <!-- 주소를 글자로 보이지 않고 단추로 연다 -->
  <Row label="바로 가기">
    {#if info?.blogUrl}<button class="btn primary" onclick={() => api.openUrl(info?.blogUrl ?? "")}>제작자 블로그</button>{/if}
    {#if info?.repoUrl}<button class="btn" onclick={() => api.openUrl(info?.repoUrl ?? "")}>GitHub</button>{/if}
    {#if info?.releasesUrl}<button class="btn" onclick={() => api.openUrl(info?.releasesUrl ?? "")}>최신 릴리스</button>{/if}
  </Row>
  <Separator />

  <Row label="업데이트">
    <label class="check"><input type="checkbox" bind:checked={config.CheckUpdateOnStart} />시작할 때 새 버전 확인</label>
  </Row>
  <Row>
    <button class="btn" disabled={checking || installing} onclick={checkNow}>지금 업데이트 확인</button>
    {#if update}
      <button class="btn primary" disabled={installing} onclick={installNow}>업데이트</button>
    {/if}
  </Row>
  {#if updateText}<Row><span class="muted">{updateText}</span></Row>{/if}

  <!-- 문제 신고용 진단 기록. 켜고 끄는 것은 저장을 누르지 않아도 바로 적용된다(켜고 → 문제 재현 → 파일 전달) -->
  <Separator />
  <Row label="문제 신고">
    <label class="check">
      <input
        type="checkbox"
        checked={config.DebugLog}
        onchange={(e) => toggleLog((e.currentTarget as HTMLInputElement).checked)}
      />진단 기록 남기기 (문제 신고용)
    </label>
  </Row>
  <Hint text="1. 체크  2. 문제를 다시 일으킴  3. 아래 단추로 파일을 보냄" />
  <Hint text="번역한 글 내용·화면 그림·API 키는 기록하지 않습니다" />
  <Hint text="꺼 두면 기록하지 않습니다 (프로그램이 죽는 오류만 남김)" />
  <Row>
    <button class="btn" onclick={openLogLocation}>기록 파일 위치 열기</button>
    <button class="btn" onclick={copyLog}>기록 내용 복사</button>
  </Row>
  <Row>
    <button class="btn" onclick={viewLog}>기록 보기</button>
    <button class="btn" onclick={clearLog}>기록 지우기</button>
  </Row>
  <Row><span class="muted">{logText}</span></Row>
</Page>

{#if logView !== null}
  <!-- 떠 있는 동안 뒤쪽 설정은 포커스·클릭을 받지 않고, 닫으면 "기록 보기" 단추로 포커스가 돌아간다 -->
  <div class="backdrop" role="presentation" use:modal>
    <div
      class="viewer"
      bind:this={viewer}
      role="dialog"
      aria-modal="true"
      aria-label="진단 기록"
      tabindex="-1"
      onkeydown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          logView = null;
        }
      }}
    >
      <div class="viewer-title">진단 기록</div>
      <pre>{logView}</pre>
      <div class="viewer-buttons">
        <button class="btn" onclick={copyLog}>기록 내용 복사</button>
        <button class="btn primary" onclick={() => (logView = null)}>닫기</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .hero {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-top: 6px;
  }
  .logo {
    width: 56px;
    height: 56px;
    image-rendering: auto;
  }
  .name {
    color: var(--text);
    font-size: 20px;
    font-weight: 700;
  }
  .version {
    margin-top: 2px;
    color: var(--accent);
  }
  .description {
    margin: 8px 0 0;
    color: var(--sub);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.55);
  }
  .viewer {
    display: flex;
    flex-direction: column;
    width: calc(100vw - 80px);
    height: calc(100vh - 80px);
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--card);
    outline: none;
  }
  .viewer-title {
    margin-bottom: 8px;
    color: var(--sub);
    font-weight: 700;
  }
  pre {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 10px;
    overflow: auto;
    border-radius: 4px;
    background: #17181c;
    color: var(--text);
    font: 12px/1.5 Consolas, "Cascadia Mono", Menlo, monospace;
    white-space: pre-wrap;
    word-break: break-all;
    -webkit-user-select: text;
    user-select: text;
  }
  .viewer-buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 10px;
  }
</style>
