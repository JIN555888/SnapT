# SnapTranslate 2.0 — Tauri 전환과 macOS 지원 작업계획서

작성일: 2026-12-30

## 1. 목표

- 1.x(.NET WinForms, Windows 전용)를 Tauri 2(Rust + SvelteKit/TypeScript)로 옮긴 2.0 판을 완성한다.
- 2.0 판이 macOS(Apple Silicon)에서도 빌드되고 동작하게 한다.
- 1.x 에 있던 기능은 2.0 에서 빠지지 않아야 하고, `config.json` 은 그대로 읽혀야 한다.

## 2. 현재 상태 (조사 결과)

조사는 읽기 전용 에이전트 5개가 나눠서 했다. 근거 줄은 조사 시점 기준이다.

| 영역 | 상태 |
|---|---|
| Tauri 판 전체 | 화면 5개와 Rust 모듈이 Windows 기준으로 거의 완성돼 있다. `TODO`·`unimplemented!` 0건. |
| Windows 빌드 | `npm ci`, `svelte-check`(오류 0), `cargo check` 통과. |
| 화면 ↔ Rust 호출 | 명령 37개가 이름까지 모두 맞는다. |
| 번역기 3종, API 키 저장 | 운영체제 공통 코드. macOS 용 수정 불필요. |
| PaddleOCR | 앱 안에서 직접 추론한다. 모델 파일은 운영체제 공통. Apple Silicon 은 그대로 쓸 수 있다. |
| macOS 분기 | 저장 경로, 기본 단축키(Cmd+Shift+2), Dock 숨김, 로그인 시 실행은 이미 들어 있다. |
| CI | `build-v2.yml` 에 macOS 빌드 잡이 이미 있다. 실제 성공 여부는 미확인. |

### macOS 에서 고쳐야 하는 것

| 순위 | 문제 | 근거 |
|---|---|---|
| 1 | Retina 화면에서 영역 선택이 틀린 자리를 잘라 낸다. 캡처 라이브러리는 모니터 위치·크기를 포인트로 주는데 앱은 물리 픽셀로 가정한다. | `capture.rs:51-59`, `flow.rs:224-231, 272-276` |
| 2 | 화면 기록 권한을 확인·요청·안내하는 코드가 없다. | 소스 전체 검색 0건 |
| 3 | macOS 내장 글자 인식(Apple Vision)이 빈 껍데기다. PaddleOCR 은 한글·태국어를 읽지 못하므로 이 두 언어를 맡을 엔진이 없다. | `ocr/system.rs:126-149`, `ocr/mod.rs:303-306` |
| 4 | "쓰던 프로그램의 포커스 유지"가 macOS 에서 빈 동작이다. 선택 창이 메뉴 막대·Dock·전체 화면 앱 위에 뜨지 않을 수 있다. | `flow.rs:88, 108-109` |
| 5 | 결과 창 가장자리 끌기 크기 조절이 macOS 에서 항상 실패한다. | `result/+page.svelte:674` |
| 6 | 번들 설정에 macOS 항목(서명, 최소 버전, `Info.plist`)이 없다. | `tauri.conf.json:21-35` |
| 7 | 단축키 표기·문구·기본 글꼴이 Windows 기준이다. | `hotkey.ts`, `BehaviorPage.svelte`, `defaults.ts:52` |

## 3. 결정 사항

사용자가 정한 것:

- 기본 글자 인식 엔진은 운영체제와 관계없이 PaddleOCR 이다(2026-12-30). 이미 저장된 설정은 바꾸지 않는다.
- git·gh 명령은 사용자가 직접 실행한다. 커밋·PR 에 AI 도구 표시를 넣지 않는다.

기본안으로 진행하는 것(바꾸려면 말해 주면 된다):

