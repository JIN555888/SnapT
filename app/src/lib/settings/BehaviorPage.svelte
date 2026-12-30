<!-- 동작: 단축키, 언어, 창이 뜨는 자리, 자동 닫힘 -->
<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { api, errorText, type AppConfig, type ScreenAccess } from "../api";
  import type { SettingsEnv } from "./env";
  import { clamp } from "./defaults";
  import Page from "./Page.svelte";
  import Row from "./Row.svelte";
  import Hint from "./Hint.svelte";
  import Separator from "./Separator.svelte";
  import HotkeyBox from "./HotkeyBox.svelte";
  import LangSelect from "./LangSelect.svelte";

  interface Props {
    config: AppConfig;
    env: SettingsEnv;
    /** 운영체제 시작 시 자동 실행(설정 파일이 아니라 실제 등록 상태) */
    autostart: boolean;
    visible: boolean;
  }

  let { config = $bindable(), env, autostart = $bindable(), visible }: Props = $props();

  const positionModes = [
    { code: "Selection", name: "선택한 영역 근처" },
    { code: "TopLeft", name: "화면 왼쪽 위" },
    { code: "TopRight", name: "화면 오른쪽 위" },
    { code: "BottomLeft", name: "화면 왼쪽 아래" },
    { code: "BottomRight", name: "화면 오른쪽 아래" },
    { code: "Custom", name: "직접 지정" },
  ];

  let windows = $derived(env.os === "windows");
  let mac = $derived(env.os === "macos");
  let custom = $derived(config.PositionMode === "Custom");

  function int(text: string, min: number, max: number, fallback: number): number {
    const n = Math.round(Number(text));
    return text.trim() === "" || !Number.isFinite(n) ? fallback : clamp(n, min, max);
  }

  // ---- 화면 기록 권한(macOS) ----

  let access = $state<ScreenAccess | null>(null);

  /** 권한 상태를 읽지 못하면 안내를 보이지 않는다 */
  async function readAccess() {
    access = await api.screenAccess().catch(() => null);
  }

  async function requestAccess() {
    try {
      await api.screenAccessRequest();
    } catch (e) {
      env.say("화면 기록 설정을 열지 못했습니다: " + errorText(e), true);
    }
    await readAccess();
  }

  onMount(() => {
    readAccess();
    // 시스템 설정에서 권한을 바꾸고 돌아오면 다시 읽는다
    const off = getCurrentWebviewWindow().onFocusChanged((e) => {
      if (e.payload) readAccess();
    });
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  });
</script>

