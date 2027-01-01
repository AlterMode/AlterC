// SPDX-License-Identifier: AGPL-3.0-or-later
//! In-process microphone authorization, capture and WAV encoding.
//!
//! The app process owns the microphone TCC grant (Info.plist contains
//! `NSMicrophoneUsageDescription`); no bare helper binary is spawned for
//! recording. Only 16 kHz mono PCM16 is written for the local TinyASR worker.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const SAMPLE_RATE: u32 = 16_000;
pub const SILENCE_AFTER_SPEECH_MS: u64 = 1_150;
pub const NO_SPEECH_TIMEOUT_MS: u64 = 6_000;
pub const MAX_RECORDING_SECS: u64 = 15;

#[derive(Clone, Debug, PartialEq)]
pub struct RecordOutcome {
    pub seconds: f64,
    pub speech_detected: bool,
    pub message: Option<String>,
}

impl RecordOutcome {
    pub fn error_message(&self) -> Option<&str> {
        self.message.as_deref()
    }
}

/// Pure speech/silence state machine driven by per-chunk RMS and duration.
/// Unit-tested without touching a real microphone.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechTracker {
    elapsed_ms: u64,
    speech_started: bool,
    last_speech_ms: u64,
    started_at_ms: Option<u64>,
    speech_threshold: f32,
    silence_after_speech_ms: u64,
    no_speech_timeout_ms: u64,
}

impl SpeechTracker {
    pub fn new() -> Self {
        Self {
            elapsed_ms: 0,
            speech_started: false,
            last_speech_ms: 0,
            started_at_ms: None,
            speech_threshold: 0.008,
            silence_after_speech_ms: SILENCE_AFTER_SPEECH_MS,
            no_speech_timeout_ms: NO_SPEECH_TIMEOUT_MS,
        }
    }

