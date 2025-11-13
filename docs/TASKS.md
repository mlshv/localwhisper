## Task board (parallelizable bundles)

### 1) App shell refactor
- Goal: dock app, main window on launch, remove tray/shortcuts.
- Entry point: `src-tauri/src/lib.rs`.
- Tests first: `tests/app_shell.rs`.

### 2) System audio capture (SC Kit)
- Goal: implement macOS system audio via ScreenCaptureKit.
- Files: `src-tauri/src/audio/system_capture_sc_kit.rs`.
- Ref: `/Users/m/code/lfg/screenpipe`.
- Tests: `tests/system_capture.rs` (macOS-only, may be `#[ignore]`).

### 3) Echo cancellation (NLMS)
- Goal: simple far-end echo suppression.
- Files: `src-tauri/src/audio/aec.rs`.
- Tests: `tests/aec.rs` with synthetic signals.

### 4) Crash-safe recording (ADTS + remux)
- Goal: append-safe AAC ADTS recording, export to m4a.
- Files: `src-tauri/src/recorder/{file_writer.rs,remux.rs,mod.rs}`.
- Tests: `tests/recording_writer.rs`.

### 5) TranscriptionService (file-based)
- Goal: manual transcription on chosen recording.
- Files: `src-tauri/src/transcription/service.rs`.
- Tests: `tests/transcription_service.rs`.

### 6) Diarization
- Goal: speaker labels using `huddlenote2` components; models embedded.
- Files: `src-tauri/src/speaker/*`, `src-tauri/resources/*`.
- Tests: `tests/diarization.rs`.

### 7) UI wiring
- Goal: commands and basic UI to drive flows.
- Files: Tauri command impls in `src-tauri/src/lib.rs`, React screens.
- Tests: `tests/commands.rs` integration.

### 8) Packaging & entitlements
- Goal: proper macOS entitlements and UX.
- Files: `src-tauri/Info.plist`, `src-tauri/capabilities/default.json`.
- Tests: checklist + smoke run.