<Page title="동작" description="단축키, 언어, 창이 뜨는 자리, 자동 닫힘" {visible}>
  {#if access?.needed && !access.granted}
    <Row label="화면 기록 권한">
      <button class="btn primary" onclick={requestAccess}>설정 열기</button>
    </Row>
    <Hint
      text="화면 기록 권한이 필요합니다. 시스템 설정 → 개인정보 보호 및 보안 → 화면 기록에서 SnapTranslate 를 켜 주세요. 켠 뒤 앱을 다시 실행해야 적용됩니다."
    />
    <Separator />
  {/if}
  <Row label="단축키"><HotkeyBox bind:value={config.Hotkey} os={env.os} say={env.say} /></Row>
  <Hint text="칸을 누른 뒤 원하는 키 조합을 누르세요" />
  <Row label="같은 영역 다시 번역">
    <HotkeyBox bind:value={config.RepeatHotkey} os={env.os} optional say={env.say} />
  </Row>
  <Hint text="지난번 고른 영역을 바로 다시 번역 (게임 자막 등)" />
  <Row label="복사한 글 번역">
    <HotkeyBox bind:value={config.ClipboardHotkey} os={env.os} optional say={env.say} />
  </Row>
  <Hint text={env.os === "macos" ? "Cmd+C 로 복사해 둔 글을 번역" : "Ctrl+C 로 복사해 둔 글을 번역"} />
  <Hint text="빈 칸은 사용 안 함. 칸에서 Delete 를 누르면 비웁니다" />
  <Separator />

  <Row label="원문 언어"><LangSelect bind:value={config.SourceLang} languages={env.languages} withAuto /></Row>
  <Hint text={'번역할 화면의 언어. 보통 "자동 감지"로 두세요'} />
  <Hint text={'글자를 읽는 엔진·언어는 "글자 인식" 에서 정합니다'} />
  <Row label="번역 언어"><LangSelect bind:value={config.TargetLang} languages={env.languages} /></Row>
  <Row label="원문이 번역 언어일 때"><LangSelect bind:value={config.AltTargetLang} languages={env.languages} /></Row>
  <Separator />

  <Row label="창 위치">
    <select bind:value={config.PositionMode} style="width: 220px">
      {#each positionModes as m (m.code)}<option value={m.code}>{m.name}</option>{/each}
    </select>
  </Row>
  <Row label="직접 지정 자리">
    <span class:muted={!custom}>X</span>
    <input
      type="number"
      class="coord"
      aria-label="직접 지정 자리 X 좌표"
      value={config.PositionX}
      onchange={(e) => {
        const el = e.currentTarget as HTMLInputElement;
        config.PositionX = int(el.value, -100000, 100000, config.PositionX);
        el.value = String(config.PositionX);
      }}
    />
    <span class:muted={!custom}>Y</span>
    <input
      type="number"
      class="coord"
      aria-label="직접 지정 자리 Y 좌표"
      value={config.PositionY}
      onchange={(e) => {
        const el = e.currentTarget as HTMLInputElement;
        config.PositionY = int(el.value, -100000, 100000, config.PositionY);
        el.value = String(config.PositionY);
      }}
    />
  </Row>
  <Hint text={`창 왼쪽 위가 놓일 화면 좌표(${mac ? "포인트" : "픽셀"}). 창 위치가 직접 지정일 때 씁니다`} />
  <Hint text="직접 지정이면 결과 창을 끌어 놓은 자리도 저장" />
  <Separator />

  <Row label="결과 창">
    <label class="check"><input type="checkbox" bind:checked={config.ReuseWindow} />같은 창에 계속 표시</label>
  </Row>
  <Hint text="끄면 캡처할 때마다 새 창이 열립니다" />
  <Row><label class="check"><input type="checkbox" bind:checked={config.CloseOnEsc} />Esc 키로 창 닫기</label></Row>
  <Row>
    <label class="check"
      ><input type="checkbox" bind:checked={config.KeepFocusOnApp} />쓰던 프로그램의 포커스 유지 (게임 권장)</label
    >
  </Row>
  {#if env.os === "windows"}
    <Hint text="켜면 번역 창이 떠도 게임이 멈추지 않습니다" />
  {:else if env.os === "linux"}
    <!-- 포커스를 뺏지 않고 창을 띄우는 것은 Linux 에서는 창 관리자에 따라 다르다 -->
    <Hint text="Windows 에서만 확실히 동작합니다. 이 운영체제에서는 창 관리자에 따라 번역 창이 포커스를 가져갈 수 있습니다" />
  {/if}
  <Hint text="원문 편집·Esc 닫기는 번역 창을 클릭한 뒤 가능" />
  <Row label="자동 닫힘(초)">
    <input
      type="number"
      class="seconds"
      min="0"
      max="600"
      step="1"
      value={config.AutoCloseSeconds}
      onchange={(e) => {
        const el = e.currentTarget as HTMLInputElement;
        config.AutoCloseSeconds = int(el.value, 0, 600, config.AutoCloseSeconds);
        el.value = String(config.AutoCloseSeconds);
      }}
    />
  </Row>
  <Hint text="0 = 닫지 않음. 마우스가 창 위에 있으면 안 닫힘" />
  <Row>
    <label class="check"
      ><input type="checkbox" bind:checked={config.CopyTranslation} />번역이 끝나면 번역문을 자동 복사</label
    >
  </Row>
  <Row>
    <label class="check"><input type="checkbox" bind:checked={config.SaveHistory} />번역 기록 저장 (최근 200건)</label>
  </Row>
  <Hint text={mac ? "켜면 원문·번역문이 이 컴퓨터의 history.json 에 남습니다" : "켜면 원문·번역문이 이 PC 의 history.json 에 남습니다"} />
  <Hint text={mac ? "메뉴 막대 아이콘 우클릭 → 번역 기록… 에서 봅니다" : "트레이 우클릭 → 번역 기록… 에서 봅니다"} />
  <Separator />

  <Row label="알림">
    <label class="check"
      ><input type="checkbox" bind:checked={config.ShowStartupNotice} />{windows
        ? "시작할 때 Windows 알림 표시"
        : "시작할 때 알림 표시"}</label
    >
  </Row>
  <Hint text="단축키 등록 실패 같은 경고는 꺼도 표시됩니다" />
  <Row label="시작">
    <label class="check"
      ><input type="checkbox" bind:checked={autostart} />{windows
        ? "Windows 시작 시 자동 실행"
        : "로그인할 때 자동 실행"}</label
    >
  </Row>
  <Hint text={mac ? "앱을 옮기면 다시 체크해야 합니다" : "프로그램 폴더를 옮기면 다시 체크해야 합니다"} />
</Page>

<style>
  .coord {
    width: 96px;
    text-align: right;
  }
  .seconds {
    width: 100px;
    text-align: right;
  }
</style>
