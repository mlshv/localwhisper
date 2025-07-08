use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::sleep;
use tracing::{error, info};

pub trait DeviceChangeCallback: Send + Sync {
    fn on_device_list_changed(&self, devices: Vec<String>, default_device: Option<String>);
    fn on_device_disconnected(&self, device_name: &str);
}

pub struct DeviceMonitor {
    monitor_handle: Mutex<Option<JoinHandle<()>>>,
}

impl DeviceMonitor {
    pub fn new() -> Self {
        Self {
            monitor_handle: Mutex::new(None),
        }
    }

    pub async fn start<F>(&self, callback: Arc<F>) -> Result<()>
    where
        F: DeviceChangeCallback + 'static,
    {
        // stop any existing monitor
        self.stop().await?;

        let monitor_handle = tokio::spawn(async move {
            let mut last_devices: Option<Vec<String>> = None;

            loop {
                if let Err(e) = Self::check_devices(&mut last_devices, callback.clone()).await {
                    error!("Device monitoring error: {}", e);
                }
                sleep(Duration::from_secs(2)).await;
            }
        });

        *self.monitor_handle.lock().await = Some(monitor_handle);
        info!("Device monitor started");
        Ok(())
    }

    async fn check_devices<F>(
        last_devices: &mut Option<Vec<String>>,
        callback: Arc<F>,
    ) -> Result<()>
    where
        F: DeviceChangeCallback,
    {
        let host = cpal::default_host();
        let devices = host.input_devices()?;

        let current_devices: Vec<String> = devices
            .into_iter()
            .map(|d| d.name().unwrap_or("Unknown Device".to_string()))
            .collect();

        let default_device = host
            .default_input_device()
            .map(|d| d.name().unwrap_or("Unknown Device".to_string()));

        // check if devices changed
        if last_devices.as_ref() != Some(&current_devices) {
            info!("Input devices changed: {:?}", current_devices);

            // check for disconnected devices
            if let Some(ref prev_devices) = last_devices {
                for prev_device in prev_devices {
                    if !current_devices.contains(prev_device) {
                        callback.on_device_disconnected(prev_device);
                    }
                }
            }

            callback.on_device_list_changed(current_devices.clone(), default_device);
            *last_devices = Some(current_devices);
        }

        Ok(())
    }

    pub async fn stop(&self) -> Result<()> {
        if let Some(handle) = self.monitor_handle.lock().await.take() {
            handle.abort();
            info!("Device monitor stopped");
        }
        Ok(())
    }
}

impl Drop for DeviceMonitor {
    fn drop(&mut self) {
        if let Ok(mut handle_guard) = self.monitor_handle.try_lock() {
            if let Some(handle) = handle_guard.take() {
                handle.abort();
            }
        }
    }
}
