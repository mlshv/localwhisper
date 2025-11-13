import { useEffect, useState } from 'react';
import { initStateSync, useAppState } from '../state';
import { invoke } from '@tauri-apps/api/core';

// Types for UI data structures
type AudioSourceInfo = {
	name: string;
	source_type: string;
	device_id?: string;
	is_default: boolean;
};

type RecordingEntry = {
	id: string;
	name: string;
	path: string;
	duration_seconds: number;
	created_at: string;
	source_type: string;
};

type AudioSourceConfig = {
	source_type: string;
	device_id?: string;
	echo_cancellation: boolean;
};

function App() {
	const { state, setState } = useAppState();
	const [isDownloading, setIsDownloading] = useState(false);
	
	// New state for Agent G features
	const [audioSources, setAudioSources] = useState<AudioSourceInfo[]>([]);
	const [recordings, setRecordings] = useState<RecordingEntry[]>([]);
	const [selectedSource, setSelectedSource] = useState<AudioSourceInfo | null>(null);
	const [isRecording, setIsRecording] = useState(false);
	const [transcriptionResults, setTranscriptionResults] = useState<{ [key: string]: string }>({});

	useEffect(() => {
		if (state.whisper_model_download_progress === 100) {
			setIsDownloading(false);
		}
	}, [state.whisper_model_download_progress]);

	useEffect(() => {
		const unlisten = initStateSync();
		
		// Load initial data
		loadAudioSources();
		loadRecordings();

		return () => {
			unlisten.then((fn) => fn());
		};
	}, []);

	const loadAudioSources = async () => {
		try {
			const result = await invoke<{ sources: AudioSourceInfo[] }>('get_available_audio_sources');
			setAudioSources(result.sources);
			if (result.sources.length > 0 && !selectedSource) {
				setSelectedSource(result.sources.find(s => s.is_default) || result.sources[0]);
			}
		} catch (error) {
			console.error('Failed to load audio sources:', error);
		}
	};

	const loadRecordings = async () => {
		try {
			const result = await invoke<{ recordings: RecordingEntry[] }>('list_recordings');
			setRecordings(result.recordings);
		} catch (error) {
			console.error('Failed to load recordings:', error);
		}
	};

	const startRecording = async () => {
		if (!selectedSource) return;
		
		try {
			const config: AudioSourceConfig = {
				source_type: selectedSource.source_type,
				device_id: selectedSource.device_id,
				echo_cancellation: selectedSource.source_type === 'system_audio',
			};
			
			const result = await invoke<{ success: boolean; recording_id: string }>('start_audio_source', { config });
			if (result.success) {
				setIsRecording(true);
			}
		} catch (error) {
			console.error('Failed to start recording:', error);
		}
	};

	const stopRecording = async () => {
		try {
			const result = await invoke<{ success: boolean; stopped_recording_id: string }>('stop_audio_source');
			if (result.success) {
				setIsRecording(false);
				loadRecordings(); // Refresh recordings list
			}
		} catch (error) {
			console.error('Failed to stop recording:', error);
		}
	};

	const transcribeRecording = async (recordingId: string) => {
		try {
			const result = await invoke<{ success: boolean; transcription_text: string; processing_time_ms: number }>('transcribe_recording', { recordingId });
			if (result.success) {
				setTranscriptionResults(prev => ({
					...prev,
					[recordingId]: result.transcription_text
				}));
			}
		} catch (error) {
			console.error('Failed to transcribe recording:', error);
		}
	};

	const exportRecording = async (recordingId: string) => {
		try {
			const exportPath = `/tmp/export_${recordingId}.m4a`;
			const result = await invoke<{ success: boolean; export_path: string; file_size_bytes: number }>('export_recording_to_m4a', { recordingId, exportPath });
			if (result.success) {
				alert(`Recording exported to: ${result.export_path} (${result.file_size_bytes} bytes)`);
			}
		} catch (error) {
			console.error('Failed to export recording:', error);
		}
	};

	const setupSection = (
		<div className="mb-6 p-4 border rounded">
			<h2 className="text-lg font-bold mb-4">Setup</h2>
			
			{isDownloading ? (
				<div className="mb-2">⏳ Downloading transcription AI model... {state.whisper_model_download_progress}%</div>
			) : (
				<>
					{state.is_whisper_model_downloaded ? (
						<div className="mb-2">✅ Transcription AI model is downloaded</div>
					) : (
						<div className="flex items-center gap-2 mb-2">
							<span>❌ Transcription AI model is not downloaded</span>
							<button
								type="button"
								className="border border-solid px-2 py-1 rounded hover:bg-gray-100"
								onClick={() => {
									invoke('download_whisper_model');
									setIsDownloading(true);
								}}
							>
								Download
							</button>
						</div>
					)}
				</>
			)}

			{state.is_a11y_allowed ? (
				<div className="mb-2">✅ Accessibility permission is allowed</div>
			) : (
				<div className="flex items-center gap-2 mb-2">
					<span>⚠️ Accessibility permission is not allowed</span>
					<button
						type="button"
						className="border border-solid px-2 py-1 rounded hover:bg-gray-100"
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
			)}
		</div>
	);

	const audioSourcesSection = (
		<div className="mb-6 p-4 border rounded">
			<h2 className="text-lg font-bold mb-4">Audio Sources</h2>
			
			<div className="mb-4">
				<label className="block text-sm font-medium mb-2">Select Source:</label>
				<select
					value={selectedSource?.name || ''}
					onChange={(e) => {
						const source = audioSources.find(s => s.name === e.target.value);
						setSelectedSource(source || null);
					}}
					className="border border-solid px-3 py-2 rounded w-full max-w-md"
				>
					{audioSources.map((source) => (
						<option key={source.name} value={source.name}>
							{source.name} ({source.source_type})
							{source.is_default ? ' - Default' : ''}
						</option>
					))}
				</select>
			</div>

			<div className="flex gap-2">
				<button
					type="button"
					disabled={!selectedSource || isRecording || !state.is_whisper_model_downloaded}
					onClick={startRecording}
					className="px-4 py-2 bg-green-500 text-white rounded hover:bg-green-600 disabled:opacity-50 disabled:cursor-not-allowed"
				>
					🎙️ Start Recording
				</button>
				<button
					type="button"
					disabled={!isRecording}
					onClick={stopRecording}
					className="px-4 py-2 bg-red-500 text-white rounded hover:bg-red-600 disabled:opacity-50 disabled:cursor-not-allowed"
				>
					⏹️ Stop Recording
				</button>
				{isRecording && <span className="self-center text-red-500">🔴 Recording...</span>}
			</div>
		</div>
	);

	const recordingsSection = (
		<div className="mb-6 p-4 border rounded">
			<h2 className="text-lg font-bold mb-4">Recordings ({recordings.length})</h2>
			
			<button
				type="button"
				onClick={loadRecordings}
				className="mb-4 px-3 py-1 border border-solid rounded hover:bg-gray-100"
			>
				🔄 Refresh
			</button>

			{recordings.length === 0 ? (
				<p className="text-gray-500">No recordings found. Start recording to create some!</p>
			) : (
				<div className="space-y-3">
					{recordings.map((recording) => (
						<div key={recording.id} className="border rounded p-3">
							<div className="flex justify-between items-start mb-2">
								<div>
									<h3 className="font-medium">{recording.name}</h3>
									<p className="text-sm text-gray-600">
										{recording.source_type} • {recording.duration_seconds.toFixed(1)}s • {new Date(recording.created_at).toLocaleString()}
									</p>
								</div>
								<div className="flex gap-2">
									<button
										type="button"
										onClick={() => transcribeRecording(recording.id)}
										className="px-2 py-1 bg-blue-500 text-white text-sm rounded hover:bg-blue-600"
									>
										📝 Transcribe
									</button>
									<button
										type="button"
										onClick={() => exportRecording(recording.id)}
										className="px-2 py-1 bg-purple-500 text-white text-sm rounded hover:bg-purple-600"
									>
										💾 Export M4A
									</button>
								</div>
							</div>
							
							{transcriptionResults[recording.id] && (
								<div className="mt-2 p-2 bg-gray-50 rounded">
									<p className="text-sm font-medium">Transcription:</p>
									<p className="text-sm">{transcriptionResults[recording.id]}</p>
								</div>
							)}
						</div>
					))}
				</div>
			)}
		</div>
	);

	return (
		<main className="h-full overflow-auto p-4">
			<h1 className="text-2xl font-bold mb-6">LocalWhisper - Audio Recording & Transcription</h1>
			
			{setupSection}
			
			{state.is_a11y_allowed && state.is_whisper_model_downloaded ? (
				<>
					{audioSourcesSection}
					{recordingsSection}
				</>
			) : (
				<div className="p-4 bg-yellow-50 border border-yellow-200 rounded">
					<p>⚠️ Please complete the setup above to access recording features.</p>
				</div>
			)}
		</main>
	);
}

export default App;
