use anyhow::Result;

pub trait SystemCapturer: Send {
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
}

pub fn create_system_capturer() -> Result<Box<dyn SystemCapturer>> {
    struct Impl {
        #[cfg(target_os = "macos")]
        inner: Option<tokio::task::JoinHandle<()>>,
        #[cfg(target_os = "macos")]
        stop: tokio_util::sync::CancellationToken,
    }
    impl SystemCapturer for Impl {
        fn start(&mut self) -> Result<()> {
            #[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
            {
                use tokio::sync::broadcast;
                let (tx, _rx) = broadcast::channel::<crate::audio::raw_audio::RawAudio>(8);
                let stop = self.stop.clone();
                let task = tokio::spawn(async move {
                    let devices = crate::audio::system_capture_sc_kit::list_system_audio_devices()
                        .await
                        .unwrap_or_default();
                    if let Some(name) = devices.first().cloned() {
                        let _ = crate::audio::system_capture_sc_kit::spawn_system_audio_capture_thread(
                            name,
                            tx,
                            stop,
                        )
                        .await;
                    }
                });
                self.inner = Some(task);
            }
            Ok(())
        }
        fn stop(&mut self) -> Result<()> {
            #[cfg(target_os = "macos")]
            {
                self.stop.cancel();
            }
            Ok(())
        }
    }

    Ok(Box::new(Impl {
        #[cfg(target_os = "macos")]
        inner: None,
        #[cfg(target_os = "macos")]
        stop: tokio_util::sync::CancellationToken::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn create_returns_ok() {
        assert!(create_system_capturer().is_ok());
    }
}


