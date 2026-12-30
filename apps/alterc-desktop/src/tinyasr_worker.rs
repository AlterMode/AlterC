// SPDX-License-Identifier: AGPL-3.0-or-later
//! TinyASR voice worker: 16 kHz mono WAV in, one-line JSON out.
//!
//! Pipeline: Silero VAD → `tinylid` detects the spoken language, checked
//! against the packs installed under `Application Support/AlterC/models/tinyasr`
//! → TinyASR full-context transcription with tinypar formatting. A detected
//! language that is not covered by an installed pack returns a structured
//! `unsupported_language` error; missing kit/packs return `missing_kit` /
//! `missing_pack`. Logs go to stderr only.

use std::path::{Path, PathBuf};
use std::time::Instant;

use alterc_core::{TinyAsrManifest, TinyPack};
use serde::Serialize;

pub const CODE_MISSING_KIT: &str = "missing_kit";
pub const CODE_MISSING_PACK: &str = "missing_pack";
pub const CODE_UNSUPPORTED_LANGUAGE: &str = "unsupported_language";
pub const CODE_NO_SPEECH: &str = "no_speech";
pub const CODE_AUDIO_ERROR: &str = "audio_error";
pub const CODE_INTERNAL: &str = "internal";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WorkerError {
    pub code: String,
    pub message: String,
    pub language: Option<String>,
    pub installed_languages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WorkerOutcome {
    Success {
        language: String,
        text: String,
        latency_ms: u64,
    },
    Error {
        error: WorkerError,
        latency_ms: u64,
    },
}

impl WorkerOutcome {
    pub fn ok(&self) -> bool {
        matches!(self, WorkerOutcome::Success { .. })
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            WorkerOutcome::Error { error, .. } => Some(error.code.as_str()),
            WorkerOutcome::Success { .. } => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            WorkerOutcome::Success { text, .. } => Some(text.as_str()),
            WorkerOutcome::Error { .. } => None,
        }
    }

    /// One-line JSON: `{ok, language, text, latency_ms}` on success, or
    /// `{ok:false, code, message, language, installed_languages, latency_ms}`.
    pub fn to_json_line(&self) -> String {
        match self {
            WorkerOutcome::Success {
                language,
                text,
                latency_ms,
            } => serde_json::to_string(&serde_json::json!({
                "ok": true,
                "language": language,
                "text": text,
                "latency_ms": latency_ms,
            }))
            .unwrap_or_else(|_| {
                "{\"ok\":false,\"code\":\"internal\",\"message\":\"json serialization failed\"}"
                    .to_owned()
            }),
            WorkerOutcome::Error { error, latency_ms } => {
                serde_json::to_string(&serde_json::json!({
                    "ok": false,
                    "code": error.code,
                    "message": error.message,
                    "language": error.language,
                    "installed_languages": error.installed_languages,
                    "latency_ms": latency_ms,
                }))
                .unwrap_or_else(|_| {
                    "{\"ok\":false,\"code\":\"internal\",\"message\":\"json serialization failed\"}"
                        .to_owned()
                })
            }
        }
    }
}

fn error_outcome(
    started: Instant,
    code: &str,
    message: impl Into<String>,
    language: Option<String>,
    installed_languages: Vec<String>,
) -> WorkerOutcome {
    WorkerOutcome::Error {
        error: WorkerError {
            code: code.to_owned(),
            message: message.into(),
            language,
            installed_languages,
        },
        latency_ms: started.elapsed().as_millis() as u64,
    }
}

pub fn parse_wav_bytes(bytes: &[u8]) -> Result<Vec<f32>, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Recording is not a RIFF/WAVE file.".to_owned());
    }
    let mut pos = 12usize;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        if id == b"fmt " && body.len() >= 16 {
            let mut tag = u16::from_le_bytes(body[0..2].try_into().unwrap());
            let channels = u16::from_le_bytes(body[2..4].try_into().unwrap());
            let rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            let bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
            if tag == 0xFFFE && body.len() >= 26 {
                tag = u16::from_le_bytes(body[24..26].try_into().unwrap());
            }
            format = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            data = Some(body);
        }
        pos = body_start.saturating_add(size).saturating_add(size % 2);
    }
    let (tag, channels, rate, bits) =
        format.ok_or_else(|| "Recording has no fmt chunk.".to_owned())?;
    if tag != 1 || bits != 16 {
        return Err(format!(
            "Recording must be PCM16 (got format {tag}, {bits}-bit)."
        ));
    }
    if channels != 1 || rate != 16_000 {
        return Err(format!(
            "Recording must be 16 kHz mono (got {rate} Hz, {channels} channels)."
        ));
    }
    let data = data.ok_or_else(|| "Recording has no data chunk.".to_owned())?;
    if data.len() < 2 {
        return Err("Recording is empty.".to_owned());
    }
    let samples: Vec<f32> = data
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0)
        .collect();
    if samples.len() < 800 {
        return Err("Recording is too short.".to_owned());
    }
    Ok(samples)
}

