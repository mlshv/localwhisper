use crate::recording_manager::RecordingManger;

pub struct Core {
    pub recording_manager: RecordingManger,
}

impl Core {
    pub fn new() -> Self {
        Self {
            recording_manager: RecordingManger::new(),
        }
    }

    pub fn start_recording(&self) {
        self.recording_manager
            .start_audio_capture(selected_input_device, stop_token, audio_sender);
    }

    pub fn stop_recording(&self) {
        self.recording_manager.stop_audio_capture();
    }
}