| 항목 | 기본안 | 이유 |
|---|---|---|
| Intel Mac | 지원하지 않음(Apple Silicon 만) | PaddleOCR 이 쓰는 ONNX Runtime 의 미리 빌드된 Intel 용 파일이 없어 직접 빌드해야 한다. |
| 서명·공증 | ad-hoc 서명. 사용자가 처음 열 때 "그래도 열기"를 눌러야 한다. | 경고 없는 배포에는 유료 Apple Developer 계정이 필요하다. |
| macOS 자동 업데이트 설치 | 하지 않음. 새 버전 알림 뒤 내려받기 화면을 연다. | 현재 코드가 이미 그렇게 동작하고, 자동 교체는 서명 방식이 정해져야 한다. |
| 최소 macOS 버전 | 13 | Apple Vision 의 한국어 인식이 이 버전부터로 추정된다. CI 결과로 확정한다. |
| 메뉴 막대 아이콘 클릭 | 지금 동작 유지(왼쪽 클릭 = 캡처, 오른쪽 클릭 = 메뉴) | 바꾸는 것은 제품 결정이라 그대로 둔다. |

## 4. 검증의 한계

개발 PC 가 Windows 뿐이다.

- Windows 빌드 통과는 macOS 전용 코드(`#[cfg(target_os = "macos")]`)가 맞다는 뜻이 아니다.
- macOS 코드는 이 PC 에서 타입 검사까지만 했다(`cargo check --lib --tests --target aarch64-apple-darwin`, 따로 받은 Rust 툴체인과 빈 파일만 만드는 C 컴파일러 대역 사용). C 코드 컴파일·링크·번들은 GitHub Actions 의 macOS 러너에서 처음 확인된다.
- 실제 동작(화면 기록 권한, 단축키, 메뉴 막대, Retina 좌표, 창 포커스)은 Mac 실기에서만 확인할 수 있다. 6장의 확인표를 쓴다.

## 5. 작업 분담

파일이 겹치지 않게 6개로 나눠 동시에 진행한다. 서로 맞춰야 하는 약속은 아래 "공통 약속"에 적는다.

| 담당 | 범위 | 파일 |
|---|---|---|
| A. Rust 코어 | 좌표를 포인트 기준으로 통일, 화면 기록 권한 확인·요청, 창 단계·Spaces·비활성 표시, 다시 열기(Reopen) 처리, 메뉴 막대 아이콘, 기본 글꼴, macOS 에서 못 쓰는 단축키 거르기 | `src/capture.rs`, `src/flow.rs`, `src/lib.rs`, `src/commands.rs`, `src/config.rs`, `src/hotkey.rs`, `src/macos.rs`(신규) |
| B. 내장 글자 인식 | Apple Vision 구현, 언어 묶기, 좌표 뒤집기 | `src/ocr/system.rs`, `src/ocr/mod.rs` |
| C. 결과 창 | 크기 조절 실패 처리, Cmd+Enter, Cmd+휠, 글자 선택 방지 | `src/routes/result/+page.svelte`, `src/lib/ResultCard.svelte` |
| D. 단축키·작은 화면 | Mac 단축키 표기, 못 쓰는 키 거르기, 선택 화면·기록·알림 화면 정리 | `settings/hotkey.ts`, `settings/HotkeyBox.svelte`, `routes/overlay`, `routes/history`, `routes/notice`, `settings/TranslatorPage.svelte`, `settings/ColorField.svelte` |
| E. 설정 화면 | 기본값·글꼴, 내장 인식 표시, 화면 기록 권한 안내, macOS 문구 | `routes/settings/+page.svelte`, `lib/api.ts`, `settings/defaults.ts`, `settings/TextPage.svelte`, `settings/OcrPage.svelte`, `settings/AboutPage.svelte`, `settings/BehaviorPage.svelte` |
| F. 빌드·배포 | 번들 설정, `Info.plist`, 워크플로 보강, 1.x 릴리스 워크플로의 태그 제외, 문서 | `tauri.conf.json`, `Info.plist`(신규), `.github/workflows/build-v2.yml`, `.github/workflows/release.yml`, `app/README.md` |

