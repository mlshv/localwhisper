import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef } from "react";

import type { AppState } from '../src-tauri/bindings/AppState'

type AudioStreamPayload = {
  data: number[];
  device_name: string;
  sample_rate: number;
  timestamp: number;
};

type AudioLevelPayload = {
  level: number;
  device_name: string;
};

type Store = {
  state: AppState;
  setState: (s: AppState) => void;
};

export const useAppState = create<Store>((set) => ({
  state: {
    core_state: 'Idle',
    transcription: '',
    selected_input_device: "",
    input_devices: [],
  },
  setState: (s) => set({ state: s }),
}));

export const initStateSync = async () => {
  const snapshot = await invoke<AppState>("get_state");
  console.log({snapshot})
  useAppState.getState().setState(snapshot);

  const unlisten = await listen<AppState>("state_update", (event) => {
    useAppState.getState().setState(event.payload);
  });

  return unlisten;
};

// audio streaming hooks
export function useAudioStream(
  onAudioData?: (data: AudioStreamPayload) => void
) {
  const unlistenRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    const setupListener = async () => {
      if (unlistenRef.current) {
        unlistenRef.current();
      }

      unlistenRef.current = await listen<AudioStreamPayload>(
        "audio-stream",
        (event) => {
          onAudioData?.(event.payload);
        }
      );
    };

    setupListener();

    return () => {
      if (unlistenRef.current) {
        unlistenRef.current();
      }
    };
  }, [onAudioData]);
}

export function useAudioLevel(
  onLevelUpdate?: (level: AudioLevelPayload) => void
) {
  const unlistenRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    const setupListener = async () => {
      if (unlistenRef.current) {
        unlistenRef.current();
      }

      unlistenRef.current = await listen<AudioLevelPayload>(
        "audio-level",
        (event) => {
          onLevelUpdate?.(event.payload);
        }
      );
    };

    setupListener();

    return () => {
      if (unlistenRef.current) {
        unlistenRef.current();
      }
    };
  }, [onLevelUpdate]);
}
