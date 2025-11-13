## Agent handbook (general instructions)

Follow this doc plus your role-specific checklist in `docs/CHECKLISTS.md`. If you’re told “you’re agent C”, open the matching section and get to work.

### Agent operating protocol (MANDATORY TDD)
- Step 0: Sanity check. Run baseline tests to see current state.
  - `cargo test -p localwhisper_lib -- --nocapture`
- Step 1: RED. Before writing any implementation, ADD/MODIFY tests that express the new behavior.
  - Your new/updated tests MUST FAIL. If they pass, you didn’t write a meaningful test. Fix the test first.
  - Run: `cargo test -p localwhisper_lib -- --nocapture` and paste the failing test names in your PR description.
- Step 2: GREEN. Implement the minimal code to make ONLY your failing tests pass, without breaking existing tests.
  - Keep running `cargo test -p localwhisper_lib -- --nocapture` until all tests pass.
  - For macOS-only integration, also run ignored tests when applicable: `cargo test -p localwhisper_lib -- --ignored --nocapture`.
- Step 3: REFACTOR. Improve structure/clarity without changing behavior. Re-run all tests.
- Step 4: Deliver. In your final response message, include:
  - The exact tests you added/changed.
  - The command outputs (final green). If platform-gated tests remain ignored, state why and how to run them.

### Ground rules
- TDD: write failing tests first (red), implement to green, then refactor without changing behavior.
- Keep changes isolated. Prefer adding new modules over editing shared code. If you must change shared files (e.g., `src-tauri/src/lib.rs`, `Cargo.toml`), keep edits minimal and call them out.
- Don’t introduce heavy dependencies without approval. Prefer platform APIs (e.g., AVFoundation/ScreenCaptureKit) or existing crates in use.
- Logging: use `tracing`. Keep logs informative and rate-limited in hot paths.

### Commands
- Run all tests: `cargo test -p localwhisper_lib -- --nocapture`
- Run ignored/macOS-only tests: `cargo test -p localwhisper_lib -- --ignored --nocapture`
- Lints (Rustfmt/Clippy if configured): run before pushing.

### Directory map (backend)
- `src-tauri/src/audio/`: capture, streams, echo cancellation.
- `src-tauri/src/recorder/`: ADTS writer, remux to m4a, session metadata.
- `src-tauri/src/transcription/`: file-based transcription service.
- `src-tauri/src/speaker/`: diarization components (to be ported).
- `src-tauri/tests/`: integration tests.

### Platform notes (macOS)
- ScreenCaptureKit requires Screen Recording permission. Integration tests that hit SC Kit should be `#[ignore]` by default; document how to run them manually after granting permission in System Settings → Privacy & Security → Screen Recording.
- Entitlements and usage strings need to be present in `Info.plist` and `capabilities/default.json` (handled by Agent H).

### Test guidance
- Unit tests live next to modules (`#[cfg(test)]`) or under `src-tauri/tests/` for integration. Favor deterministic tests with synthetic signals (e.g., for AEC, diarization logic).
- For external resources (models, audio files), embed small fixtures when feasible or generate synthetic data at runtime.
- Mark platform/permission-sensitive tests with `#[cfg(target_os = "macos")]` and `#[ignore]`.
- DO NOT skip the RED phase: your first commit in a task should contain failing tests and no implementation (or minimal scaffolding). Your second commit should make them pass.

Naming tests:
- Do NOT prefix tests with `red_`. Use clear, behavior-focused names like `adts_open_and_append_is_possible`.
- The RED phase is enforced by failing assertions, not by naming.

### Deliverables for each PR
- Passing tests for the module you touched.
- Minimal doc update: if you add APIs or commands, update `docs/CHECKLISTS.md` or a module-level README.
- Short PR description: what you implemented, how to test, and any limitations.
- Include the exact test commands you ran and a short snippet of the final green output (e.g., `running 12 tests ... ok`).

### What NOT to do
- Don’t silently change shared behavior without tests.
- Don’t block other agents by large-scale refactors. If needed, propose a small preparatory PR first.
- Don’t assume interactive prompts; all commands should be non-interactive.

### Reference repos and paths
- Screenpipe (for ScreenCaptureKit patterns): `/Users/m/code/lfg/screenpipe`
- `huddlenote2` (for diarization components): `../huddlenote2`

---

## Agent roles (where to work)

### Agent A: App shell
- Files: `src-tauri/src/lib.rs`, `src-tauri/tests/app_shell.rs`
- Goal: dock app, main window on launch, remove tray/shortcuts/overlay.

### Agent B: System audio (ScreenCaptureKit)
- Files: `src-tauri/src/audio/system_capture_sc_kit.rs`, `src-tauri/src/audio/system_capture.rs`, `src-tauri/tests/system_capture.rs`
- Goal: capture system audio via SC Kit; emit `RawAudio`; permission handling.

### Agent C: Recording writer (ADTS) + remux
- Files: `src-tauri/src/recorder/{file_writer.rs,remux.rs,mod.rs}`, `src-tauri/tests/recording_writer.rs`
- Goal: append-safe AAC ADTS writer with fsync; remux to `.m4a`.

### Agent D: Echo cancellation (NLMS)
- Files: `src-tauri/src/audio/aec.rs`, `src-tauri/tests/aec.rs`
- Goal: simple far-end echo suppression with delay alignment.

### Agent E: TranscriptionService (file-based)
- Files: `src-tauri/src/transcription/service.rs`, `src-tauri/tests/transcription_service.rs`
- Goal: decode AAC → PCM; reuse VAD + segmentation + Whisper; progress + overlap cleanup.

### Agent F: Diarization
- Files: `src-tauri/src/speaker/*`, `src-tauri/resources/*`, `src-tauri/tests/diarization.rs`
- Goal: port from `huddlenote2`, embed models, label segments with speaker IDs.

### Agent G: UI + state
- Files: Tauri commands in `src-tauri/src/lib.rs`, React screens under `src/`
- Goal: source toggles, Start/Stop, recordings list, Transcribe, Export.

### Agent H: Packaging/Entitlements
- Files: `src-tauri/Info.plist`, `src-tauri/capabilities/default.json`
- Goal: ScreenCaptureKit + mic permissions; first-run UX.


