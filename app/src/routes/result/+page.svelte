<!--
  결과 창: 캡처한 그림의 글자를 읽고(Rust) 번역해 보여 준다. 언어·투명도·크기를 여기서 바로 바꿀 수 있다.
  Rust 가 새 일(캡처·복사한 글)을 "result-job" 이벤트로 넘기면 내용을 바꾼다("같은 창에 계속 표시").
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { LogicalPosition, LogicalSize } from "@tauri-apps/api/dpi";
  import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem } from "@tauri-apps/api/menu";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import ResultCard from "$lib/ResultCard.svelte";
  import { api, errorText, MIN_PANE_HEIGHT, MIN_WIDTH, type AppConfig, type JobInfo, type Language, type TranslateTry } from "$lib/api";
  import { resultSize, showsTranslated } from "$lib/theme";

  const win = getCurrentWebviewWindow();
  // 창 최소 높이. Rust 가 결과 창을 만들 때 주는 값(min_inner_size)과 같아야 한다
  const MIN_WINDOW_HEIGHT = 30;

  let mac = $state(false);
  let config = $state<AppConfig | null>(null);
  let languages = $state<Language[]>([]);
  let engineNames: Record<string, string> = {};

  let job: JobInfo | null = null;
  // 이미 받은 가장 큰 일 번호(이벤트와 조회가 엇갈려 와도 옛 일로 되돌아가지 않게)
  let lastJobId = 0;
  // 설정 창이 떠 있는지(떠 있는 동안 자동으로 닫지 않는다)
  let settingsOpen = false;
  let original = $state("");
  let translated = $state("");
  let translatedIsNote = $state(true);
  let busy = $state(false);
  let status = $state("");
  let engineName = $state("");
  let source = $state("auto");
  let target = $state("ko");
  let opacity = $state(95);
  let canRetranslate = $state(false);
  let canCopy = $state(false);

  // 늦게 도착한 이전 요청 결과를 버리기 위한 번호
  let generation = 0;
  // 자동 닫힘: 번역이 끝난 뒤 마우스가 창 밖에 있는 시간
  let autoCloseArmed = false;
  let idleMs = 0;
  let mouseInside = false;
  // 크기를 코드로 맞추는 동안 생기는 크기 변경은 저장하지 않는다
  let applyingSize = false;
  let resizeTimer: ReturnType<typeof setTimeout> | undefined;
  // 코드로 맞춘 뒤의 실제 창 크기(물리 픽셀). 이 크기 그대로면 사용자가 바꾼 것이 아니므로 저장하지 않는다
  let appliedInner: { width: number; height: number } | null = null;
  // 마우스 단추를 누르고 있는 동안(글 고르기·창 끌기)은 자동 닫힘을 미룬다(1.x 와 같다)
  let pressing = false;
  // 언어 목록을 펼쳐 둔 동안만 자동 닫힘을 미룬다(1.x 와 같다. 목록을 닫은 뒤 선택 칸에 포커스만 남은 것은 세지 않는다)
  let selectOpen = false;
  // 사용자가 창을 옮겼는지(크기만 바뀐 때는 위치를 저장하지 않는다. 설정 창에서 막 저장한 위치를 덮지 않게)
  let movedByUser = false;
  // 앱(Rust)이 창을 옮긴 자리들. 그 자리로 온 이동 이벤트는 사용자가 옮긴 것이 아니다
  // (모니터를 뺀 뒤 화면 안으로 옮긴 자리를 저장하지 않게. 사용자가 바로 끌어 옮긴 것은 저장한다)
  let programMoves: [number, number][] = [];
  // 앱에 창 놓기를 맡겨 답을 기다리는 중인지. 그동안 온 이동은 답(앱이 옮긴 자리)과 맞춰 본 뒤에 판단한다
  let placing = 0;
  let earlyMoves: [number, number, boolean][] = [];
  // 크기를 바꾸며 자리를 되돌리는 중인 횟수(macOS). 그동안 온 이동은 사용자가 옮긴 것이 아니다
  let movingByCode = 0;
  // 창 크기·자리를 바꾸는 작업의 줄(macOS, inOrder)
  let windowWork: Promise<unknown> = Promise.resolve();
  // 크기·위치 저장을 기다리는 중인지(닫기 전에 바로 저장한다)
  let saveScheduled = false;
  // 가장자리를 끌어 직접 크기를 바꾸는 중인지(macOS). 그동안은 저장을 미룬다(저장 뒤 크기를 다시 맞추는 것이 끌기와 겹치지 않게)
  let manualResizing = false;
  // 실행 중인 크기·위치 저장(닫을 때 끝나기를 기다린다)
  let saving: Promise<void> | null = null;
  // 닫기를 누른 일의 번호. 닫는 동안 끝난 그 일의 인식·번역 결과는 화면·기록·클립보드에 반영하지 않는다
  let closingId: number | null = null;
  // 이번 일에서 사용자가 번역 언어를 직접 골랐는지(골랐으면 자동 전환 규칙을 쓰지 않는다)
  let targetChosen = false;

  /** 언어 이름(대소문자 무시, 없으면 앞부분 코드로: "en-US" → 영어) */
  function langName(code: string): string {
    const lower = code.toLowerCase();
    const primary = lower.split("-")[0];
    return (
      languages.find((l) => l.code.toLowerCase() === lower)?.name ??
      languages.find((l) => l.code.toLowerCase() === primary)?.name ??
      languages.find((l) => l.code.toLowerCase().split("-")[0] === primary)?.name ??
      code
    );
  }

  function showNote(text: string, working = false) {
    translatedIsNote = true;
    busy = working;
    engineName = "";
    translated = text;
    canCopy = false;
  }

  /** macOS 에서는 창 크기·자리 작업을 하나씩 한다(겹치면 다른 작업이 옮기는 도중의 자리를 읽어 그리로 되돌린다) */
  function inOrder<T>(work: () => Promise<T>): Promise<T> {
    if (!mac) return work();
    const run = windowWork.then(work);
    windowWork = run.catch(() => {});
    return run;
  }

  /** 크기를 바꾼 뒤 왼쪽 위를 at 에 맞춘다. macOS 는 창의 기준점이 왼쪽 아래라 크기만 바꾸면 위쪽이 움직일 수 있다 */
  async function resizeAt(size: LogicalSize, at: LogicalPosition) {
    movingByCode++;
    try {
      await win.setSize(size);
      await win.setPosition(at);
    } finally {
      // 이동 이벤트는 요청의 답보다 늦게 올 수 있다
      setTimeout(() => movingByCode--, 150);
    }
  }

  /** 설정의 크기대로 창을 맞춘다 */
  async function applySize() {
    if (!config) return;
    const { width, height } = resultSize(config);
    const size = new LogicalSize(width, height);
    applyingSize = true;
    try {
      await inOrder(async () => {
        if (mac) {
          const [outer, scale] = await Promise.all([win.outerPosition(), win.scaleFactor()]);
          await resizeAt(size, outer.toLogical(scale));
        } else await win.setSize(size);
        // 창 최소 크기 등으로 요청과 다르게 맞춰질 수 있으므로 실제 크기를 기억한다
        appliedInner = await win.innerSize();
      });
    } finally {
      setTimeout(() => (applyingSize = false), 150);
    }
  }

  async function load(next: JobInfo) {
    if (!config || next.id <= lastJobId) return;
    lastJobId = next.id;
    const gen = ++generation; // 진행 중이던 이전 요청 결과는 버린다
    job = next;
    autoCloseArmed = false;
    pressing = false;
    selectOpen = false;
    targetChosen = false;
    // 이전 캡처에서 바꾼 언어 선택은 설정 기본값으로 되돌린다
    source = config.SourceLang;
    target = config.TargetLang;
    opacity = config.Opacity;
    original = next.kind === "text" ? next.text : "";
    canRetranslate = next.kind === "text";
    if (next.kind === "capture") showNote("화면에서 글자 읽는 중", true);
    else showNote("번역 준비 중", true);
    status = next.kind === "capture" ? "글자 인식 중…" : "번역 중…";
    await applySize();
    // 기다리는 사이 새 일이 들어왔으면 이 일은 그만둔다(새 일이 자리를 잡고 인식한다)
    if (gen !== generation) return;
    // Rust 가 이 일을 더는 이 창의 일로 보지 않으면(새 일이 들어옴) 그만둔다
    let moves: [number, number][] | null;
    placing++;
    try {
      moves = await inOrder(() => api.resultPlace(next.id));
    } finally {
      placing--;
    }
    if (moves) programMoves.push(...moves);
    // 답을 기다리는 사이 온 이동은, 겹친 놓기 요청의 답이 모두 온 뒤 앱이 옮긴 자리들과 맞춰 보고
    // 아닌 것만 사용자가 옮긴 것으로 본다
    if (placing === 0) {
      const early = earlyMoves;
      earlyMoves = [];
      for (const [x, y, byCode] of early) windowMoved(x, y, byCode);
    }
    if (!moves || gen !== generation) return;
    if (next.kind === "capture") await recognizeAndTranslate(true);
    else await translate(true);
  }

  /**
   * 고른 원문 언어로 글자를 인식한 뒤 번역한다.
   * initial 이면 설정의 "원문이 번역 언어일 때" 규칙을 적용한다.
   */
  async function recognizeAndTranslate(initial: boolean) {
    if (!job || job.kind !== "capture") {
      // 복사한 글을 번역하는 창은 다시 인식할 그림이 없으므로 원문 칸의 글을 다시 번역한다
      await translate(initial);
      return;
    }
    const gen = ++generation;
    const jobId = job.id;
    const src = source;
    autoCloseArmed = false;
    let note = "";
    try {
      // 설정의 언어 목록(빈 목록 = 설정 순서대로), null = 다시 인식하지 않음
      let langs: string[] | null;
      if (src === "auto") langs = [];
      else if (await api.canRead(src)) langs = [src];
      else {
        // 그 언어의 OCR 이 없으면 다시 인식하지 않고 번역 쪽 원문 언어만 바꾼다
        langs = null;
        note = ` · ${langName(src)} OCR 미설치`;
      }
      // 확인하는 사이 새 일이 들어왔으면 화면을 바꾸지 않는다
      if (gen !== generation) return;
      if (langs !== null || original.length === 0) {
        status = "글자 인식 중…";
        showNote("화면에서 글자 읽는 중", true);
        const result = await api.recognize(jobId, langs ?? []);
        if (gen !== generation || closingId === jobId) return;
        // 고른 엔진을 못 써서 내장 인식으로 대신 읽었으면 상태 줄에 알린다
        if (result.output.note) note += ` · ${result.output.note}`;
        original = result.output.text;
      }
      canRetranslate = true;
      if (original.trim().length === 0) {
        showNote("글자를 찾지 못했습니다.");
        status = "글자를 찾지 못했습니다." + note;
        armAutoClose();
        return;
      }
    } catch (e) {
      const message = errorText(e);
      // 그 사이 새 요청이 시작됐으면 그 결과를 덮어쓰지 않는다
      if (message === "superseded" || gen !== generation) return;
      status = "인식 실패: " + message;
      showNote("인식 실패: " + message);
      return;
    }
    await translate(initial, note);
  }

  /** 원문 칸의 글을 고른 언어로 번역한다 */
  async function translate(initial: boolean, note = "") {
    if (!config) return;
    const text = original.trim();
    if (text.length === 0) return;
    const gen = ++generation;
    const jobId = job?.id ?? null;
    const src = source;
    // 사용자가 번역 언어를 직접 골랐으면 그대로 쓰고, 처음 한 번만 자동 전환 규칙을 쓴다
    const alt = initial && src === "auto" && !targetChosen ? config.AltTargetLang : null;
    status = "번역 중…";
    showNote("번역 준비 중", true);
    autoCloseArmed = false;
    try {
      const result = await api.translate(gen, text, src, target, alt);
      // 새 요청이 시작됐거나 이 일의 창을 닫는 중이면 결과를 버린다(기록·자동 복사도 하지 않는다)
      if (gen !== generation || (jobId !== null && closingId === jobId)) return;
      // 화면에 보이는 결과만 기록에 남긴다(그 사이 버린 결과는 남기지 않는다. 1.x 와 같다)
      api
        .historyAdd(text, result.text, result.sourceLang || src, result.targetLang, result.engine)
        .catch(() => {});
      translatedIsNote = false;
      busy = false;
      translated = result.text;
      engineName = result.engine ? (engineNames[result.engine] ?? result.engine) : "";
      canCopy = result.text.length > 0;
      // 자동 전환으로 번역 언어가 바뀌었으면 목록에도 반영한다
      target = result.targetLang;
      const from = src === "auto" && result.sourceLang ? `${langName(result.sourceLang)}(감지)` : src === "auto" ? "자동 감지" : langName(src);
      status = `${from} → ${langName(result.targetLang)}${note}`;
      if (config.CopyTranslation) await copy(gen);
      if (gen !== generation) return;
      armAutoClose();
    } catch (e) {
      if (gen !== generation) return;
      status = "번역 실패: " + errorText(e);
      showNote("번역 실패: " + errorText(e));
    }
  }

  /** 번역문을 복사한다. gen 을 주면 그 사이 새 요청이 시작됐을 때 상태 글을 바꾸지 않는다 */
  async function copy(gen = generation) {
    if (translatedIsNote || translated.length === 0) return;
    try {
      await writeText(translated);
      if (gen !== generation) return;
      status = "번역문을 복사했습니다.";
    } catch (e) {
      if (gen !== generation) return;
      status = "복사 실패: " + errorText(e);
    }
  }

  // ---- 읽어 주기(운영체제 음성) ----

  function findVoice(language: string): SpeechSynthesisVoice | undefined {
    const voices = speechSynthesis.getVoices();
    const primary = language.split("-")[0].toLowerCase();
    return (
      voices.find((v) => v.lang.toLowerCase() === language.toLowerCase()) ??
      voices.find((v) => v.lang.split("-")[0].toLowerCase() === primary)
    );
  }

  function speak() {
    const text = translated.trim();
    if (!text || translatedIsNote || typeof speechSynthesis === "undefined") return;
    speechSynthesis.cancel();
    const voice = findVoice(target);
    if (!voice) {
      status = `${langName(target)} 읽기 음성이 없습니다 (운영체제 설정 → 음성)`;
      return;
    }
    const u = new SpeechSynthesisUtterance(text);
    u.voice = voice;
    u.lang = voice.lang;
    speechSynthesis.speak(u);
  }

  // ---- 닫기·자동 닫힘 ----

  /** expected 를 주면(Alt+F4 등 Rust 의 닫기 요청) 그 일이 아직 지금 일일 때만 닫는다(그 사이 들어온 새 일을 닫지 않게) */
  async function close(expected?: number | null) {
    const closing = job?.id ?? null;
    if (expected !== undefined && expected !== closing) return;
    // 이 일의 결과는 지금부터 반영하지 않는다(닫는 사이 번역이 끝나도 기록·복사하지 않게). 새 일은 번호가 달라 영향 없다
    closingId = closing;
    // 막 바꾼 크기·위치가 저장을 기다리는 중이면 닫기 전에 저장하고, 이미 저장하는 중이면 끝나기를 기다린다
    // (1.x 는 조작이 끝날 때 바로 저장했다)
    if (saveScheduled) {
      clearTimeout(resizeTimer);
      saveWindowSize();
    }
    // 차례로 이어 둔 저장이 모두 끝나기를 기다린다
    if (saving) await saving;
    // 숨기기·닫기는 Rust 가 놓기와 같은 잠금 안에서 한다("같은 창에 계속 표시"면 숨기고 아니면 닫는다).
    // 그 사이 새 일이 들어왔으면 Rust 가 하지 않고 false 를 돌려준다(새 일의 창을 숨기지 않게)
    const closed = await api.resultClose(closing).catch(() => false);
    if (!closed && closingId === closing && (job?.id ?? null) === closing) {
      // 닫지 못했고 아직 같은 일이면 다시 반영할 수 있게 표시를 푼다
      closingId = null;
    }
    if (!closed || (job?.id ?? null) !== closing) return;
    generation++; // 진행 중이던 인식·번역 결과는 버린다
    autoCloseArmed = false;
    pressing = false;
    selectOpen = false;
    if (typeof speechSynthesis !== "undefined") speechSynthesis.cancel();
  }

  function armAutoClose() {
    idleMs = 0;
    autoCloseArmed = true;
  }

  /** 언어 목록이 펼쳐져 있는지. 웹뷰가 :open 을 알면 실제 상태를, 모르면 따라간 값을 쓴다 */
  function listOpen(): boolean {
    try {
      return document.querySelector("select:open") !== null;
    } catch {
      return selectOpen;
    }
  }

  function tick() {
    if (!autoCloseArmed || !config || config.AutoCloseSeconds <= 0) return;
    // 마우스가 창 위에 있거나 누르고 있거나, 설정 창이 떠 있거나, 언어 목록을 다루는 중이면
    // 그동안은 시간을 세지 않고, 끝난 때부터 다시 잰다(1.x 와 같다)
    if (mouseInside || pressing || settingsOpen || listOpen()) {
      idleMs = 0;
      return;
    }
    idleMs += 250;
    if (idleMs >= config.AutoCloseSeconds * 1000) close();
  }

  // ---- 크기·투명도·글자 크기 저장 ----

  async function save(patch: Partial<AppConfig>) {
    try {
      // 바뀐 설정은 저장한 순서대로 오는 config-changed 이벤트로 반영한다(응답이 늦게 와 최신 값을 덮지 않게)
      await api.updateConfig(patch);
    } catch (e) {
      status = "설정 저장 실패: " + errorText(e);
    }
  }

  /**
   * 크기·위치 저장을 앞 저장 뒤에 이어 건다(겹쳐 돌면 늦게 끝난 옛 저장이 새 크기를 덮으므로 하나씩 한다).
   * 저장할 때 그때의 크기를 읽으므로 마지막 저장이 최신 크기를 남긴다. 닫기는 이어 건 끝(saving)을 기다린다
   */
  function saveWindowSize(): Promise<void> {
    const run: Promise<void> = (saving ?? Promise.resolve())
      .then(saveWindowSizeNow)
      .catch((e) => {
        status = "창 크기 저장 실패: " + errorText(e);
      })
      .finally(() => {
        if (saving === run) saving = null;
      });
    saving = run;
    return run;
  }

  /** 마우스로 바꾼 창·칸 크기를 설정에 저장해 다음 창에도 쓴다 */
  async function saveWindowSizeNow() {
    saveScheduled = false;
    if (!config || applyingSize) return;
    const inner = await win.innerSize();
    const patch: Partial<AppConfig> = {};
    // 코드로 맞춘 크기 그대로면(최소 크기에 걸려 요청과 달라진 경우 포함) 크기는 저장하지 않는다(위치는 따로 본다)
    const sizeByCode = appliedInner !== null && inner.width === appliedInner.width && inner.height === appliedInner.height;
    if (!sizeByCode) {
      const scale = await win.scaleFactor();
      const size = inner.toLogical(scale);
      const fixed = resultSize({ ...config, OriginalHeight: 0, TranslatedHeight: 0 }).height;
      const panes = Math.round(size.height) - fixed;
      const both = config.ShowOriginal && showsTranslated(config);
      patch.WindowWidth = Math.max(MIN_WIDTH, Math.round(size.width));
      // 창 세로를 바꾸면 번역 칸이 늘고 준다(한 칸만 보이면 그 칸)
      if (both) patch.TranslatedHeight = Math.max(MIN_PANE_HEIGHT, panes - config.OriginalHeight);
      else if (config.ShowOriginal) patch.OriginalHeight = Math.max(MIN_PANE_HEIGHT, panes);
      else patch.TranslatedHeight = Math.max(MIN_PANE_HEIGHT, panes);
    }
    // 위치는 사용자가 창을 옮겼을 때만 저장한다(크기만 바뀐 때 읽으면 설정 창에서 막 바꾼 위치를 옛 자리로 덮는다)
    const moved = movedByUser;
    movedByUser = false;
    if (config.PositionMode === "Custom" && moved) {
      const pos = await win.outerPosition();
      patch.PositionX = pos.x;
      patch.PositionY = pos.y;
    }
    // 위치는 견주지 않고 저장한다(macOS 는 창 API 의 픽셀과 설정의 포인트로 단위가 달라, 다른 자리도 값이 같을 수 있다)
    const changed =
      patch.PositionX !== undefined || Object.entries(patch).some(([k, v]) => config && config[k as keyof AppConfig] !== v);
    if (changed) await save(patch);
  }

  function onSplit(originalHeight: number, commit: boolean) {
    if (!config) return;
    const total = config.OriginalHeight + config.TranslatedHeight;
    const o = Math.max(MIN_PANE_HEIGHT, Math.min(originalHeight, total - MIN_PANE_HEIGHT));
    config = { ...config, OriginalHeight: o, TranslatedHeight: total - o };
    if (commit) save({ OriginalHeight: o, TranslatedHeight: total - o });
  }

  function onFontWheel(which: "original" | "translated", step: number) {
    if (!config) return;
    const key = which === "original" ? "OriginalFontSize" : "TranslatedFontSize";
    const value = Math.min(40, Math.max(6, config[key] + step));
    config = { ...config, [key]: value };
    save({ [key]: value });
  }

  // 오른쪽 클릭 메뉴는 창마다 한 번만 만들어 다시 쓴다(열 때마다 만들면 메뉴 자원이 쌓인다. 1.x 와 같다)
  const MENU_TOGGLES: [string, keyof AppConfig][] = [
    ["제목 줄 표시", "ShowTitleBar"],
    ["언어 선택 줄 표시", "ShowLanguageRow"],
    ["아래 줄 표시", "ShowBottomBar"],
    ["칸 제목 표시", "ShowCaptions"],
    ["원문 칸 표시", "ShowOriginal"],
    ["번역 칸 표시", "ShowTranslated"],
    ["번역기 이름 표시", "ShowEngine"],
    ["창 이동 손잡이 표시", "ShowDragHandle"],
  ];
  let menuPromise: Promise<{ menu: Menu; checks: CheckMenuItem[]; closeItem: MenuItem }> | null = null;

  async function buildMenu() {
    // 만들다 실패하면 그때까지 만든 메뉴 자원을 놓아준다(다시 만들 때 쌓이지 않게)
    const created: { close(): Promise<void> }[] = [];
    const keep = <T extends { close(): Promise<void> }>(item: T): T => {
      created.push(item);
      return item;
    };
    try {
      // 모두 끝난 뒤 판단한다(하나가 실패해도 나머지가 만들어진 것을 놓치지 않게)
      const settled = await Promise.allSettled(
        MENU_TOGGLES.map(([text, key]) =>
          CheckMenuItem.new({
            text,
            checked: false,
            // 누른 때의 지금 설정을 기준으로 뒤집는다
            action: async () => {
              if (!config) return;
              await save({ [key]: !config[key] });
              await applySize();
            },
          }).then(keep),
        ),
      );
      const failed = settled.find((r) => r.status === "rejected");
      if (failed) throw failed.reason;
      const checks = settled.map((r) => (r as PromiseFulfilledResult<CheckMenuItem>).value);
      const closeItem = keep(await MenuItem.new({ text: "닫기", action: () => close() }));
      const built = await Menu.new({
        items: [
          ...checks,
          keep(await PredefinedMenuItem.new({ item: "Separator" })),
          keep(await MenuItem.new({ text: "번역 복사", action: () => copy() })),
          // 좁은 창에서 아래 줄 단추가 빠져도 쓸 수 있게 메뉴에도 둔다
          keep(await MenuItem.new({ text: "읽기", action: () => speak() })),
          keep(
            await MenuItem.new({
              text: "다시 번역",
              action: () => {
                if (canRetranslate) translate(false);
              },
            }),
          ),
          keep(await MenuItem.new({ text: "설정…", action: () => api.openSettings() })),
          closeItem,
        ],
      });
      return { menu: built, checks, closeItem };
    } catch (e) {
      await Promise.allSettled(created.map((item) => item.close()));
      throw e;
    }
  }

  /** 오른쪽 클릭 메뉴. 제목 줄·아래 줄을 숨긴 상태에서도 표시 항목·설정·닫기를 쓸 수 있게 한다 */
  async function contextMenu() {
    if (!config) return;
    // 만드는 중에 다시 눌러도 같은 메뉴를 기다린다
    menuPromise ??= buildMenu();
    let menu: Awaited<ReturnType<typeof buildMenu>>;
    try {
      menu = await menuPromise;
    } catch (e) {
      // 만들지 못했으면 다음 오른쪽 클릭 때 다시 만든다
      menuPromise = null;
      status = "메뉴를 열지 못했습니다: " + errorText(e);
      return;
    }
    if (!config) return;
    const c = config;
    await Promise.all(menu.checks.map((item, i) => item.setChecked(Boolean(c[MENU_TOGGLES[i][1]]))));
    await menu.closeItem.setText(c.CloseOnEsc ? "닫기 (Esc)" : "닫기");
    await menu.menu.popup();
  }

  /** 창이 옮겨졌다. 앱이 옮긴 자리로 온 이동은 한 번씩 지우고 넘기고, 사용자가 옮긴 것만 저장한다 */
  function windowMoved(x: number, y: number, byCode: boolean) {
    const at = programMoves.findIndex(([px, py]) => px === x && py === y);
    if (at >= 0) {
      programMoves.splice(at, 1);
      return;
    }
    if (!byCode) userMoved();
  }

  /** 사용자가 옮긴 자리를 저장하게 한다("직접 지정" 위치일 때만) */
  function userMoved() {
    if (config?.PositionMode !== "Custom") return;
    movedByUser = true;
    scheduleSave();
  }

  /** 크기·위치가 더 바뀌지 않으면 저장한다 */
  function scheduleSave() {
    saveScheduled = true;
    clearTimeout(resizeTimer);
    if (!manualResizing) resizeTimer = setTimeout(saveWindowSize, 400);
  }

  function resizeStart(edge: string, e: MouseEvent) {
    if (mac) {
      resizeByPointer(edge, e as PointerEvent);
      return;
    }
    win
      .startResizeDragging(edge as Parameters<typeof win.startResizeDragging>[0])
      .catch((err) => (status = "창 크기 조절 실패: " + errorText(err)));
  }

  /** macOS 는 startResizeDragging 을 지원하지 않아, 포인터를 잡고 끄는 동안 창 크기·위치를 직접 바꾼다 */
  function resizeByPointer(edge: string, e: PointerEvent) {
    if (manualResizing) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    const id = e.pointerId;
    el.setPointerCapture(id);
    manualResizing = true;
    clearTimeout(resizeTimer);
    const jobId = lastJobId;
    // 창이 움직여도 흔들리지 않게 화면 좌표로 잰다
    const startX = e.screenX;
    const startY = e.screenY;
    let dx = 0;
    let dy = 0;
    let changed = false;
    let running = false;
    let done = false;
    const start = inOrder(() => Promise.all([win.innerSize(), win.outerPosition(), win.scaleFactor()]));
    start.catch(() => {}); // 움직이지 않고 놓으면 아무도 기다리지 않는다

    const finish = () => {
      manualResizing = false;
      if (saveScheduled) scheduleSave();
    };
    // 앞 요청이 끝난 뒤 가장 새 크기만 보낸다(움직임마다 보내면 요청이 밀린다)
    const run = async () => {
      if (running) return;
      running = true;
      try {
        const [inner, outer, scale] = await start;
        const size = inner.toLogical(scale);
        const pos = outer.toLogical(scale);
        // 끄는 사이 새 일이 들어왔으면 그 일의 크기·자리를 덮지 않게 그만둔다
        while (changed && jobId === lastJobId) {
          changed = false;
          const west = edge.includes("West");
          const north = edge.includes("North");
          const grownX = west ? -dx : edge.includes("East") ? dx : 0;
          const grownY = north ? -dy : edge.includes("South") ? dy : 0;
          const width = Math.max(MIN_WIDTH, Math.round(size.width + grownX));
          const height = Math.max(MIN_WINDOW_HEIGHT, Math.round(size.height + grownY));
          // 왼쪽·위쪽을 끌면 반대쪽 가장자리가 제자리에 있게 창을 옮긴다
          const x = west ? pos.x + size.width - width : pos.x;
          const y = north ? pos.y + size.height - height : pos.y;
          await inOrder(async () => {
            // 차례를 기다리는 사이 새 일이 들어왔을 수 있다
            if (jobId !== lastJobId) return;
            await resizeAt(new LogicalSize(width, height), new LogicalPosition(x, y));
            // 왼쪽·위쪽을 끌어 옮겨진 자리는 사용자가 옮긴 것이다
            if (x !== pos.x || y !== pos.y) userMoved();
          });
        }
      } catch (err) {
        status = "창 크기 조절 실패: " + errorText(err);
      } finally {
        running = false;
        if (done) finish();
      }
    };
    const track = (ev: PointerEvent) => {
      dx = ev.screenX - startX;
      dy = ev.screenY - startY;
      changed = true;
      run();
    };
    const move = (ev: PointerEvent) => {
      if (ev.pointerId === id) track(ev);
    };
    const end = (ev: PointerEvent) => {
      if (ev.pointerId !== id || done) return;
      done = true;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", end);
      el.removeEventListener("pointercancel", end);
      el.removeEventListener("lostpointercapture", end);
      // 누르기만 하고 놓았으면 크기를 건드리지 않는다
      if (ev.type === "pointerup" && (ev.screenX !== startX + dx || ev.screenY !== startY + dy)) track(ev);
      else if (!running) finish();
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", end);
    el.addEventListener("lostpointercapture", end);
  }

  onMount(() => {
    let disposed = false;
    const offs: Promise<() => void>[] = [];
    // 설정·설정 창 상태는 리스너를 먼저 단 뒤 조회한다. 조회하는 사이 이벤트가 왔으면 그 이벤트가 더 새 값이다
    let configEventSeen = false;
    let settingsEventSeen = false;
    (async () => {
      const jobListener = win.listen<JobInfo>("result-job", (e) => load(e.payload));
      offs.push(jobListener);
      const settingsListener = win.listen<boolean>("settings-open", (e) => {
        settingsEventSeen = true;
        settingsOpen = e.payload;
      });
      offs.push(settingsListener);
      const configListener = win.listen<AppConfig>("config-changed", (e) => {
        configEventSeen = true;
        const before = config;
        config = e.payload;
        opacity = e.payload.Opacity;
        // 모양이나 크기가 바뀌었으면 창 크기를 다시 맞춘다
        if (before && JSON.stringify(resultSize(before)) !== JSON.stringify(resultSize(e.payload))) applySize();
      });
      offs.push(configListener);
      // Alt+F4 등 창 닫기 요청도 화면의 닫기와 같은 길로 닫는다(Rust 가 창을 바로 없애지 않고 알린다)
      offs.push(win.listen<number | null>("result-close-request", (e) => close(e.payload ?? null)));
      await Promise.all([jobListener, settingsListener, configListener]);
      const [c, langs, info, app] = await Promise.all([
        api.getConfig(),
        api.languages(),
        api.translateInfo(),
        api.appInfo().catch(() => null),
      ]);
      if (disposed) return;
      mac = app?.os === "macos";
      if (!configEventSeen) {
        config = c;
        opacity = c.Opacity;
      }
      languages = langs;
      engineNames = Object.fromEntries(info.engines.map((e) => [e.code, e.name]));
      offs.push(
        win.listen<TranslateTry>("translate-try", (e) => {
          // 어느 번역기에 묻는 중인지, 앞의 번역기가 막혀 넘어온 것인지 보인다
          if (e.payload.requestId !== generation || !translatedIsNote) return;
          showNote(
            e.payload.failedName
              ? `${e.payload.failedName} 응답 없음 → ${e.payload.engineName}에 다시 물어보는 중`
              : `${e.payload.engineName}에 물어보는 중`,
            true,
          );
        }),
      );
      offs.push(win.onResized(scheduleSave));
      offs.push(
        win.onMoved((e) => {
          // 앱이 창을 놓는 중이면 답(옮긴 자리)이 온 뒤에 판단한다
          if (placing > 0) earlyMoves.push([e.payload.x, e.payload.y, movingByCode > 0]);
          else windowMoved(e.payload.x, e.payload.y, movingByCode > 0);
        }),
      );
      // 리스너를 단 뒤 지금 일을 받아 온다(그 사이 온 새 일은 번호로 걸러진다)
      const open = await api.settingsOpen().catch(() => false);
      if (!settingsEventSeen) settingsOpen = open;
      const first = await api.resultJob();
      if (first) await load(first);
    })();

    const timer = setInterval(tick, 250);
    const onDown = () => (pressing = true);
    const onUp = () => (pressing = false);
    window.addEventListener("pointerdown", onDown);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    window.addEventListener("lostpointercapture", onUp);
    window.addEventListener("blur", onUp);
    // 언어 목록이 펼쳐져 있는지 따라간다. 펼친 동안은 목록이 입력을 받으므로, 선택 칸이 받은 키·움직임은 닫힌 뒤의 것이다
    const onSelectDown = (e: PointerEvent) => {
      if (e.target instanceof HTMLSelectElement) selectOpen = !selectOpen;
    };
    const onSelectKey = (e: KeyboardEvent) => {
      if (!(e.target instanceof HTMLSelectElement)) return;
      // 스페이스·F4·Alt+화살표는 목록을 펼친다. 그 밖의 키는 닫힌 칸에서 받은 것이다
      selectOpen = e.key === " " || e.key === "F4" || (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp"));
    };
    const onSelectDone = () => (selectOpen = false);
    window.addEventListener("pointerdown", onSelectDown, true);
    window.addEventListener("keydown", onSelectKey, true);
    window.addEventListener("change", onSelectDone, true);
    window.addEventListener("focusout", onSelectDone, true);
    window.addEventListener("pointermove", onSelectDone, true);
    window.addEventListener("blur", onSelectDone);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && config?.CloseOnEsc) close();
      else if ((e.ctrlKey || (mac && e.metaKey)) && e.key === "Enter") {
        e.preventDefault();
        translate(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      disposed = true;
      clearInterval(timer);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onDown);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      window.removeEventListener("lostpointercapture", onUp);
      window.removeEventListener("blur", onUp);
      window.removeEventListener("pointerdown", onSelectDown, true);
      window.removeEventListener("keydown", onSelectKey, true);
      window.removeEventListener("change", onSelectDone, true);
      window.removeEventListener("focusout", onSelectDone, true);
      window.removeEventListener("pointermove", onSelectDone, true);
      window.removeEventListener("blur", onSelectDone);
      offs.forEach((p) => p.then((f) => f()));
    };
  });
</script>

<svelte:document onmouseenter={() => (mouseInside = true)} onmouseleave={() => (mouseInside = false)} />

{#if config}
  <ResultCard
    {config}
    {languages}
    {mac}
    {original}
    {translated}
    {translatedIsNote}
    {busy}
    {status}
    {engineName}
    {source}
    {target}
    {opacity}
    {canRetranslate}
    {canCopy}
    onSource={(code) => {
      source = code;
      recognizeAndTranslate(false);
    }}
    onTarget={(code) => {
      target = code;
      targetChosen = true;
      translate(false);
    }}
    onOriginalInput={(text) => {
      original = text;
      canRetranslate = text.trim().length > 0;
    }}
    onRetranslate={() => translate(false)}
    onSpeak={speak}
    onCopy={copy}
    onClose={close}
    onSettings={() => api.openSettings()}
    onOpacity={(value, commit) => {
      opacity = value;
      if (commit) save({ Opacity: value });
    }}
    {onSplit}
    {onFontWheel}
    onDragStart={() => win.startDragging()}
    onResizeStart={resizeStart}
    onContextMenu={contextMenu}
  />
{/if}

<style>
  :global(html),
  :global(body) {
    margin: 0;
    height: 100%;
    background: transparent;
    overflow: hidden;
  }
</style>