`Cargo.toml` 의 macOS 의존성은 미리 넣어 두었다. 담당자는 `Cargo.toml` 을 고치지 않는다.

### 공통 약속

- 파일은 BOM 없는 UTF-8 이다. 줄바꿈은 파일마다 다르다(대부분 LF, `commands.rs`·`api.ts`·`HotkeyBox.svelte`·`settings/+page.svelte`·`overlay/+page.svelte` 등은 CRLF). 파일별 원래 줄바꿈을 그대로 유지한다.
- 좌표: 화면(overlay)이 주고받는 영역 좌표는 "캡처 그림의 픽셀" 기준이다. 포인트 ↔ 픽셀 변환은 Rust 가 한 곳에서 한다. 화면 쪽에서 보정하지 않는다.
- 화면 기록 권한 명령(Rust 가 만들고 설정 화면이 부른다):
  - `screen_access` → `{ needed: boolean, granted: boolean }`. macOS 가 아니면 `needed=false, granted=true`.
  - `screen_access_request` → 처음이면 OS 허용 창을 띄우고, 시스템 설정의 화면 기록 항목을 연다.
- 기본 글꼴: Windows `맑은 고딕`, macOS `Apple SD Gothic Neo`, 그 밖 `Noto Sans CJK KR`. `config.rs` 와 `defaults.ts` 가 같은 값을 쓴다.
- 기본 글자 인식 엔진: 모든 운영체제에서 `paddle`.
- 설정 값 `"windows"` 는 "시스템 내장 인식"이라는 뜻의 호환 값이다. 이름을 바꾸지 않는다. macOS 에서는 Apple Vision 을 가리킨다.
- 단축키 저장 형식(`Cmd+Shift+2`, `Oemtilde` 등)은 바꾸지 않는다. 표시만 바꾼다.

## 6. 진행 순서

1. 구현(담당 A~F 동시 진행)
2. Windows 검증: `npm run check`, `cargo check`, `cargo test --lib`
3. 독립 검토 에이전트의 검토와 수정
4. 사용자가 브랜치를 만들고 커밋·푸시 → GitHub Actions 의 macOS 빌드 결과 확인 → 컴파일 오류 수정
5. Mac 실기 확인(아래 표)
6. 2차 작업: PaddleOCR 모델이 없을 때 첫 실행 안내, 실기 확인에서 나온 문제

### Mac 실기 확인표

| 확인할 것 | 기대 결과 |
|---|---|
| 처음 실행 | Dock 에 아이콘이 없고 메뉴 막대에 아이콘이 뜬다. |
| 화면 기록 권한이 없을 때 캡처 | 권한 안내가 뜨고 시스템 설정으로 갈 수 있다. |
| Retina 화면에서 영역 선택 | 선택 창이 화면 전체를 덮고, 고른 자리 그대로 인식된다. |
| 배율이 다른 모니터 두 대 | 각 모니터에서 고른 자리 그대로 인식된다. |
| 같은 영역 다시 번역 | 처음 고른 자리와 같은 곳을 읽는다. |
| 전체 화면 앱 위에서 캡처 | 선택 창과 결과 창이 그 위에 뜬다. |
| 포커스 유지 켬 | 결과 창이 떠도 쓰던 앱이 키 입력을 계속 받는다. |
| 결과 창 | 이동, 크기 조절, Cmd+Enter 다시 번역, Cmd+휠 글자 크기가 된다. |
| 글자 인식 | PaddleOCR(영어·일본어·중국어), 내장 인식(한국어), Gemini 가 각각 읽는다. |
| 단축키 설정 | Cmd·Option 조합이 Mac 표기로 보이고 등록된다. |
| 로그인 시 실행 | 켜면 다음 로그인 때 실행된다. |
| 새 버전 알림 | 누르면 내려받기 화면이 열린다. |
| 결과 창 단추 | 앱이 비활성 상태여도 한 번 눌러 동작한다. |
| 결과 창을 눌렀다가 닫기 | 쓰던 앱에 바로 글자가 입력된다. 결과 창이 떠 있는 동안 다른 앱으로 옮겼으면 그 앱으로 돌아간다. |
| 설정·기록 창을 닫기 | 쓰던 앱으로 포커스가 돌아가는지 본다(처리하지 않은 부분). |
| 결과 창 크기 조절 | 아래쪽·오른쪽을 끌 때 위쪽이 고정되고 깜빡임이 거슬리지 않는다. 끄는 중 Esc 로 창을 숨겨도 이후 크기 조절·자동 저장이 된다. |
| 위치 "직접 지정" | 창을 옮기면 다음 창이 같은 자리에 뜬다. 아래쪽만 끌어 크기를 바꾸면 저장된 자리가 그대로다. |
| 자동 닫힘 | 포커스 없는 결과 창 위에 마우스를 올리면 자동 닫힘이 멈춘다. |
| "모두 추출" 방식 | 일본어와 영어가 섞인 화면에서 영어 낱말 사이 공백이 남는다. |
| 단축키 오류 안내 | 같은 단축키를 두 곳에 넣고 저장하면 Mac 표기로 안내된다. |

