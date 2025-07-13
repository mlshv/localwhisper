import { useEffect } from 'react';
import { initStateSync, useAppState } from '../state';

function App() {
	const { state } = useAppState();

	useEffect(() => {
		const unlisten = initStateSync();

		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	return (
		<main className="h-full center">
			<div className="text-sm pl-3 pt-2">
				{state.core_state === 'Recording' && 'recording...'}
				{state.core_state === 'Transcribing' && 'transcribing...'}
				{state.core_state === 'Idle' && 'result'}
			</div>
			<div className="flex flex-col items-center justify-center">{state.transcription}</div>
		</main>
	);
}

export default App;
