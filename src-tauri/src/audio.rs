//! Cross-platform in-memory microphone capture via cpal.
//! Records mono 16 kHz 16-bit PCM WAV directly in memory (zero temp audio files on disk).
//! Manual start/stop only: never auto-terminates on silence pauses (90s+ supported).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Sample, SampleFormat};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
/// Safety cap: 15 minutes of mono 16 kHz i16 PCM (~28.8 MB max).
const MAX_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * 60 * 15;
pub const WAVEFORM_BARS: usize = 24;

#[derive(Clone)]
pub struct AudioMeter {
    rms_bits: Arc<AtomicU32>,
    waveform: Arc<Mutex<VecDeque<f32>>>,
}

impl Default for AudioMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioMeter {
    pub fn new() -> Self {
        let mut ring = VecDeque::with_capacity(WAVEFORM_BARS);
        for _ in 0..WAVEFORM_BARS {
            ring.push_back(0.0);
        }
        Self {
            rms_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            waveform: Arc::new(Mutex::new(ring)),
        }
    }

    pub fn push_level(&self, rms: f32) {
        let normalized = (rms * 5.0).clamp(0.0, 1.0);
        self.rms_bits.store(normalized.to_bits(), Ordering::Relaxed);
        if let Ok(mut ring) = self.waveform.lock() {
            if ring.len() >= WAVEFORM_BARS {
                ring.pop_front();
            }
            ring.push_back(normalized);
        }
    }

    pub fn reset(&self) {
        self.rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        if let Ok(mut ring) = self.waveform.lock() {
            ring.clear();
            for _ in 0..WAVEFORM_BARS {
                ring.push_back(0.0);
            }
        }
    }

    pub fn current_rms(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed))
    }

    pub fn snapshot_waveform(&self) -> [f32; WAVEFORM_BARS] {
        let mut out = [0.0f32; WAVEFORM_BARS];
        if let Ok(ring) = self.waveform.lock() {
            for (idx, val) in ring.iter().take(WAVEFORM_BARS).enumerate() {
                out[idx] = *val;
            }
        }
        out
    }
}

