//! Integration tests for ScreenCaptureKit system audio capture

#[cfg(target_os = "macos")]
#[tokio::test]
async fn sc_list_devices_returns_something_or_handles_empty() {
    let res = localwhisper_lib::system_capture_sc_kit::list_system_audio_devices().await;
    assert!(res.is_ok(), "listing devices should not error after permission");
    let devices = res.unwrap();
    assert!(!devices.is_empty(), "expected at least one ScreenCaptureKit device");
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn sc_start_and_stop_runs_without_panic() {
    use tokio_util::sync::CancellationToken;
    use tokio::sync::broadcast;

    let devices = localwhisper_lib::system_capture_sc_kit::list_system_audio_devices()
        .await
        .unwrap();
    assert!(!devices.is_empty(), "expected at least one ScreenCaptureKit device");
    let name = devices[0].clone();

    let (tx, mut rx) = broadcast::channel::<localwhisper_lib::raw_audio::RawAudio>(8);
    let stop = CancellationToken::new();
    let _ = localwhisper_lib::system_capture_sc_kit::spawn_system_audio_capture_thread(
        name,
        tx,
        stop.clone(),
    )
    .await;

    // wait for a packet or timeout
    let got = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv()).await;
    let _ = stop.cancel();
    assert!(got.is_ok(), "expected to receive at least one RawAudio packet");
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn system_capturer_start_stop_ok() {
    use tokio::time::{sleep, Duration};
    let mut capturer = localwhisper_lib::system_capture::create_system_capturer()
        .expect("create capturer ok");
    capturer.start().expect("start ok");
    sleep(Duration::from_millis(300)).await;
    capturer.stop().expect("stop ok");
}


