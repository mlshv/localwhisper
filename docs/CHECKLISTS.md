## Checklists for agents

### A. App shell refactor (dock app, no tray/shortcuts)
- [ ] Tests: assert no tray, no global shortcuts, main window visible on launch.
- [ ] Remove `create_tray`, recording overlay window, and global shortcut plugin usage from `src-tauri/src/lib.rs`.
- [ ] Set activation policy to Regular and call `show_main_window` on startup.
- [ ] Update `tauri.conf.json`/entitlements if needed.

### B. System audio capture (ScreenCaptureKit)
- [ ] Tests: SC provider unit test with mocked frames; permission error path.
- [ ] Implement `src-tauri/src/audio/system_capture_sc_kit.rs` for macOS.
- [ ] Follow `/Users/m/code/lfg/screenpipe` patterns for SC setup.
- [ ] Expose a common trait to feed `RawAudio` frames to the recorder.

### C. Echo cancellation (simple NLMS)
- [ ] Tests: synthetic far-end + echo; post-AEC MSE lowered and correlation reduced.
- [ ] Implement `src-tauri/src/audio/aec.rs` with NLMS and delay estimation.
- [ ] Toggle-able via state; safe when only one stream present.

### D. Crash-safe compressed recording (AAC ADTS + remux)
- [ ] Tests: append across restarts yields valid ADTS; export remux to `.m4a` duration is correct.
- [ ] Implement `src-tauri/src/recorder/file_writer.rs` (ADTS) and `src-tauri/src/recorder/remux.rs` (M4A).
- [ ] Sidecar `.json` with offsets/format; periodic fsync.

### E. TranscriptionService (manual, file-based)
- [ ] Tests: processes a small fixture; progress events; chunk overlap without duplicate text.
- [ ] Implement `src-tauri/src/transcription/service.rs` that decodes AAC → PCM and reuses VAD + Whisper.

### F. Diarization integration
- [ ] Tests: stable speaker IDs; embedding cache reduces compute.
- [ ] Port `huddlenote2/src-tauri/src/speaker/*` and embed small models in `src-tauri/resources`.
- [ ] Wire into transcription output.

### G. UI + state wiring
- [ ] Tests: commands callable; state updates broadcast; basic flows pass.
- [ ] Add Tauri commands to start/stop sources, list recordings, transcribe file, export m4a.
- [ ] Minimal React UI to operate the flows.

### H. Packaging/entitlements
- [ ] Ensure ScreenCaptureKit entitlements and mic permission usage descriptions.
- [ ] First-run permission UX and error messaging.


