//! Microphone capture, adapted from Fluent's recorder. Resamples to the
//! Whisper target rate (16 kHz) on stop. Single-channel float32.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::Stream;
use sherpa_core::audio::{resample_to_target, TARGET_SAMPLE_RATE};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

pub struct Recorder {
    samples: Arc<Mutex<Vec<f32>>>,
    stream: Mutex<Option<Stream>>,
    device_sample_rate: AtomicU32,
}

impl Recorder {
    pub fn new() -> Self {
        Self {
            samples: Arc::new(Mutex::new(Vec::with_capacity(48_000 * 10))),
            stream: Mutex::new(None),
            device_sample_rate: AtomicU32::new(TARGET_SAMPLE_RATE),
        }
    }

    pub fn start(&self) -> Result<(), String> {
        // Reset
        if let Ok(mut s) = self.samples.lock() { s.clear(); }

        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "No microphone input device available".to_string())?;
        let default_config = device
            .default_input_config()
            .map_err(|e| format!("Reading default input config failed: {e}"))?;

        let sample_rate = default_config.sample_rate().0;
        let channels = default_config.channels();
        self.device_sample_rate.store(sample_rate, Ordering::Relaxed);

        let config = cpal::StreamConfig {
            channels,
            sample_rate: cpal::SampleRate(sample_rate),
            buffer_size: cpal::BufferSize::Default,
        };

        let samples = self.samples.clone();
        let ch = channels as usize;

        let stream = device
            .build_input_stream(
                &config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    if let Ok(mut recorded) = samples.lock() {
                        if ch > 1 {
                            for frame in data.chunks(ch) {
                                recorded.push(frame[0]);
                            }
                        } else {
                            recorded.extend_from_slice(data);
                        }
                    }
                },
                |err| log::error!("Audio stream error: {err}"),
                None,
            )
            .map_err(|e| format!("build_input_stream failed: {e}"))?;

        stream.play().map_err(|e| format!("stream.play failed: {e}"))?;

        if let Ok(mut s) = self.stream.lock() {
            *s = Some(stream);
        }
        log::info!("Recorder started: {sample_rate}Hz, {channels}ch");
        Ok(())
    }

    /// Stop the stream and return the captured samples resampled to 16 kHz.
    pub fn stop(&self) -> Vec<f32> {
        if let Ok(mut s) = self.stream.lock() { *s = None; }
        let device_rate = self.device_sample_rate.load(Ordering::Relaxed);
        let raw = if let Ok(mut s) = self.samples.lock() {
            std::mem::take(&mut *s)
        } else {
            return Vec::new();
        };
        if device_rate == TARGET_SAMPLE_RATE {
            raw
        } else {
            resample_to_target(&raw, device_rate)
        }
    }
}

// SAFETY: Stream is Send but not Sync; we protect it with a Mutex.
unsafe impl Send for Recorder {}
unsafe impl Sync for Recorder {}
