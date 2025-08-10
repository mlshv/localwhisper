# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Development Commands

- `bun run dev` - Start development server (frontend only)
- `bun run build` - Build frontend for production 
- `bun run format` - Format code with Biome
- `bun run lint` - Lint and auto-fix code with Biome
- `bun tauri dev` - Start full Tauri development mode (Rust backend + frontend)
- `bun tauri build` - Build complete Tauri application for distribution
- `RUST_LOG=info bun tauri dev` - Start full Tauri development mode (Rust backend + frontend) with 'info' level logging

### cargo commands

Use cargo commands in `src-tauri` directory.

## Project Architecture

This is a **Tauri desktop application** that provides local speech-to-text transcription using Whisper models. The app runs as a background service accessible via global shortcuts.

### Core Components

**Tauri Backend (Rust):**
- `src-tauri/src/core.rs` - Central state machine managing recording/transcription workflow
- `src-tauri/src/recording_manager.rs` - Audio capture and recording coordination
- `src-tauri/src/transcription_manager.rs` - Whisper model integration for speech-to-text
- `src-tauri/src/stt/` - Speech-to-text processing modules including VAD (Voice Activity Detection)
- `src-tauri/src/audio/` - Low-level audio capture, device monitoring, and processing
- `src-tauri/src/storage_manager.rs` - Handles Whisper model downloads and local storage
- `src-tauri/src/utils/mac_integration.rs` - macOS-specific accessibility and app integration

**Frontend (React + TypeScript):**
- Dual-window architecture: main setup window (`main-window/`) and recording overlay (`recording-window/`)
- `src/state.ts` - Zustand store with Tauri backend synchronization
- `src/recording-window/components/AudioVisualizer.tsx` - Real-time audio level visualization during recording

### Key Workflows

**Initialization:**
1. Check for Whisper model download and accessibility permissions
2. Show setup window if requirements not met, otherwise run in background
3. Register global shortcuts: Alt+Space (record) and Escape (cancel)

**Recording Process:**
1. Alt+Space triggers recording start
2. Captures focused app PID for text insertion
3. Shows recording window with audio visualization
4. Alt+Space again stops recording and starts transcription
5. Results either paste to focused app or display in UI

**State Management:**
- Backend maintains CoreState (Idle/Recording/Transcribing)
- Frontend uses Zustand with real-time sync via Tauri events
- Audio level events stream from backend to frontend for visualization

### Platform Integration

- **macOS only** - Uses private APIs for accessibility and app integration
- Requires accessibility permissions for text pasting
- Runs as menu bar app (ActivationPolicy::Accessory)
- Uses Metal acceleration for Whisper model inference

### Model Management

- Downloads Whisper models from Hugging Face via `hf-hub` 
- Models stored in app data directory
- Progress tracking during download with UI updates
- ONNX-based VAD (Voice Activity Detection) for optimized processing