/// Lock-free, allocation-free SPSC ring buffer between the real-time cpal callback
/// and the capture drain thread.
struct SampleRing {
    buf: Box<[AtomicU32]>,
    mask: usize,
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl SampleRing {
    fn with_min_capacity(min_cap: usize) -> Self {
        let cap = min_cap.max(64).next_power_of_two();
        let buf: Box<[AtomicU32]> = (0..cap).map(|_| AtomicU32::new(0.0f32.to_bits())).collect();
        Self {
            buf,
            mask: cap - 1,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    #[inline]
    fn push(&self, sample: f32) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= self.buf.len() {
            return false;
        }
        self.buf[head & self.mask].store(sample.to_bits(), Ordering::Relaxed);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    fn drain_into(&self, dst: &mut Vec<f32>, max_samples: usize) -> Option<f32> {
        let head = self.head.load(Ordering::Acquire);
        let mut tail = self.tail.load(Ordering::Relaxed);
        let avail = head.wrapping_sub(tail);
        if avail == 0 {
            return None;
        }
        let mut sum_sq = 0.0f32;
        let mut count = 0usize;
        for _ in 0..avail {
            let sample = f32::from_bits(self.buf[tail & self.mask].load(Ordering::Relaxed));
            tail = tail.wrapping_add(1);
            if dst.len() < max_samples {
                dst.push(sample);
            }
            sum_sq += sample * sample;
            count += 1;
        }
        self.tail.store(tail, Ordering::Release);
        (count > 0).then(|| (sum_sq / count as f32).sqrt())
    }
}

pub struct RecordingResult {
    pub wav_bytes: Vec<u8>,
    pub duration_ms: u64,
    pub sample_count: usize,
}

pub struct RecordingSession {
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<thread::JoinHandle<Result<RecordingResult, String>>>,
    meter: AudioMeter,
}

impl RecordingSession {
    pub fn start(meter: AudioMeter) -> Result<Self, String> {
        meter.reset();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::clone(&stop_flag);
        let meter_worker = meter.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

        let handle = thread::Builder::new()
            .name("decibeat-audio".to_string())
            .spawn(move || capture_thread(stop_worker, meter_worker, ready_tx))
            .map_err(|err| format!("Failed to spawn audio capture thread: {err}"))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop_flag,
                join_handle: Some(handle),
                meter,
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err("Audio capture thread exited before initializing microphone".to_string())
            }
        }
    }

    pub fn stop(mut self) -> Result<RecordingResult, String> {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.meter.reset();
        match self.join_handle.take() {
            Some(handle) => handle
                .join()
                .map_err(|_| "Audio capture thread panicked".to_string())?,
            None => Err("Recording session was already stopped".to_string()),
        }
    }

    pub fn cancel(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.meter.reset();
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for RecordingSession {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

fn capture_thread(
    stop_flag: Arc<AtomicBool>,
    meter: AudioMeter,
    ready_tx: mpsc::Sender<Result<(), String>>,
) -> Result<RecordingResult, String> {
    let host = cpal::default_host();
    let device = match host.default_input_device() {
        Some(d) => d,
        None => {
            let msg = "No default microphone found. Connect a mic and try again.".to_string();
            let _ = ready_tx.send(Err(msg.clone()));
            return Err(msg);
        }
    };

    let config = match device.default_input_config() {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Failed to read microphone config: {err}");
            let _ = ready_tx.send(Err(msg.clone()));
            return Err(msg);
        }
    };

    let src_rate = config.sample_rate();
    let channels = usize::from(config.channels()).max(1);
    let max_src_samples =
        ((MAX_SAMPLES as f64) * (f64::from(src_rate) / f64::from(TARGET_SAMPLE_RATE))) as usize;
    let ring = Arc::new(SampleRing::with_min_capacity(src_rate as usize * 2));
    let mut captured_mono: Vec<f32> = Vec::with_capacity(src_rate as usize * 10);
    let error_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let err_cb = {
        let error_slot = Arc::clone(&error_slot);
        move |err| {
            eprintln!("[decibeat] Audio stream error: {err}");
            if let Ok(mut guard) = error_slot.lock() {
                if guard.is_none() {
                    *guard = Some(format!("Microphone stream error: {err}"));
                }
            }
        }
    };

    let stream_res = match config.sample_format() {
        SampleFormat::F32 => {
            let r = Arc::clone(&ring);
            device.build_input_stream(
                config.config(),
                move |data: &[f32], _| push_frames_to_ring(data, channels, &r, |s| s),
                err_cb,
                None,
            )
        }
        SampleFormat::I16 => {
            let r = Arc::clone(&ring);
            device.build_input_stream(
                config.config(),
                move |data: &[i16], _| {
                    push_frames_to_ring(data, channels, &r, |s| s.to_sample::<f32>());
                },
                err_cb,
                None,
            )
        }
        SampleFormat::U16 => {
            let r = Arc::clone(&ring);
            device.build_input_stream(
                config.config(),
                move |data: &[u16], _| {
                    push_frames_to_ring(data, channels, &r, |s| s.to_sample::<f32>());
                },
                err_cb,
                None,
            )
        }
        other => {
            let msg = format!("Unsupported microphone sample format: {other:?}");
            let _ = ready_tx.send(Err(msg.clone()));
            return Err(msg);
        }
    };

    let stream = match stream_res {
        Ok(s) => s,
        Err(err) => {
            let msg = format!("Failed to open microphone stream: {err}");
            let _ = ready_tx.send(Err(msg.clone()));
            return Err(msg);
        }
    };

    if let Err(err) = stream.play() {
        let msg = format!("Failed to start microphone capture: {err}");
        let _ = ready_tx.send(Err(msg.clone()));
        return Err(msg);
    }

    let _ = ready_tx.send(Ok(()));

    while !stop_flag.load(Ordering::Relaxed) {
        if let Some(rms) = ring.drain_into(&mut captured_mono, max_src_samples) {
            meter.push_level(rms);
        }
        thread::sleep(std::time::Duration::from_millis(25));
    }

    drop(stream);
    let _ = ring.drain_into(&mut captured_mono, max_src_samples);

    if captured_mono.is_empty() {
        if let Ok(guard) = error_slot.lock() {
            if let Some(err) = guard.as_ref() {
                return Err(err.clone());
            }
        }
        return Err(
            "No audio captured. Check microphone permissions and input device.".to_string(),
        );
    }

    let resampled = resample_linear(&captured_mono, src_rate, TARGET_SAMPLE_RATE);
    let capped_len = resampled.len().min(MAX_SAMPLES);
    let trimmed = trim_silence(&resampled[..capped_len], TARGET_SAMPLE_RATE);
    if !has_speech(trimmed, TARGET_SAMPLE_RATE) {
        return Ok(RecordingResult {
            wav_bytes: Vec::new(),
            duration_ms: 0,
            sample_count: 0,
        });
    }
    let duration_ms = ((trimmed.len() as u64) * 1000) / u64::from(TARGET_SAMPLE_RATE);
    let wav_bytes = encode_wav_i16(trimmed, TARGET_SAMPLE_RATE);

    Ok(RecordingResult {
        wav_bytes,
        duration_ms,
        sample_count: trimmed.len(),
    })
}

fn push_frames_to_ring<T: Copy>(
    data: &[T],
    channels: usize,
    ring: &SampleRing,
    to_f32: impl Fn(T) -> f32,
) {
    if data.is_empty() || channels == 0 {
        return;
    }
    let inv = 1.0 / channels as f32;
    for frame in data.chunks_exact(channels) {
        let mut mono = 0.0f32;
        for &sample in frame {
            mono += to_f32(sample);
        }
        if !ring.push(mono * inv) {
            break;
        }
    }
}

pub fn resample_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if input.is_empty() || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return input.to_vec();
    }
    let ratio = f64::from(src_rate) / f64::from(dst_rate);
    let out_len = ((input.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = (i as f64) * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let a = input[idx.min(input.len() - 1)];
        let b = input[(idx + 1).min(input.len() - 1)];
        out.push(a + (b - a) * frac);
    }
    out
}

/// Rejects pure silence, fan hum, and isolated key/mouse clicks before calling any STT API.
pub fn has_speech(samples: &[f32], sample_rate: u32) -> bool {
    let min_samples = (sample_rate as usize) / 4; // 250 ms
    if samples.len() < min_samples {
        return false;
    }
    let frame_len = ((sample_rate as usize) / 50).max(1); // 20 ms window
    let mut peak = 0.0f32;
    let mut active_frames = 0usize;
    for chunk in samples.chunks(frame_len) {
        let mut sum_sq = 0.0f32;
        for &s in chunk {
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            sum_sq += s * s;
        }
        let rms = (sum_sq / chunk.len() as f32).sqrt();
        if rms >= 0.010 {
            active_frames += 1;
        }
    }
    peak >= 0.025 && active_frames >= 3
}

/// Trims leading and trailing dead silence while preserving 120 ms pads so no syllables clip.
/// Never terminates a session mid-recording; only shrinks the uploaded WAV for lower latency.
pub fn trim_silence(samples: &[f32], sample_rate: u32) -> &[f32] {
    const THRESHOLD: f32 = 0.012;
    let pad = ((sample_rate as usize) * 120) / 1000;
    let first = samples.iter().position(|s| s.abs() >= THRESHOLD);
    let last = samples.iter().rposition(|s| s.abs() >= THRESHOLD);
    match (first, last) {
        (Some(f), Some(l)) => {
            let start = f.saturating_sub(pad);
            let end = (l + 1 + pad).min(samples.len());
            &samples[start..end]
        }
        _ => samples,
    }
}

pub fn encode_wav_i16(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * 32767.0).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a Windows recording device, does not record"]
    fn default_microphone_is_available() {
        let device = cpal::default_host()
            .default_input_device()
            .expect("no default input");
        assert!(device.default_input_config().is_ok());
    }

    #[test]
    fn encodes_valid_pcm_wav_header() {
        let wav = encode_wav_i16(&[0.0, 0.5, -0.5, 1.0], 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8);
    }

    #[test]
    fn resamples_48k_to_16k() {
        let input: Vec<f32> = (0..480).map(|i| i as f32 / 480.0).collect();
        let out = resample_linear(&input, 48_000, 16_000);
        assert_eq!(out.len(), 160);
    }

    #[test]
    fn trims_outer_silence_with_padding() {
        let mut buf = vec![0.0f32; 8_000];
        buf.extend(vec![0.25f32; 1_000]);
        buf.extend(vec![0.0f32; 8_000]);
        let trimmed = trim_silence(&buf, 16_000);
        // 120 ms pad on each side = 1920 samples each + 1000 speech = 4840 samples
        assert_eq!(trimmed.len(), 1920 + 1000 + 1920);
    }

    #[test]
    fn speech_gate_rejects_silence_and_single_clicks_but_accepts_voice() {
        assert!(!has_speech(&vec![0.0f32; 16_000], 16_000));
        assert!(!has_speech(&vec![0.004f32; 16_000], 16_000));
        let mut click = vec![0.0f32; 16_000];
        click[2_000] = 0.5;
        click[2_001] = -0.4;
        assert!(!has_speech(&click, 16_000));
        let mut voice = vec![0.0f32; 4_000];
        voice.extend(vec![0.08f32; 2_400]);
        voice.extend(vec![0.0f32; 4_000]);
        assert!(has_speech(&voice, 16_000));
    }

    #[test]
    fn spsc_ring_preserves_order_wraparound_and_bounds() {
        let ring = SampleRing::with_min_capacity(64);
        for i in 0..50 {
            assert!(ring.push(i as f32));
        }
        let mut out = Vec::new();
        assert!(ring.drain_into(&mut out, 100).is_some());
        assert_eq!(out.len(), 50);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[49], 49.0);

        out.clear();
        for i in 0..64 {
            assert!(ring.push(i as f32));
        }
        assert!(!ring.push(999.0));
        assert!(ring.drain_into(&mut out, 32).is_some());
        assert_eq!(out.len(), 32);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[31], 31.0);
        assert!(ring.drain_into(&mut out, 100).is_none());
    }
}
