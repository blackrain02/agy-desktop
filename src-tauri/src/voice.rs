use std::io::Read;
use std::sync::Arc;

const ASR_MODEL_GZ: &[u8] = include_bytes!("../assets/models/en-fa.tzf.gz");
const VAD_MODEL_GZ: &[u8] = include_bytes!("../assets/models/silero_vad.onnx.gz");

fn gunzip(compressed: &[u8], label: &str) -> Result<Vec<u8>, String> {
    let mut decoder = flate2::read::GzDecoder::new(compressed);
    let mut out = Vec::with_capacity(compressed.len().saturating_mul(2));
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("failed to decompress {label}: {e}"))?;
    Ok(out)
}

/// Load the embedded en-fa tinyasr model and Silero VAD once (fully offline).
pub fn load_models() -> Result<Arc<tinyasr::Models>, String> {
    let asr = gunzip(ASR_MODEL_GZ, "en-fa.tzf.gz")?;
    let vad = gunzip(VAD_MODEL_GZ, "silero_vad.onnx.gz")?;
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(|e| format!("failed to load tinyasr models: {e}"))?;
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    models.set_threads(cores.saturating_sub(1).clamp(1, 4));
    Ok(Arc::new(models))
}

/// Resample mono f32 audio to the 16 kHz expected by tinyasr (windowed sinc / Lanczos).
pub fn resample_to_16k(input: &[f32], src_rate: u32) -> Vec<f32> {
    if input.is_empty() {
        return Vec::new();
    }
    if src_rate == 16_000 {
        return input.to_vec();
    }
    let src_rate = src_rate.max(1) as f64;
    let ratio = src_rate / 16_000.0;
    let out_len = ((input.len() as f64) / ratio).ceil().max(1.0) as usize;
    let cutoff = if ratio > 1.0 { 1.0 / ratio } else { 1.0 };
    let radius: isize = 8;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let center = i as f64 * ratio;
        let base = center.floor() as isize;
        let mut acc = 0.0_f64;
        let mut wsum = 0.0_f64;
        for k in -radius..=radius {
            let idx = base + k;
            if idx < 0 || idx as usize >= input.len() {
                continue;
            }
            let x = center - idx as f64;
            let a = std::f64::consts::PI * cutoff * x;
            let sinc = if x.abs() < 1e-9 {
                1.0
            } else {
                a.sin() / a
            };
            let t = x / radius as f64;
            let window = if t.abs() >= 1.0 {
                0.0
            } else if t.abs() < 1e-9 {
                1.0
            } else {
                let pt = std::f64::consts::PI * t;
                pt.sin() / pt
            };
            let w = sinc * window * cutoff;
            acc += input[idx as usize] as f64 * w;
            wsum += w;
        }
        let val = if wsum.abs() > 1e-9 {
            (acc / wsum) as f32
        } else {
            0.0
        };
        out.push(val.clamp(-1.0, 1.0));
    }
    out
}

/// Transcribe 16 kHz mono f32 samples using a loaded model.
pub fn transcribe_samples(
    models: &tinyasr::Models,
    samples_16k: &[f32],
    lang: &str,
) -> Result<String, String> {
    if samples_16k.is_empty() {
        return Ok(String::new());
    }
    let mut tr = tinyasr::Transcription::new(models, lang, tinyasr::DEFAULT_BEAM)
        .map_err(|e| format!("transcription init failed: {e}"))?;
    tr.push(samples_16k);
    tr.finish();
    let mut out = String::new();
    let mut has_any = false;
    for words in tr {
        for word in words {
            if has_any && !word.join {
                out.push(' ');
            }
            out.push_str(&word.text);
            has_any = true;
        }
    }
    Ok(out.trim().to_string())
}

#[cfg(windows)]
pub use capture::Recorder;

#[cfg(windows)]
mod capture {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{ErrorKind, FromSample, I24, SampleFormat, SizedSample, StreamConfig};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    struct SharedSamples {
        data: std::sync::Mutex<Vec<f32>>,
        failed: std::sync::Mutex<Option<String>>,
        overflow: AtomicBool,
    }

    pub struct Recorder {
        stop_tx: Option<mpsc::Sender<()>>,
        join: Option<JoinHandle<Result<(Vec<f32>, u32), String>>>,
        pub started: Instant,
    }

