import { useEffect, useState } from 'react';
import { initStateSync, useAppState } from '../state';
import { invoke } from '@tauri-apps/api/core';

function App() {
	const { state, setState } = useAppState();
	const [isDownloading, setIsDownloading] = useState(false);

	useEffect(() => {
		if (state.whisper_model_download_progress === 100) {
			setIsDownloading(false);
		}
	}, [state.whisper_model_download_progress]);

	useEffect(() => {
		const unlisten = initStateSync();

		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	return (
		<main className="h-full center p-4">
			{isDownloading ? (
				<div>⏳ Downloading transcription AI model... {state.whisper_model_download_progress}%</div>
			) : (
				<>
					{state.is_whisper_model_downloaded ? (
						<div>✅ Transcription AI model is downloaded</div>
					) : (
						<div className="flex flex-col gap-2">
							<div>
								❌ Transcription AI model is not downloaded{' '}
								<button
									type="button"
									className="border border-solid px-2 ml-2"
									onClick={() => {
										invoke('download_whisper_model');
										setIsDownloading(true);
									}}
								>
									Download
								</button>
							</div>
						</div>
					)}
				</>
			)}

			{state.is_a11y_allowed ? (
				'✅ Accessibility permission is allowed'
			) : (
				<div className="flex flex-col gap-2">
					<div>
						⚠️ Accessibility permission is not allowed{' '}
						<button
							type="button"
							className="border border-solid px-2 ml-2"
							onClick={() => {
								invoke('request_a11y_permission').then((isAllowed) => {
									if (isAllowed) {
										setState({ ...state, is_a11y_allowed: true });
									}
								});
							}}
						>
							Allow
						</button>
					</div>
				</div>
			)}

			{state.is_a11y_allowed && state.is_whisper_model_downloaded && (
				<div className="mt-2">
					All good! Restart the app and press [option] + [space] to record and transcribe audio.
				</div>
			)}
		</main>
	);
}

export default App;