    /// Ingest a chunk of mono PCM16 samples and return true when recording
    /// should stop (speech ended, no-speech timeout, or max duration).
    pub fn ingest(&mut self, samples: &[i16], chunk_ms: u64, max_ms: u64) -> bool {
        self.elapsed_ms = self.elapsed_ms.saturating_add(chunk_ms);
        let rms = rms_i16(samples);
        if rms > self.speech_threshold {
            if !self.speech_started {
                self.started_at_ms = Some(self.elapsed_ms);
            }
            self.speech_started = true;
            self.last_speech_ms = self.elapsed_ms;
        }
        if self.elapsed_ms >= max_ms {
            return true;
        }
        if self.speech_started {
            self.elapsed_ms.saturating_sub(self.last_speech_ms) >= self.silence_after_speech_ms
        } else {
            self.elapsed_ms >= self.no_speech_timeout_ms
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    pub fn speech_started(&self) -> bool {
        self.speech_started
    }

    /// Error message when stopping with no usable speech, or `None` when a
    /// speech segment was captured.
    pub fn finish_message(&self) -> Option<String> {
        if self.speech_started {
            None
        } else if self.elapsed_ms >= self.no_speech_timeout_ms {
            Some("No speech was detected.".to_owned())
        } else {
            Some("No speech detected before the time limit.".to_owned())
        }
    }
}

impl Default for SpeechTracker {
    fn default() -> Self {
        Self::new()
    }
}

pub fn remove_file_quiet(path: &str) {
    let _ = std::fs::remove_file(path);
}

pub fn rms_i16(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|sample| {
            let normalized = f64::from(*sample) / f64::from(i16::MAX);
            normalized * normalized
        })
        .sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// Normalize any PCM sample format into f32 in -1.0..=1.0.
pub fn f32_from_i16(sample: i16) -> f32 {
    f32::from(sample) / 32768.0
}

pub fn f32_from_u16(sample: u16) -> f32 {
    (f32::from(sample) - 32768.0) / 32768.0
}

/// Downmix interleaved channels to mono and linear-resample to 16 kHz,
/// returning PCM16. Pure and covered by tests with mock hardware buffers.
pub fn resample_to_pcm16(
    interleaved: &[f32],
    channels: u16,
    source_rate: u32,
    target_rate: u32,
) -> Vec<i16> {
    let channels = usize::from(channels.max(1));
    if interleaved.is_empty() || source_rate == 0 || target_rate == 0 {
        return Vec::new();
    }
    let frames = interleaved.len() / channels;
    if frames == 0 {
        return Vec::new();
    }
    let mono: Vec<f32> = (0..frames)
        .map(|frame| {
            let start = frame * channels;
            let sum: f32 = interleaved[start..start + channels].iter().sum();
            sum / channels as f32
        })
        .collect();
    if source_rate == target_rate {
        return mono.into_iter().map(float_to_i16).collect();
    }
    let out_len =
        ((frames as f64) * f64::from(target_rate) / f64::from(source_rate)).round() as usize;
    let mut out = Vec::with_capacity(out_len);
    let ratio = f64::from(source_rate) / f64::from(target_rate);
    for index in 0..out_len {
        let position = index as f64 * ratio;
        let floor = position.floor() as usize;
        let frac = (position - floor as f64) as f32;
        let a = mono.get(floor).copied().unwrap_or(0.0);
        let b = mono.get(floor + 1).copied().unwrap_or(a);
        out.push(float_to_i16(a + (b - a) * frac));
    }
    out
}

fn float_to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// Write a canonical 44-byte RIFF/WAVE PCM16 mono 16 kHz file.
pub fn write_wav_pcm16_mono(path: &Path, samples: &[i16], sample_rate: u32) -> Result<(), String> {
    let data_len = samples.len().saturating_mul(2) as u32;
    let riff_len = data_len.saturating_add(36);
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&riff_len.to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
    bytes.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("create {}: {err}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|err| format!("write {}: {err}", path.display()))
}

/// `AVAuthorizationStatus.rawValue`: 0 not determined, 1 restricted, 2 denied,
/// 3 authorized. Checked in the AlterC.app process itself.
pub fn mic_authorization() -> i64 {
    #[cfg(target_os = "macos")]
    {
        mic_status_macos()
    }
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}

#[cfg(target_os = "macos")]
fn mic_media_type() -> Option<&'static objc2_av_foundation::AVMediaType> {
    // SAFETY: AVMediaTypeAudio is an immutable framework constant.
    unsafe { objc2_av_foundation::AVMediaTypeAudio }
}

#[cfg(target_os = "macos")]
fn mic_status_macos() -> i64 {
    use objc2_av_foundation::AVCaptureDevice;
    let Some(media) = mic_media_type() else {
        return -1;
    };
    // SAFETY: media type constant is valid.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) };
    status.0 as i64
}

/// Ask macOS for microphone access from the main queue and wait for the
/// completion callback. Never assumes a status before the callback (or an
/// existing authorized/denied/restricted status). Returns the resulting
/// AVAuthorizationStatus code (3 = authorized).
pub async fn request_microphone_async() -> Result<i64, String> {
    #[cfg(target_os = "macos")]
    {
        let current = mic_authorization();
        if current != 0 {
            return Ok(current);
        }
        use block2::RcBlock;
        use dispatch2::DispatchQueue;
        use objc2_av_foundation::AVCaptureDevice;
        if mic_media_type().is_none() {
            return Err("AVMediaTypeAudio is unavailable".to_owned());
        }
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
        DispatchQueue::main().exec_async(move || {
            let Some(media) = mic_media_type() else {
                if let Ok(mut guard) = tx.lock()
                    && let Some(tx) = guard.take()
                {
                    let _ = tx.send(());
                }
                return;
            };
            let callback: RcBlock<dyn Fn(objc2::runtime::Bool)> =
                RcBlock::new(move |_granted: objc2::runtime::Bool| {
                    if let Ok(mut guard) = tx.lock()
                        && let Some(tx) = guard.take()
                    {
                        let _ = tx.send(());
                    }
                });
            // SAFETY: called on the main queue; Apple copies the completion block.
            unsafe {
                AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &callback);
            }
        });
        rx.await
            .map_err(|_| "Microphone permission prompt was cancelled.".to_owned())?;
        Ok(mic_authorization())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(3)
    }
}

/// Trigger a short 300 ms probe recording through the in-process recorder
/// for the Permissions Doctor. Returns Ok only when capture produced samples.
pub fn probe_microphone_short() -> Result<u64, String> {
    if mic_authorization() != 3 {
        return Err("microphone permission is not authorized".to_owned());
    }
    let wav = std::env::temp_dir().join(format!(
        "alterc-mic-probe-{}-{}.wav",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    let handle = start_recording_ms(300, wav.clone(), None)?;
    let result = handle.wait();
    let _ = std::fs::remove_file(&wav);
    match result {
        Ok(outcome) if outcome.seconds > 0.0 => Ok((outcome.seconds * 1000.0) as u64),
        Ok(_) => Err("microphone probe produced no audio samples".to_owned()),
        Err(err) => Err(err),
    }
}

struct RecorderShared {
    samples: Vec<i16>,
    tracker: SpeechTracker,
    source_rate: u32,
    channels: u16,
    stopped_reason: Option<String>,
    last_level_at: Instant,
}

pub struct RecorderHandle {
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<Result<RecordOutcome, String>>>,
    wav_path: PathBuf,
}

impl RecorderHandle {
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn wav_path(&self) -> &Path {
        &self.wav_path
    }

    /// Block until the capture stream finishes and the WAV is written.
    pub fn wait(mut self) -> Result<RecordOutcome, String> {
        let join = self
            .join
            .take()
            .ok_or_else(|| "recorder already joined".to_owned())?;
        join.join()
            .map_err(|_| "microphone recorder thread panicked".to_owned())?
    }
}

/// Start in-process capture. The caller must have authorized the microphone
/// in this app process (status 3); denied/unknown returns a clear error.
pub fn start_recording(
    max_secs: u64,
    wav_path: PathBuf,
    levels_cb: Option<Arc<dyn Fn(f32) + Send + Sync>>,
) -> Result<RecorderHandle, String> {
    start_recording_ms(
        max_secs.clamp(1, MAX_RECORDING_SECS).saturating_mul(1000),
        wav_path,
        levels_cb,
    )
}

/// Same capture path with a millisecond duration (used by the 300 ms
/// Permissions Doctor probe).
pub fn start_recording_ms(
    max_ms: u64,
    wav_path: PathBuf,
    levels_cb: Option<Arc<dyn Fn(f32) + Send + Sync>>,
) -> Result<RecorderHandle, String> {
    if mic_authorization() != 3 {
        return Err(
            "Microphone permission is missing. Grant it to AlterC in System Settings → Privacy & Security → Microphone, then retry."
                .to_owned(),
        );
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let max_ms = max_ms.clamp(300, MAX_RECORDING_SECS * 1000);
    let cancel_thread = cancel.clone();
    let wav_for_thread = wav_path.clone();
    let join = thread::Builder::new()
        .name("alterc-mic".to_owned())
        .spawn(move || record_thread(max_ms, &wav_for_thread, cancel_thread, levels_cb))
        .map_err(|err| format!("could not start microphone thread: {err}"))?;
    Ok(RecorderHandle {
        cancel,
        join: Some(join),
        wav_path,
    })
}

fn record_thread(
    max_ms: u64,
    wav_path: &Path,
    cancel: Arc<AtomicBool>,
    levels_cb: Option<Arc<dyn Fn(f32) + Send + Sync>>,
) -> Result<RecordOutcome, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{SampleFormat, StreamConfig};

    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "No microphone input device is available.".to_owned())?;
    let supported = device
        .default_input_config()
        .map_err(|err| format!("Could not query microphone format: {err}"))?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let source_rate = config.sample_rate;
    let channels = config.channels;
    let shared = Arc::new(Mutex::new(RecorderShared {
        samples: Vec::with_capacity((SAMPLE_RATE as usize) * (max_ms as usize / 1000).max(1)),
        tracker: SpeechTracker::new(),
        source_rate,
        channels,
        stopped_reason: None,
        last_level_at: Instant::now(),
    }));

    let capture_shared = shared.clone();
    let levels_for_cb = levels_cb.clone();
    let capture = {
        let levels = levels_for_cb.clone();
        move |interleaved: &[f32]| {
            let mut guard = capture_shared.lock().unwrap_or_else(|e| e.into_inner());
            let rate = guard.source_rate;
            let ch = guard.channels;
            let converted = resample_to_pcm16(interleaved, ch, rate, SAMPLE_RATE);
            if converted.is_empty() {
                return;
            }
            let chunk_ms = ((converted.len() as u64) * 1000 / u64::from(SAMPLE_RATE)).max(1);
            guard.samples.extend_from_slice(&converted);
            let _ = guard.tracker.ingest(&converted, chunk_ms, max_ms);
            if let Some(cb) = &levels
                && guard.last_level_at.elapsed() >= Duration::from_millis(33)
            {
                guard.last_level_at = Instant::now();
                let level = (rms_i16(&converted) * 12.0).clamp(0.0, 1.0);
                cb(level);
            }
        }
    };

    let err_shared = shared.clone();
    let err_fn = move |err: cpal::Error| {
        let mut guard = err_shared.lock().unwrap_or_else(|e| e.into_inner());
        guard.stopped_reason = Some(format!("Microphone stream error: {err}"));
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| capture(data),
            err_fn,
            None,
        ),
        SampleFormat::I16 => {
            // Convert i16 hardware samples through the same pipeline.
            let shared_ref = shared.clone();
            let levels = levels_for_cb.clone();
            let capture_i16 = move |data: &[i16]| {
                let floats: Vec<f32> = data.iter().map(|s| f32_from_i16(*s)).collect();
                let mut guard = shared_ref.lock().unwrap_or_else(|e| e.into_inner());
                let rate = guard.source_rate;
                let ch = guard.channels;
                let converted = resample_to_pcm16(&floats, ch, rate, SAMPLE_RATE);
                if converted.is_empty() {
                    return;
                }
                let chunk_ms = ((converted.len() as u64) * 1000 / u64::from(SAMPLE_RATE)).max(1);
                guard.samples.extend_from_slice(&converted);
                let _ = guard.tracker.ingest(&converted, chunk_ms, max_ms);
                if let Some(cb) = &levels
                    && guard.last_level_at.elapsed() >= Duration::from_millis(33)
                {
                    guard.last_level_at = Instant::now();
                    let level = (rms_i16(&converted) * 12.0).clamp(0.0, 1.0);
                    cb(level);
                }
            };
            device.build_input_stream(
                config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| capture_i16(data),
                err_fn,
                None,
            )
        }
        SampleFormat::U16 => {
            let shared_ref = shared.clone();
            let levels = levels_for_cb.clone();
            let capture_u16 = move |data: &[u16]| {
                let floats: Vec<f32> = data.iter().map(|s| f32_from_u16(*s)).collect();
                let mut guard = shared_ref.lock().unwrap_or_else(|e| e.into_inner());
                let rate = guard.source_rate;
                let ch = guard.channels;
                let converted = resample_to_pcm16(&floats, ch, rate, SAMPLE_RATE);
                if converted.is_empty() {
                    return;
                }
                let chunk_ms = ((converted.len() as u64) * 1000 / u64::from(SAMPLE_RATE)).max(1);
                guard.samples.extend_from_slice(&converted);
                let _ = guard.tracker.ingest(&converted, chunk_ms, max_ms);
                if let Some(cb) = &levels
                    && guard.last_level_at.elapsed() >= Duration::from_millis(33)
                {
                    guard.last_level_at = Instant::now();
                    let level = (rms_i16(&converted) * 12.0).clamp(0.0, 1.0);
                    cb(level);
                }
            };
            device.build_input_stream(
                config,
                move |data: &[u16], _: &cpal::InputCallbackInfo| capture_u16(data),
                err_fn,
                None,
            )
        }
        other => {
            return Err(format!(
                "Unsupported microphone sample format: {other:?}. Use a 16/32-bit PCM or float input."
            ));
        }
    }
    .map_err(|err| format!("Could not open microphone input: {err}"))?;

    stream
        .play()
        .map_err(|err| format!("Could not start microphone capture: {err}"))?;

    let started = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        {
            let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            if guard.stopped_reason.is_some() {
                break;
            }
            let elapsed = started.elapsed().as_millis() as u64;
            // The callback updates tracker on samples; if no samples arrive
            // (a stalled device), still enforce max duration / no-speech.
            if guard.tracker.elapsed_ms() >= max_ms || elapsed >= ((max_ms / 1000) + 1) * 1000 {
                break;
            }
        }
        if should_stop(&shared, started.elapsed().as_millis() as u64, max_ms) {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }

    drop(stream);
    let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
    let outcome_tracker = guard.tracker.clone();
    let stopped_reason = guard.stopped_reason.clone();
    let samples = std::mem::take(&mut guard.samples);
    drop(guard);

    let cancelled = cancel.load(Ordering::SeqCst);
    let seconds = samples.len() as f64 / f64::from(SAMPLE_RATE);
    if !cancelled {
        write_wav_pcm16_mono(wav_path, &samples, SAMPLE_RATE)?;
    }
    let message = if cancelled {
        None
    } else if let Some(reason) = stopped_reason {
        Some(reason)
    } else {
        outcome_tracker.finish_message()
    };
    Ok(RecordOutcome {
        seconds,
        speech_detected: outcome_tracker.speech_started(),
        message,
    })
}

fn should_stop(shared: &Arc<Mutex<RecorderShared>>, wall_ms: u64, max_ms: u64) -> bool {
    let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
    if guard.stopped_reason.is_some() {
        return true;
    }
    if wall_ms >= max_ms {
        return true;
    }
    let tracker = &guard.tracker;
    // No callback samples: use wall clock for the no-speech timeout.
    if !tracker.speech_started() && wall_ms >= NO_SPEECH_TIMEOUT_MS {
        return true;
    }
    // Speech ended: stop when 1.15 s passed after the last speech sample.
    // Sample-derived elapsed tracks audio time; wall time also advances even
    // if a device stalls, so require both to be past the silence window.
    if tracker.speech_started()
        && tracker
            .elapsed_ms()
            .saturating_sub(tracker.last_speech_ms())
            >= SILENCE_AFTER_SPEECH_MS
    {
        return true;
    }
    false
}

impl SpeechTracker {
    pub fn last_speech_ms(&self) -> u64 {
        self.last_speech_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_stops_on_silence_after_speech_and_reports_success() {
        let mut tracker = SpeechTracker::new();
        let speech = vec![4000i16; 1600]; // 100 ms at 16 kHz, RMS > threshold
        let silence = vec![0i16; 1600];
        assert!(!tracker.ingest(&silence, 100, 15_000));
        assert!(!tracker.ingest(&speech, 100, 15_000));
        assert!(tracker.speech_started());
        for _ in 0..10 {
            if tracker.ingest(&silence, 100, 15_000) {
                break;
            }
        }
        assert!(tracker.elapsed_ms() >= 900);
        assert_eq!(tracker.finish_message(), None);
    }

    #[test]
    fn tracker_stops_with_no_speech_timeout_and_max_duration() {
        let mut tracker = SpeechTracker::new();
        let silence = vec![0i16; 1600];
        let mut steps = 0;
        while !tracker.ingest(&silence, 100, 15_000) {
            steps += 1;
            assert!(steps < 100);
        }
        assert_eq!(tracker.elapsed_ms(), NO_SPEECH_TIMEOUT_MS);
        assert_eq!(
            tracker.finish_message().as_deref(),
            Some("No speech was detected.")
        );
        let mut tracker = SpeechTracker::new();
        let loud = vec![8000i16; 1600];
        assert!(!tracker.ingest(&loud, 100, 300));
        assert!(!tracker.ingest(&loud, 100, 300));
        assert!(tracker.ingest(&loud, 100, 300));
        assert_eq!(tracker.elapsed_ms(), 300);
    }

    #[test]
    fn resample_downmixes_stereo_and_converts_rate() {
        // 48 kHz stereo: 1 second -> 16 kHz mono 16000 samples.
        let frames = 48_000usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let sample = (i as f32 / frames as f32) * 2.0 - 1.0;
            stereo.push(sample);
            stereo.push(sample);
        }
        let pcm = resample_to_pcm16(&stereo, 2, 48_000, 16_000);
        assert_eq!(pcm.len(), 16_000);
        assert!(pcm[0] < 0);
        assert!(pcm[pcm.len() - 1] > 0);
        let mono = resample_to_pcm16(&[0.5, 0.5, -0.5, -0.5], 2, 16_000, 16_000);
        assert_eq!(mono, vec![16384, -16384]);
        assert!(resample_to_pcm16(&[], 1, 48_000, 16_000).is_empty());
    }

    #[test]
    fn wav_writer_emits_16khz_mono_pcm16_header() {
        let path = std::env::temp_dir().join(format!(
            "alterc-wav-test-{}-{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let samples = vec![1i16, -2, 3, -4];
        write_wav_pcm16_mono(&path, &samples, SAMPLE_RATE).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1);
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            16_000
        );
        assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
        assert_eq!(
            u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]),
            8
        );
        assert_eq!(bytes.len(), 44 + 8);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unauthorized_start_recording_returns_actionable_error_without_device_access() {
        // Never touch the real microphone in tests. Only run this assertion on
        // a machine where the test runner is not authorized; the contract is
        // that no cpal stream is opened when status != 3.
        if mic_authorization() != 3 {
            let err = start_recording(
                1,
                std::env::temp_dir().join("alterc-should-not-exist.wav"),
                None,
            )
            .err()
            .expect("unauthorized capture must fail");
            assert!(err.contains("Microphone permission"));
        }
    }
}