    impl Recorder {
        pub fn start() -> Result<Self, String> {
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
            let (stop_tx, stop_rx) = mpsc::channel::<()>();
            let join = thread::Builder::new()
                .name("voice-capture".into())
                .spawn(move || -> Result<(Vec<f32>, u32), String> {
                    let host = cpal::default_host();
                    let device = match host.default_input_device() {
                        Some(d) => d,
                        None => {
                            let msg = "No microphone input device found".to_string();
                            let _ = ready_tx.send(Err(msg.clone()));
                            return Err(msg);
                        }
                    };
                    let supported = match device.default_input_config() {
                        Ok(c) => c,
                        Err(e) => {
                            let msg = format!("Microphone configuration error: {e}");
                            let _ = ready_tx.send(Err(msg.clone()));
                            return Err(msg);
                        }
                    };
                    let format = supported.sample_format();
                    let config = supported.config();
                    let rate = config.sample_rate;
                    let channels = usize::from(config.channels);
                    if rate == 0 || channels == 0 {
                        let msg = "Microphone reported an invalid format".to_string();
                        let _ = ready_tx.send(Err(msg.clone()));
                        return Err(msg);
                    }

                    let samples = Arc::new(SharedSamples {
                        data: std::sync::Mutex::new(Vec::new()),
                        failed: std::sync::Mutex::new(None),
                        overflow: AtomicBool::new(false),
                    });
                    let cb_samples = samples.clone();
                    let err_samples = samples.clone();
                    let stream = match build_stream(&device, config, format, channels, cb_samples) {
                        Ok(s) => s,
                        Err(e) => {
                            let msg = format!("Cannot open microphone: {e}");
                            let _ = ready_tx.send(Err(msg.clone()));
                            return Err(msg);
                        }
                    };
                    let err_stream = stream;
                    if let Err(e) = err_stream.play() {
                        let msg = format!("Cannot start microphone recording: {e}");
                        let _ = ready_tx.send(Err(msg.clone()));
                        return Err(msg);
                    }
                    let _ = ready_tx.send(Ok(()));
                    let _ = stop_rx.recv();
                    let _ = err_stream.pause();
                    drop(err_stream);
                    // give the audio thread a moment to deliver the final callback
                    thread::sleep(Duration::from_millis(30));
                    if let Some(err) = err_samples.failed.lock().ok().and_then(|mut g| g.take()) {
                        return Err(err);
                    }
                    let mut guard = samples.data.lock().map_err(|e| e.to_string())?;
                    Ok((std::mem::take(&mut *guard), rate))
                })
                .map_err(|e| format!("failed to spawn audio thread: {e}"))?;

            match ready_rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(())) => Ok(Self {
                    stop_tx: Some(stop_tx),
                    join: Some(join),
                    started: Instant::now(),
                }),
                Ok(Err(e)) => {
                    let _ = stop_tx.send(());
                    let _ = join.join();
                    Err(e)
                }
                Err(e) => {
                    let _ = stop_tx.send(());
                    let _ = join.join();
                    Err(format!("microphone did not start: {e}"))
                }
            }
        }

        pub fn stop(mut self) -> Result<(Vec<f32>, u32), String> {
            if let Some(tx) = self.stop_tx.take() {
                let _ = tx.send(());
            }
            match self.join.take() {
                Some(join) => match join.join() {
                    Ok(res) => res,
                    Err(_) => Err("audio capture thread panicked".into()),
                },
                None => Err("recorder was not running".into()),
            }
        }

        pub fn cancel(mut self) {
            if let Some(tx) = self.stop_tx.take() {
                let _ = tx.send(());
            }
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    fn build_stream(
        device: &cpal::Device,
        config: StreamConfig,
        format: SampleFormat,
        channels: usize,
        samples: Arc<SharedSamples>,
    ) -> Result<cpal::Stream, cpal::Error> {
        match format {
            SampleFormat::U8 => build::<u8>(device, config, channels, samples),
            SampleFormat::U16 => build::<u16>(device, config, channels, samples),
            SampleFormat::I16 => build::<i16>(device, config, channels, samples),
            SampleFormat::I24 => build::<I24>(device, config, channels, samples),
            SampleFormat::I32 => build::<i32>(device, config, channels, samples),
            SampleFormat::I64 => build::<i64>(device, config, channels, samples),
            SampleFormat::F32 => build::<f32>(device, config, channels, samples),
            SampleFormat::F64 => build::<f64>(device, config, channels, samples),
            _ => Err(ErrorKind::UnsupportedConfig.into()),
        }
    }

    fn build<T>(
        device: &cpal::Device,
        config: StreamConfig,
        channels: usize,
        samples: Arc<SharedSamples>,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let err_samples = samples.clone();
        device.build_input_stream(
            config,
            move |data: &[T], _| {
                let mut mono = Vec::with_capacity(data.len() / channels.max(1));
                for frame in data.chunks_exact(channels) {
                    let sum: f32 = frame
                        .iter()
                        .copied()
                        .map(f32::from_sample_)
                        .filter(|s| s.is_finite())
                        .sum();
                    mono.push(sum / channels as f32);
                }
                if let Ok(mut guard) = samples.data.lock() {
                    if guard.len() < 16_000 * 120 {
                        guard.extend_from_slice(&mono);
                    } else {
                        samples.overflow.store(true, Ordering::Relaxed);
                    }
                }
            },
            move |err| {
                if let Ok(mut g) = err_samples.failed.lock() {
                    if g.is_none() {
                        *g = Some(format!("microphone error: {err}"));
                    }
                }
            },
            None,
        )
    }
}

#[cfg(not(windows))]
pub struct Recorder;

#[cfg(not(windows))]
impl Recorder {
    pub fn start() -> Result<Self, String> {
        Err("voice input is only available in the Windows app".into())
    }
    pub fn stop(self) -> Result<(Vec<f32>, u32), String> {
        Err("voice input is only available in the Windows app".into())
    }
    pub fn cancel(self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Optional integration test: VOICE_TEST_WAV=/path/to/16k-mono-pcm16.wav cargo test voice -- --ignored --nocapture
    #[test]
    #[ignore]
    fn transcribe_external_wav() {
        let path = std::env::var("VOICE_TEST_WAV").expect("VOICE_TEST_WAV env var");
        let bytes = std::fs::read(&path).expect("read wav");
        // minimal RIFF/WAVE parser: locate the "data" chunk
        let data_pos = bytes
            .windows(4)
            .position(|w| w == b"data")
            .expect("data chunk");
        let pcm = &bytes[data_pos + 8..];
        let samples: Vec<f32> = pcm
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect();
        let models = load_models().expect("load models");
        eprintln!("model langs: {:?}", models.langs());
        let lang = std::env::var("VOICE_TEST_LANG").unwrap_or_else(|_| "fa".into());
        let text = transcribe_samples(&models, &samples, &lang).expect("transcribe");
        println!("TRANSCRIPT: {text}");
        assert!(!text.is_empty());
    }
}
