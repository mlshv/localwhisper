import { useEffect } from 'react';
import { initStateSync, useAppState } from './state';

function App() {
	const { state } = useAppState();

	useEffect(() => {
		const unlisten = initStateSync();

		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	return (
		<main className="h-full flex items-center justify-center">
			Status: {state.core_state}
			{state.transcription}
		</main>
	);
}

export default App;