## 6-1. 구현·검토 결과 (2026-12-30)

- 구현: 담당 A~F 완료.
- 검증: `npm run check` 오류 0, Windows `cargo check` 통과, `cargo test --lib` 65개 통과, macOS 대상 타입 검사 오류 0.
- 독립 검토: 세 영역(Rust 코어, 내장 글자 인식, 화면·빌드 설정) 각 2라운드, 모두 머지 가능 판정. 1라운드 지적 10건 중 8건 수정, 2건은 그대로 둠.
  - 그대로 둔 것: `OcrEngine` 항목이 없는 옛 설정 파일도 기본값 PaddleOCR 을 따른다. "이 PC 의" 문구를 "이 컴퓨터의"로 통일했다.
  - 2라운드에서 나온 낮은 지적 1건도 그대로 둠: "모두 추출" 방식에서 숫자만 있는 줄이 있으면 일본어 줄 사이에 공백이 하나 들어간다(여러 엔진을 쓸 때의 기존 규칙과 같다).
- 동작 검증: 하지 않음(앱 실행 없음, Mac 없음).

남긴 것:

- 메뉴 막대 템플릿 아이콘. 지금 아이콘은 채워진 컬러 사각형이라 템플릿으로 쓰면 단색 덩어리가 된다. 배경이 투명한 단색 아이콘 파일이 필요하다.
- 업데이트 확인 주소. `app_info.rs` 가 `JIN555888/SnapTranslate` 를 가리킨다. 저장소가 새로 만든 것이면 바꿔야 한다.
- PaddleOCR 모델이 없을 때의 첫 실행 안내.
- 범위 밖 기존 결함: Linux(X11) 배율 2배에서 선택 창이 화면의 1/4 만 덮는다. PaddleOCR 과 내장 엔진을 함께 쓸 때 내장 쪽 오류가 PaddleOCR 결과까지 버린다.

## 7. 남은 위험

- macOS 전용 코드는 CI 에서 처음 컴파일된다. 첫 실행에서 컴파일 오류가 나올 수 있다.
- 세 운영체제 빌드가 모두 성공해야 미리보기 릴리스가 만들어진다. macOS 가 실패하면 Windows 미리보기도 나가지 않는다.
- ad-hoc 서명은 빌드마다 서명 식별이 달라져, 업데이트 뒤 화면 기록 권한을 다시 허용해야 할 수 있다(추정).
- 화면 캡처 라이브러리가 쓰는 macOS API 가 최신 macOS 에서 어떻게 동작하는지는 실기에서만 알 수 있다.
