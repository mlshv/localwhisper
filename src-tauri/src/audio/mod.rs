pub mod raw_audio;
pub mod capture_thread;
pub mod stream;
pub mod device_monitor;
#[cfg(target_os = "macos")]
pub mod system_capture_sc_kit; // ScreenCaptureKit system audio capture (to be implemented)
pub mod aec; // echo cancellation (to be implemented)
pub mod system_capture; // platform-agnostic trait and factory used in tests