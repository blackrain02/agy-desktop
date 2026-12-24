use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ASR_MODEL_GZ: &[u8] = include_bytes!("../assets/models/en-fa.tzf.gz");
const VAD_MODEL_GZ: &[u8] = include_bytes!("../assets/models/silero_vad.onnx.gz");
const LID_MODEL_GZ: &[u8] = include_bytes!("../assets/models/tinylid.bin.gz");

fn gunzip(compressed: &[u8], label: &str) -> Result<Vec<u8>, String> {
    let mut decoder = flate2::read::GzDecoder::new(compressed);
    let mut out = Vec::with_capacity(compressed.len().saturating_mul(2));
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("failed to decompress {label}: {e}"))?;
    Ok(out)
}

pub struct VoiceEngine {
    pub models: Arc<tinyasr::Models>,
    pub vad_bytes: Vec<u8>,
    lid: Mutex<Option<tinyasr::lid::Model>>,
}

impl VoiceEngine {
    pub fn detect_language(&self, samples_16k: &[f32]) -> Option<String> {
        if samples_16k.len() < 1600 {
            return None;
        }
        let mut guard = self.lid.lock().ok()?;
        if guard.is_none() {
            let bytes = gunzip(LID_MODEL_GZ, "tinylid.bin.gz").ok()?;
            let mut model = tinyasr::lid::Model::from_bytes(&bytes).ok()?;
            model.set_vad(&self.vad_bytes).ok()?;
            *guard = Some(model);
        }
        let model = guard.as_ref()?;
        let langs = self.models.langs();
        model.detect(samples_16k, &langs).map(|(lang, _p)| lang)
    }

    pub fn resolve_language(&self, samples_16k: &[f32], pref: &str) -> String {
        if pref == "en" || pref == "fa" {
            return pref.to_string();
        }
        // "auto" (or anything else): use tinylid, fall back to Persian.
        self.detect_language(samples_16k)
            .map(|l| if l == "en" { "en".to_string() } else { "fa".to_string() })
            .unwrap_or_else(|| "fa".to_string())
    }
}

/// Load the embedded en-fa tinyasr model, Silero VAD and tinylid language ID model once.
pub fn load_engine() -> Result<Arc<VoiceEngine>, String> {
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
    Ok(Arc::new(VoiceEngine {
        models: Arc::new(models),
        vad_bytes: vad,
        lid: Mutex::new(None),
    }))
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

fn words_to_string(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    let mut has_any = false;
    for word in words {
        if has_any && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
        has_any = true;
    }
    out
}

fn apply_session_events(
    events: Vec<tinyasr::Event>,
    committed: &mut String,
    partial: &mut String,
) {
    for event in events {
        match event {
            tinyasr::Event::Commit(words) => {
                if !committed.is_empty() && !words.is_empty() {
                    // tinyasr Word::join only applies inside a chunk; separate commits need a space.
                    let first = &words[0];
                    if !first.join {
                        committed.push(' ');
                    }
                }
                committed.push_str(&words_to_string(&words));
            }
            tinyasr::Event::Replace(words) => {
                *committed = words_to_string(&words);
            }
            tinyasr::Event::Partial { open, tail } => {
                let mut all = open;
                all.extend(tail);
                *partial = words_to_string(&all);
            }
            tinyasr::Event::Eou { .. } => {}
        }
    }
}

/// Live streaming worker: emits `voice/live` events with audio level + partial text while recording.
pub fn run_live_session(
    engine: Arc<VoiceEngine>,
    shared: Arc<CaptureShared>,
    language_pref: String,
    stop: Arc<AtomicBool>,
    emit: impl Fn(Value) + Send + 'static,
) {
    let mut read_offset = 0usize;
    let mut pending_raw: Vec<f32> = Vec::new();
    let mut auto_buffer: Vec<f32> = Vec::new();
    let mut session: Option<tinyasr::Session> = None;
    let mut chosen_lang: Option<String> = None;
    let mut committed = String::new();
    let mut partial = String::new();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    let mut make_session = |lang: &str| -> Option<tinyasr::Session> {
        tinyasr::Session::new(
            &engine.models,
            lang,
            tinyasr::Options {
                low_cpu: true,
                ..Default::default()
            },
        )
        .ok()
    };

    while !stop.load(Ordering::Relaxed) {
        let (new_raw, new_off) = shared.copy_from(read_offset);
        read_offset = new_off;
        if !new_raw.is_empty() {
            pending_raw.extend(new_raw);
        }
        let rate = shared.sample_rate();
        if !pending_raw.is_empty() && rate > 0 {
            let pcm = resample_to_16k(&pending_raw, rate);
            pending_raw.clear();
            if chosen_lang.is_none() {
                if language_pref == "fa" || language_pref == "en" {
                    chosen_lang = Some(language_pref.clone());
                    session = make_session(&language_pref);
                    if let Some(sess) = session.as_mut() {
                        let events = sess.push(&pcm);
                        apply_session_events(events, &mut committed, &mut partial);
                    }
                } else {
                    auto_buffer.extend_from_slice(&pcm);
                    if auto_buffer.len() >= 16_000 * 6 / 5 {
                        let lang = engine
                            .detect_language(&auto_buffer)
                            .map(|l| if l == "en" { "en".to_string() } else { "fa".to_string() })
                            .unwrap_or_else(|| "fa".to_string());
                        chosen_lang = Some(lang.clone());
                        session = make_session(&lang);
                        if let Some(sess) = session.as_mut() {
                            let events = sess.push(&auto_buffer);
                            apply_session_events(events, &mut committed, &mut partial);
                        }
                        auto_buffer.clear();
                    }
                }
            } else if let Some(sess) = session.as_mut() {
                let events = sess.push(&pcm);
                apply_session_events(events, &mut committed, &mut partial);
            }
        }
        if last_emit.elapsed() >= Duration::from_millis(140) {
            let mut text = committed.clone();
            if !partial.is_empty() {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&partial);
            }
            emit(json!({
                "type": "voice/live",
                "level": shared.level(),
                "text": text.trim(),
                "language": chosen_lang,
                "recording": true,
            }));
            last_emit = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(110));
    }
    if let Some(sess) = session.as_mut() {
        let events = sess.finish();
        apply_session_events(events, &mut committed, &mut partial);
    }
    emit(json!({"type": "voice/live", "level": 0.0, "text": "", "recording": false}));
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

pub struct CaptureShared {
    data: Mutex<Vec<f32>>,
    level: AtomicU32,
    sample_rate: AtomicU32,
    overflow: AtomicBool,
}

impl CaptureShared {
    fn new() -> Self {
        Self {
            data: Mutex::new(Vec::new()),
            level: AtomicU32::new(0),
            sample_rate: AtomicU32::new(0),
            overflow: AtomicBool::new(false),
        }
    }
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Relaxed)
    }
    pub fn overflow(&self) -> bool {
        self.overflow.load(Ordering::Relaxed)
    }
    pub fn copy_from(&self, offset: usize) -> (Vec<f32>, usize) {
        let Ok(guard) = self.data.lock() else {
            return (Vec::new(), offset);
        };
        if offset >= guard.len() {
            return (Vec::new(), guard.len());
        }
        (guard[offset..].to_vec(), guard.len())
    }
}

