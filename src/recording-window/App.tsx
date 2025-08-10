import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import { initStateSync, useAppState, useAudioLevel } from '../state';
import { AudioVisualizer } from './components/AudioVisualizer';

// import { AudioVisualizerSphere } from './components/AudioVisualizerSphere';

function App() {
	const { state } = useAppState();
	const [audioLevel, setAudioLevel] = useState(0);
	const [minAudioLevel, setMinAudioLevel] = useState(0);
	const [maxAudioLevel, setMaxAudioLevel] = useState(0);

	useAudioLevel((l) => {
		setAudioLevel(l);
		setMinAudioLevel((minAudioLevel) => Math.min(minAudioLevel, l));
		setMaxAudioLevel((maxAudioLevel) => Math.max(maxAudioLevel, l));
	});

	useEffect(() => {
		const unlisten = initStateSync();

		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	useEffect(() => {
		const handleKeyDown = (e: KeyboardEvent) => {
			if (e.metaKey && e.key === 'Enter') {
				if (state.transcription) {
					navigator.clipboard.writeText(state.transcription);
				}
				invoke('hide_recording_window_command');
			}
		};

		window.addEventListener('keydown', handleKeyDown);
		return () => window.removeEventListener('keydown', handleKeyDown);
	}, [state.transcription]);

	return (
		<main className="relative h-full center">
			<div className="absolute top-0 left-0 text-sm pl-3 pt-2">
				{state.core_state === 'Recording' && 'recording...'}
				{state.core_state === 'Transcribing' && 'transcribing...'}
				{state.core_state === 'Idle' && 'result'}
			</div>

			<div className="p-3 flex justify-center items-center h-full">
				{/* <div className="flex h-4 gap-px">
					{Array.from({ length: Math.floor(audioLevel * 100) }).map(
						(_, index) => (
							<div key={index} className="h-4 bg-green-500 w-1" />
						),
					)}
				</div>
				<div>Min: {minAudioLevel}</div>
				<div>Max: {maxAudioLevel}</div> */}
				{state.core_state === 'Idle' ? (
					<div>{state.transcription}</div>
				) : (
					<AudioVisualizer loading={state.core_state === 'Transcribing'} width={400} />
				)}
			</div>
			<div className="flex flex-col items-center justify-center">{state.transcription}</div>
		</main>
	);
}

export default App;
