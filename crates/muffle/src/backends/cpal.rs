//! Production output backend over cpal (WASAPI/CoreAudio incl. iOS/ALSA/AAudio).

use crate::backend::{Backend, BackendError, RenderFn};
use crate::pcm::AudioFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc;
use std::thread::JoinHandle;

pub struct CpalBackend {
    format: AudioFormat,
    stop_tx: Option<mpsc::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl CpalBackend {
    /// Open the default output device (format queried up front — the Kernel
    /// needs the rate before any voice is built).
    pub fn default_output() -> Result<Self, BackendError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| BackendError("no default output device".into()))?;
        let cfg = device
            .default_output_config()
            .map_err(|e| BackendError(e.to_string()))?;
        Ok(CpalBackend {
            format: AudioFormat {
                rate: cfg.sample_rate().0,
                channels: 2,
            },
            stop_tx: None,
            join: None,
        })
    }
}

impl Backend for CpalBackend {
    fn format(&self) -> AudioFormat {
        self.format
    }

    fn start(&mut self, mut render: RenderFn) -> Result<(), BackendError> {
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let join = std::thread::Builder::new()
            .name("muffle-cpal".into())
            .spawn(move || {
                let built = (|| -> Result<cpal::Stream, String> {
                    let host = cpal::default_host();
                    let device = host
                        .default_output_device()
                        .ok_or("no default output device")?;
                    let default = device.default_output_config().map_err(|e| e.to_string())?;
                    if default.sample_format() != cpal::SampleFormat::F32 {
                        return Err(format!(
                            "unsupported device sample format {:?} (f32 required)",
                            default.sample_format()
                        ));
                    }
                    let channels = default.channels() as usize;
                    let config: cpal::StreamConfig = default.into();
                    let mut mix: Vec<f32> = Vec::new();
                    let stream = device
                        .build_output_stream(
                            &config,
                            move |data: &mut [f32], _| {
                                let frames = data.len() / channels;
                                if channels == 2 {
                                    render(data);
                                } else {
                                    // adapt our stereo mix to the device layout
                                    if mix.len() < frames * 2 {
                                        mix.resize(frames * 2, 0.0);
                                    }
                                    render(&mut mix[..frames * 2]);
                                    for f in 0..frames {
                                        for c in 0..channels {
                                            data[f * channels + c] = mix[f * 2 + c.min(1)];
                                        }
                                    }
                                }
                            },
                            |e| eprintln!("muffle: cpal stream error: {e}"),
                            None,
                        )
                        .map_err(|e| e.to_string())?;
                    stream.play().map_err(|e| e.to_string())?;
                    Ok(stream)
                })();
                match built {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv(); // park until stop/drop
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| BackendError(e.to_string()))?;
        ready_rx
            .recv()
            .map_err(|_| BackendError("cpal thread died during start".into()))?
            .map_err(BackendError)?;
        self.stop_tx = Some(stop_tx);
        self.join = Some(join);
        Ok(())
    }

    fn stop(&mut self) {
        self.stop_tx.take(); // dropping the sender unparks the thread
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for CpalBackend {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live smoke: opens the real default device for ~100ms of silence.
    /// `#[ignore]` — run manually: cargo test -p muffle backends::cpal -- --ignored
    #[test]
    #[ignore = "opens a real audio device"]
    fn live_start_stop() {
        let mut be = CpalBackend::default_output().expect("default output");
        assert!(be.format().rate >= 8000);
        be.start(Box::new(|out| out.fill(0.0))).expect("start");
        std::thread::sleep(std::time::Duration::from_millis(100));
        be.stop();
    }
}