fn base_lang(code: &str) -> String {
    code.trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn pack_covers(pack: &TinyPack, language: &str) -> bool {
    let target = base_lang(language);
    pack.languages.iter().any(|lang| base_lang(lang) == target)
}

/// Pure decision step used by the worker and unit tests. `installed_detect`
/// and `global_detect` are the `tinylid` results restricted to installed
/// languages and over the whole model respectively.
pub fn decide_language(
    installed_packs: &[TinyPack],
    installed_detect: Option<(&str, f32)>,
    global_detect: Option<(&str, f32)>,
) -> Result<(String, TinyPack), WorkerError> {
    let installed_languages: Vec<String> = {
        let mut set = std::collections::BTreeSet::new();
        for pack in installed_packs {
            for lang in &pack.languages {
                set.insert(lang.clone());
            }
        }
        set.into_iter().collect()
    };
    if installed_packs.is_empty() {
        return Err(WorkerError {
            code: CODE_MISSING_PACK.to_owned(),
            message: "No TinyASR language pack is installed.".to_owned(),
            language: global_detect.map(|(lang, _)| lang.to_owned()),
            installed_languages,
        });
    }
    let Some((installed_lang, installed_conf)) = installed_detect else {
        return Err(WorkerError {
            code: CODE_NO_SPEECH.to_owned(),
            message: "No speech was detected.".to_owned(),
            language: None,
            installed_languages,
        });
    };
    if let Some((global_lang, global_conf)) = global_detect {
        let covered = installed_packs
            .iter()
            .any(|pack| pack_covers(pack, global_lang));
        if !covered && (global_conf > installed_conf || installed_conf < 0.35) {
            let detected = base_lang(global_lang);
            return Err(WorkerError {
                code: CODE_UNSUPPORTED_LANGUAGE.to_owned(),
                message: format!(
                    "Detected language `{detected}` is not covered by an installed TinyASR pack."
                ),
                language: Some(detected),
                installed_languages,
            });
        }
    }
    let target = base_lang(installed_lang);
    let Some(pack) = installed_packs
        .iter()
        .filter(|pack| pack_covers(pack, &target))
        .min_by(|a, b| {
            a.languages
                .len()
                .cmp(&b.languages.len())
                .then_with(|| a.size.cmp(&b.size))
                .then_with(|| a.id.cmp(&b.id))
        })
    else {
        return Err(WorkerError {
            code: CODE_UNSUPPORTED_LANGUAGE.to_owned(),
            message: format!(
                "Detected language `{target}` is not covered by an installed TinyASR pack."
            ),
            language: Some(target),
            installed_languages,
        });
    };
    Ok((base_lang(installed_lang), pack.clone()))
}

fn marker_ok(dir: &Path, manifest: &TinyAsrManifest) -> bool {
    std::fs::read_to_string(dir.join(crate::voice_models::TINYASR_MARKER))
        .map(|raw| raw.lines().next().map(str::trim) == Some(manifest.revision.as_str()))
        .unwrap_or(false)
}

/// Installed packs under `dir`, requiring the current manifest revision marker.
pub fn installed_packs_in(dir: &Path, manifest: &TinyAsrManifest) -> Vec<TinyPack> {
    if !marker_ok(dir, manifest) {
        return Vec::new();
    }
    manifest
        .packs
        .iter()
        .filter(|pack| {
            pack.files
                .iter()
                .all(|file| dir.join(&file.unpacked).is_file())
        })
        .cloned()
        .collect()
}

pub fn kit_present_in(dir: &Path, manifest: &TinyAsrManifest) -> bool {
    marker_ok(dir, manifest)
        && manifest.kit.files.iter().all(|file| {
            dir.join(&file.unpacked)
                .metadata()
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
        })
}

pub fn join_words(words: Vec<tinyasr::Word>, out: &mut String) {
    for word in words {
        let text = word.text.trim_matches('\0');
        if text.is_empty() {
            continue;
        }
        let word_like = text.chars().any(|c| c.is_alphanumeric());
        if !out.is_empty() && !word.join && word_like && !out.ends_with('\n') && !out.ends_with(' ')
        {
            out.push(' ');
        }
        out.push_str(text);
    }
}

/// Run the complete TinyASR pipeline. CPU-bound; call from `spawn_blocking`.
pub fn transcribe_wav(wav_path: &Path, models_dir: &Path) -> WorkerOutcome {
    let started = Instant::now();
    let manifest = TinyAsrManifest::embedded();

    if !kit_present_in(models_dir, &manifest) {
        return error_outcome(
            started,
            CODE_MISSING_KIT,
            "TinyASR kit is not installed. Open Settings → Voice and install TinyASR.",
            None,
            Vec::new(),
        );
    }
    let installed_packs = installed_packs_in(models_dir, &manifest);
    let installed_languages: Vec<String> = {
        let mut set = std::collections::BTreeSet::new();
        for pack in &installed_packs {
            for lang in &pack.languages {
                set.insert(lang.clone());
            }
        }
        set.into_iter().collect()
    };
    if installed_packs.is_empty() {
        return error_outcome(
            started,
            CODE_MISSING_PACK,
            "No TinyASR language pack is installed. Open Settings → Voice to install one.",
            None,
            installed_languages,
        );
    }

    let bytes = match std::fs::read(wav_path) {
        Ok(bytes) => bytes,
        Err(err) => {
            return error_outcome(
                started,
                CODE_AUDIO_ERROR,
                format!("Could not read recording: {err}"),
                None,
                installed_languages,
            );
        }
    };
    let audio = match parse_wav_bytes(&bytes) {
        Ok(audio) => audio,
        Err(err) => {
            return error_outcome(started, CODE_AUDIO_ERROR, err, None, installed_languages);
        }
    };

    let read = |name: &str| -> Result<Vec<u8>, String> {
        let path = models_dir.join(name);
        std::fs::read(&path).map_err(|err| format!("Missing {name}: {err}"))
    };
    let vad_bytes = match read("silero_vad.onnx") {
        Ok(bytes) => bytes,
        Err(err) => {
            return error_outcome(started, CODE_MISSING_KIT, err, None, installed_languages);
        }
    };
    let lid_bytes = match read("tinylid.bin") {
        Ok(bytes) => bytes,
        Err(err) => {
            return error_outcome(started, CODE_MISSING_KIT, err, None, installed_languages);
        }
    };
    let mut lid = match tinyasr::lid::Model::from_bytes(&lid_bytes) {
        Ok(model) => model,
        Err(err) => {
            return error_outcome(
                started,
                CODE_INTERNAL,
                format!("Could not load tinylid: {err}"),
                None,
                installed_languages,
            );
        }
    };
    if let Err(err) = lid.set_vad(&vad_bytes) {
        return error_outcome(
            started,
            CODE_INTERNAL,
            format!("Could not load Silero VAD: {err}"),
            None,
            installed_languages,
        );
    }

    let installed_refs: Vec<&str> = installed_languages.iter().map(String::as_str).collect();
    let installed_detect = lid.detect(&audio, &installed_refs);
    let global_detect = lid.detect(&audio, &[]);
    let decision = decide_language(
        &installed_packs,
        installed_detect
            .as_ref()
            .map(|(lang, conf)| (lang.as_str(), *conf)),
        global_detect
            .as_ref()
            .map(|(lang, conf)| (lang.as_str(), *conf)),
    );
    let (language, pack) = match decision {
        Ok(pair) => pair,
        Err(mut error) => {
            if error.installed_languages.is_empty() {
                error.installed_languages = installed_languages;
            }
            return WorkerOutcome::Error {
                error,
                latency_ms: started.elapsed().as_millis() as u64,
            };
        }
    };

    let Some(pack_file) = pack.files.first() else {
        return error_outcome(
            started,
            CODE_INTERNAL,
            "Selected TinyASR pack has no files.",
            Some(language),
            installed_languages,
        );
    };
    let mut models = match tinyasr::Models::load_file(
        models_dir.join(&pack_file.unpacked),
        models_dir.join("silero_vad.onnx"),
    ) {
        Ok(models) => models,
        Err(err) => {
            return error_outcome(
                started,
                CODE_INTERNAL,
                format!("Could not load TinyASR model: {err}"),
                Some(language),
                installed_languages,
            );
        }
    };
    let para_path = models_dir.join("tinypar.tpar");
    let para_ok = if para_path.is_file() {
        models.set_para_file(Some(&para_path)).is_ok()
    } else {
        return error_outcome(
            started,
            CODE_MISSING_KIT,
            "tinypar.tpar is missing. Reinstall the TinyASR kit from Settings → Voice.",
            Some(language),
            installed_languages,
        );
    };
    let _ = para_ok;

    let mut transcription =
        match tinyasr::Transcription::new(&models, &language, tinyasr::DEFAULT_BEAM) {
            Ok(tr) => tr,
            Err(err) => {
                return error_outcome(
                    started,
                    CODE_INTERNAL,
                    format!("Could not start transcription: {err}"),
                    Some(language),
                    installed_languages,
                );
            }
        };
    transcription.push(&audio);
    transcription.finish();
    let mut text = String::new();
    for piece in &mut transcription {
        join_words(piece, &mut text);
    }
    let text = text.trim().to_owned();
    if text.is_empty() {
        return error_outcome(
            started,
            CODE_NO_SPEECH,
            "No speech was recognized.",
            Some(language),
            installed_languages,
        );
    }
    let latency_ms = started.elapsed().as_millis() as u64;
    eprintln!(
        "tinyasr worker: language={language} latency_ms={latency_ms} chars={}",
        text.chars().count()
    );
    WorkerOutcome::Success {
        language,
        text,
        latency_ms,
    }
}

/// CLI entry used by `--tinyasr-worker <wav>` and benchmarks. Returns the
/// process exit code and prints exactly one JSON line on stdout.
pub fn run_cli(wav: &str, models_dir: &Path) -> i32 {
    let outcome = transcribe_wav(Path::new(wav), models_dir);
    println!("{}", outcome.to_json_line());
    if outcome.ok() { 0 } else { 1 }
}

/// Resolve the default models directory for CLI/bench use.
pub fn default_models_dir() -> PathBuf {
    crate::config_store::data_dir()
        .join("models")
        .join("tinyasr")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(samples: &[i16]) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&16_000u32.to_le_bytes());
        out.extend_from_slice(&32_000u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            out.extend_from_slice(&sample.to_le_bytes());
        }
        out
    }

    #[test]
    fn wav_parser_accepts_16k_mono_pcm16_and_rejects_other_formats() {
        let wav = write_wav(&vec![1000i16; 1600]);
        let samples = parse_wav_bytes(&wav).unwrap();
        assert_eq!(samples.len(), 1600);
        assert!((samples[0] - 1000.0 / 32768.0).abs() < 1e-6);
        assert!(parse_wav_bytes(b"not a wav").is_err());

        let mut stereo = write_wav(&vec![0i16; 1600]);
        let pos = 22;
        stereo[pos..pos + 2].copy_from_slice(&2u16.to_le_bytes());
        assert!(parse_wav_bytes(&stereo).unwrap_err().contains("mono"));
        assert!(parse_wav_bytes(&write_wav(&[0i16; 10])).is_err());
    }

    #[test]
    fn words_join_punctuation_and_joined_units() {
        let words = vec![
            tinyasr::Word {
                text: "Open".into(),
                start: 0.0,
                end: 0.2,
                join: false,
            },
            tinyasr::Word {
                text: "the".into(),
                start: 0.2,
                end: 0.3,
                join: false,
            },
            tinyasr::Word {
                text: ",".into(),
                start: 0.3,
                end: 0.3,
                join: true,
            },
            tinyasr::Word {
                text: "please".into(),
                start: 0.4,
                end: 0.6,
                join: false,
            },
            tinyasr::Word {
                text: ".".into(),
                start: 0.6,
                end: 0.6,
                join: true,
            },
        ];
        let mut text = String::new();
        join_words(words, &mut text);
        assert_eq!(text, "Open the, please.");
    }

    fn manifest() -> TinyAsrManifest {
        TinyAsrManifest::embedded()
    }

    #[test]
    fn decision_prefers_installed_pack_and_reports_missing_or_unsupported() {
        let manifest = manifest();
        let en_fa = manifest.pack("en-fa").unwrap().clone();
        let fa = manifest.pack("fa").unwrap().clone();
        // en+fa selected: installed detect fa with high confidence -> en-fa pack.
        let (lang, pack) =
            decide_language(&[en_fa.clone()], Some(("fa", 0.9)), Some(("fa", 0.9))).unwrap();
        assert_eq!(lang, "fa");
        assert_eq!(pack.id, "en-fa");

        // No packs at all.
        let err = decide_language(&[], Some(("en", 0.9)), Some(("en", 0.9))).unwrap_err();
        assert_eq!(err.code, CODE_MISSING_PACK);

        // Speech is German with high confidence, only en-fa installed.
        let err =
            decide_language(&[en_fa.clone()], Some(("en", 0.2)), Some(("de", 0.95))).unwrap_err();
        assert_eq!(err.code, CODE_UNSUPPORTED_LANGUAGE);
        assert_eq!(err.language.as_deref(), Some("de"));
        assert_eq!(
            err.installed_languages,
            vec!["en".to_owned(), "fa".to_owned()]
        );

        // Both a single-language fa pack and en-fa installed: fa picks the
        // single-language pack (fewer languages).
        let (lang, pack) =
            decide_language(&[en_fa, fa], Some(("fa", 0.9)), Some(("fa", 0.9))).unwrap();
        assert_eq!(lang, "fa");
        assert_eq!(pack.id, "fa");

        // No speech from tinylid.
        let err =
            decide_language(&[manifest.pack("en-fa").unwrap().clone()], None, None).unwrap_err();
        assert_eq!(err.code, CODE_NO_SPEECH);
    }

    #[test]
    fn consecutive_recordings_switch_language_without_sticky_state() {
        let manifest = manifest();
        let en_fa = manifest.pack("en-fa").unwrap().clone();
        // Same recording session concept: Persian first, then English a few
        // minutes later, then Persian again. Each recording re-runs tinylid
        // and decision with no persisted language from the previous call.
        let fa_first =
            decide_language(&[en_fa.clone()], Some(("fa", 0.91)), Some(("fa", 0.93))).unwrap();
        assert_eq!(fa_first.0, "fa");
        assert_eq!(fa_first.1.id, "en-fa");

        let en_later =
            decide_language(&[en_fa.clone()], Some(("en", 0.86)), Some(("en", 0.88))).unwrap();
        assert_eq!(en_later.0, "en");
        assert_eq!(en_later.1.id, "en-fa");

        let fa_again =
            decide_language(&[en_fa.clone()], Some(("fa", 0.90)), Some(("fa", 0.91))).unwrap();
        assert_eq!(fa_again.0, "fa");

        // If only the Persian pack is installed and the speaker later switches
        // to English, the worker refuses to force Persian: it reports which
        // language was detected and which packs are installed.
        let fa_only = manifest.pack("fa").unwrap().clone();
        let err = decide_language(&[fa_only], Some(("en", 0.89)), Some(("en", 0.92))).unwrap_err();
        assert_eq!(err.code, CODE_UNSUPPORTED_LANGUAGE);
        assert_eq!(err.language.as_deref(), Some("en"));
        assert_eq!(err.installed_languages, vec!["fa".to_owned()]);
    }

    #[test]
    fn missing_kit_returns_structured_one_line_json() {
        let dir = std::env::temp_dir().join(format!(
            "alterc-worker-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let wav = dir.with_extension("wav");
        std::fs::write(&wav, write_wav(&[0i16; 1600])).unwrap();
        let outcome = transcribe_wav(&wav, &dir);
        assert_eq!(outcome.code(), Some(CODE_MISSING_KIT));
        let line = outcome.to_json_line();
        assert!(!line.contains('\n'));
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["ok"], false);
        assert_eq!(value["code"], CODE_MISSING_KIT);
        assert!(value["message"].as_str().unwrap().contains("TinyASR"));
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn success_json_has_required_fields() {
        let outcome = WorkerOutcome::Success {
            language: "fa".to_owned(),
            text: "سلام".to_owned(),
            latency_ms: 42,
        };
        let value: serde_json::Value = serde_json::from_str(&outcome.to_json_line()).unwrap();
        assert_eq!(value["ok"], true);
        assert_eq!(value["language"], "fa");
        assert_eq!(value["text"], "سلام");
        assert_eq!(value["latency_ms"], 42);
        assert!(value.get("error").is_none());
    }
}
