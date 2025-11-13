## Localwhisper (reboot) - Architecture

This document captures the target architecture for the dock-first, windowed app with long-form recording, manual transcription, system+mic capture, echo cancellation, diarization, and crash-safe recordings.

### App shell
- Regular dock app with a normal main window.
- No tray, no global shortcuts. App shows the main window on launch.

### Recording pipeline
- Inputs: microphone (CPAL) and system audio (ScreenCaptureKit on macOS, following `screenpipe`).
- Optional echo cancellation: simple adaptive NLMS using system stream as far-end reference.
- Writer: append-safe AAC ADTS container written incrementally for crash resilience. On stop/export, remux to `.m4a` for Voice Notes parity.
- Session model with sidecar JSON to track format, offsets, and resume pointers.

### Transcription pipeline
- Manual: user selects a recording; transcription runs separately from recording.
- Reuse existing VAD + segmentation + Whisper.
- Diarization: port from `huddlenote2` and embed small models under `src-tauri/resources`.

### Module layout (Rust)
- `src-tauri/src/audio/`
  - `system_capture_sc_kit.rs` (macOS ScreenCaptureKit system audio capture)
  - `aec.rs` (simple NLMS echo cancellation)
- `src-tauri/src/recorder/`
  - `file_writer.rs` (append-safe AAC ADTS writer + sidecar)
  - `remux.rs` (ADTS → M4A remux)
  - `mod.rs` (RecorderService orchestration)
- `src-tauri/src/transcription/`
  - `service.rs` (file-based transcription with progress)
- `src-tauri/src/speaker/` (ported diarization components later)

### Tests
- Each module ships with unit tests; integration tests live under `src-tauri/tests/`.
- Mac-only system-capture tests are marked `#[cfg(target_os = "macos")]` and `#[ignore]` when they require entitlements/permissions.