#[cfg(windows)]
pub use capture::Recorder;

#[cfg(windows)]
pub fn list_input_devices() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| d.description().ok().map(|desc| desc.name().to_owned()))
        .collect()
}

#[cfg(not(windows))]
pub fn list_input_devices() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
mod capture {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{ErrorKind, FromSample, I24, SampleFormat, SizedSample, StreamConfig};
    use std::sync::mpsc;
    use std::thread::{self, JoinHandle};
    use std::time::Instant;

    struct SharedState {
        capture: Arc<CaptureShared>,
        failed: Mutex<Option<String>>,
    }

    pub struct Recorder {
        stop_tx: Option<mpsc::Sender<()>>,
        join: Option<JoinHandle<Result<(Vec<f32>, u32), String>>>,
        pub started: Instant,
        pub shared: Arc<CaptureShared>,
    }

    impl Recorder {
        pub fn start(max_seconds: u32, device_name: Option<String>) -> Result<Self, String> {
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
            let (stop_tx, stop_rx) = mpsc::channel::<()>();
            let shared = Arc::new(CaptureShared::new());
            let shared_thread = shared.clone();
            let max_samples = (max_seconds.max(10) as usize) * 192_000; // upper bound; refined after rate known
            let join = thread::Builder::new()
                .name("voice-capture".into())
                .spawn(move || -> Result<(Vec<f32>, u32), String> {
                    let host = cpal::default_host();
                    let device = if let Some(wanted) = device_name.as_deref().filter(|s| !s.trim().is_empty()) {
                        let mut found = None;
                        if let Ok(devices) = host.input_devices() {
                            for d in devices {
                                if let Ok(desc) = d.description() {
                                    if desc.name() == wanted {
                                        found = Some(d);
                                        break;
                                    }
                                }
                            }
                        }
                        found.or_else(|| host.default_input_device())
                    } else {
                        host.default_input_device()
                    };
                    let device = match device {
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
                    let cap = max_samples.min((max_seconds.max(10) as usize) * rate as usize);
                    shared_thread.sample_rate.store(rate, Ordering::Relaxed);

                    let state = Arc::new(SharedState {
                        capture: shared_thread,
                        failed: Mutex::new(None),
                    });
                    let cb_state = state.clone();
                    let err_state = state.clone();
                    let stream = match build_stream(&device, config, format, channels, cb_state, cap) {
                        Ok(s) => s,
                        Err(e) => {
                            let msg = format!("Cannot open microphone: {e}");
                            let _ = ready_tx.send(Err(msg.clone()));
                            return Err(msg);
                        }
                    };
                    let stream = stream;
                    if let Err(e) = stream.play() {
                        let msg = format!("Cannot start microphone recording: {e}");
                        let _ = ready_tx.send(Err(msg.clone()));
                        return Err(msg);
                    }
                    let _ = ready_tx.send(Ok(()));
                    let _ = stop_rx.recv();
                    let _ = stream.pause();
                    drop(stream);
                    thread::sleep(Duration::from_millis(30));
                    if let Some(err) = err_state.failed.lock().ok().and_then(|mut g| g.take()) {
                        return Err(err);
                    }
                    let mut guard = state.capture.data.lock().map_err(|e| e.to_string())?;
                    Ok((std::mem::take(&mut *guard), rate))
                })
                .map_err(|e| format!("failed to spawn audio thread: {e}"))?;

            match ready_rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(())) => Ok(Self {
                    stop_tx: Some(stop_tx),
                    join: Some(join),
                    started: Instant::now(),
                    shared,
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
        state: Arc<SharedState>,
        max_samples: usize,
    ) -> Result<cpal::Stream, cpal::Error> {
        match format {
            SampleFormat::U8 => build::<u8>(device, config, channels, state, max_samples),
            SampleFormat::U16 => build::<u16>(device, config, channels, state, max_samples),
            SampleFormat::I16 => build::<i16>(device, config, channels, state, max_samples),
            SampleFormat::I24 => build::<I24>(device, config, channels, state, max_samples),
            SampleFormat::I32 => build::<i32>(device, config, channels, state, max_samples),
            SampleFormat::I64 => build::<i64>(device, config, channels, state, max_samples),
            SampleFormat::F32 => build::<f32>(device, config, channels, state, max_samples),
            SampleFormat::F64 => build::<f64>(device, config, channels, state, max_samples),
            _ => Err(ErrorKind::UnsupportedConfig.into()),
        }
    }

    fn build<T>(
        device: &cpal::Device,
        config: StreamConfig,
        channels: usize,
        state: Arc<SharedState>,
        max_samples: usize,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let err_state = state.clone();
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
                if !mono.is_empty() {
                    let sum_sq: f32 = mono.iter().map(|s| s * s).sum();
                    let rms = (sum_sq / mono.len() as f32).sqrt();
                    let level = ((rms * 5.5).powf(0.7)).clamp(0.0, 1.0);
                    state
                        .capture
                        .level
                        .store(level.to_bits(), Ordering::Relaxed);
                    if let Ok(mut guard) = state.capture.data.lock() {
                        if guard.len() < max_samples {
                            guard.extend_from_slice(&mono);
                        } else {
                            state.capture.overflow.store(true, Ordering::Relaxed);
                        }
                    }
                }
            },
            move |err| {
                if let Ok(mut g) = err_state.failed.lock() {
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
pub struct Recorder {
    pub started: Instant,
    pub shared: Arc<CaptureShared>,
}

#[cfg(not(windows))]
impl Recorder {
    pub fn start(_max_seconds: u32, _device_name: Option<String>) -> Result<Self, String> {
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
        let data_pos = bytes
            .windows(4)
            .position(|w| w == b"data")
            .expect("data chunk");
        let pcm = &bytes[data_pos + 8..];
        let samples: Vec<f32> = pcm
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect();
        let engine = load_engine().expect("load engine");
        eprintln!("model langs: {:?}", engine.models.langs());
        let preferred = std::env::var("VOICE_TEST_LANG").unwrap_or_else(|_| "auto".into());
        let lang = engine.resolve_language(&samples, &preferred);
        eprintln!("resolved lang: {lang}");
        let text = transcribe_samples(&engine.models, &samples, &lang).expect("transcribe");
        println!("TRANSCRIPT: {text}");
        assert!(!text.is_empty());
    }
}

#[cfg(test)]
mod more_tests {
    use super::resample_to_16k;

    #[test]
    fn resampling_keeps_length_and_range() {
        let input: Vec<f32> = (0..4800).map(|i| (i as f32 / 4800.0).sin()).collect();
        let out = resample_to_16k(&input, 48_000);
        assert!((out.len() as i64 - 1600).abs() <= 2);
        assert!(out.iter().all(|v| *v >= -1.0 && *v <= 1.0));
        assert!(out.iter().any(|v| v.abs() > 0.1));
    }
}
