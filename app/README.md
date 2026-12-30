# SnapTranslate 2.0 (Tauri)

1.x(.NET WinForms)를 Tauri 2 로 새로 만드는 중인 판입니다. 기능이 1.x 와 같아지면 2.0 으로 공개합니다.

- 화면: SvelteKit 5 + TypeScript (`src/`)
- 본체: Rust (`src-tauri/src/`)
  - `lib.rs` 트레이·단축키·시작, `flow.rs` 캡처 흐름·창 관리, `commands.rs` 화면이 부르는 명령
  - `ocr/` 글자 인식(내장 OCR, PaddleOCR, Gemini), `translate.rs` 번역기, `config.rs` 설정(1.x config.json 과 같은 형식)
- 창: `/overlay` 영역 고르기, `/result` 결과, `/settings` 설정, `/history` 번역 기록, `/notice` 알림

## 개발

```
npm install
npm run tauri dev        # 개발 실행
npm run check            # 화면 형식 점검
cd src-tauri && cargo test --lib
```

화면 없이 글자 인식·번역 경로만 확인: `snaptranslate.exe --ocr-test <PNG 폴더> <결과 파일>`
(PaddleOCR 은 `ocr-models` 폴더에 모델이 있어야 읽습니다. Windows 는 실행 파일 옆, macOS 는 아래 배포 절의 설정·모델 위치)

## 배포 (Windows)

```
npx tauri build --no-bundle
pwsh -File ..\tools\package-v2.ps1     # release\v2 에 zip
```

## 배포 (macOS)

```
rustup target add aarch64-apple-darwin
npx tauri build --target aarch64-apple-darwin --bundles app,dmg
# src-tauri/target/aarch64-apple-darwin/release/bundle 아래 macos 폴더에 .app, dmg 폴더에 .dmg
```

- 지원 범위: Apple Silicon(M1 이상), macOS 13 이상. PaddleOCR 이 쓰는 ONNX Runtime 의 미리 빌드된 Intel 용 파일이 없어 Intel Mac 은 지원하지 않습니다.
- 서명: ad-hoc 서명만 하고 Apple 공증은 받지 않습니다. 그래서 내려받은 앱은 처음에 막힙니다. 한 번 열어 본 뒤 시스템 설정 → 개인정보 보호 및 보안에서 `그래도 열기` 를 누릅니다.
- 화면 기록 권한: 시스템 설정 → 개인정보 보호 및 보안 → 화면 기록에서 SnapTranslate 를 허용하고 앱을 다시 실행합니다. 업데이트한 뒤에는 다시 허용해야 할 수 있습니다.
- 설정·모델 위치: `~/Library/Application Support/SnapTranslate` (`config.json`, `ocr-models` 등)
- 업데이트: 새 버전 알림만 띄우고 내려받기 화면을 엽니다. 자동으로 설치하지 않습니다.
- Mac 이 없으면 macOS 빌드는 GitHub Actions(`.github/workflows/build-v2.yml`)로만 확인할 수 있습니다. Windows 에서는 macOS 전용 코드가 컴파일되지 않습니다. 화면 기록 권한, 단축키, Retina 좌표 같은 실제 동작은 Mac 에서 직접 확인해야 합니다.
