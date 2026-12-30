// SPDX-License-Identifier: AGPL-3.0-or-later
//! Downloadable on-device speech models. AlterC manages files and runtime
//! environments itself; Settings never asks for ports or URLs.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use crate::config_store;

#[derive(Clone, Copy, Debug)]
pub struct VoiceModelSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub size_label: &'static str,
    pub license: &'static str,
    /// Extra `uv run --with <dep>` arguments for transcription. Installation
    /// only needs `huggingface_hub`.
    pub transcribe_deps: &'static [&'static str],
}

pub const LOCAL_MODELS: &[VoiceModelSpec] = &[
    VoiceModelSpec {
        id: "shenava-koochik",
        title: "Shenava Koochik v1.0",
        subtitle: "Persian · offline · sherpa-onnx CTC",
        size_label: "~460 MB",
        license: "Apache-2.0",
        transcribe_deps: &["sherpa-onnx==2.0.4", "soundfile==0.14.0", "numpy==2.6.0"],
    },
    VoiceModelSpec {
        id: "whisper-large-v3-turbo",
        title: "Whisper Large v3 Turbo",
        subtitle: "Multilingual · Persian, Arabic, Chinese, English + 95 more · MLX 4-bit",
        size_label: "~464 MB",
        license: "MIT",
        transcribe_deps: &["mlx-whisper==0.4.3"],
    },
    VoiceModelSpec {
        id: "whisper-small",
        title: "Whisper Small",
        subtitle: "Multilingual (Persian + English) · MLX",
        size_label: "~481 MB",
        license: "MIT",
        transcribe_deps: &["mlx-whisper==0.4.3"],
    },
    VoiceModelSpec {
        id: "nemotron-farsi",
        title: "Nemotron Farsi",
        subtitle: "Mehdi Allahyari · highest Persian accuracy · NeMo/Transformers",
        size_label: "~2.5 GB",
        license: "Repo Apache-2.0; NVIDIA base terms",
        transcribe_deps: &[
            "transformers==5.27.1",
            "torch==2.16.0",
            "librosa==1.1.0",
            "numpy==2.6.0",
            "soundfile==0.14.0",
        ],
    },
];

/// Text-to-speech model(s). tiny-ava v2 (آوا) runs via ONNX Runtime in the same
/// one-shot worker; selecting it reads completed reports aloud locally.
pub const TTS_MODELS: &[VoiceModelSpec] = &[VoiceModelSpec {
    id: "tiny-ava",
    title: "آوا · tiny-ava v2",
    subtitle: "Persian + English text to speech · 3 voices (Parisa, Mana, Maya)",
    size_label: "~49 MB",
    license: "Code Apache-2.0 · weights CC BY 4.0",
    transcribe_deps: &["onnxruntime==1.32.0", "numpy==2.6.0"],
}];

pub fn spec(id: &str) -> Option<&'static VoiceModelSpec> {
    LOCAL_MODELS
        .iter()
        .chain(TTS_MODELS.iter())
        .find(|model| model.id == id)
}

pub fn is_tts(id: &str) -> bool {
    TTS_MODELS.iter().any(|model| model.id == id)
}

pub fn model_dir(id: &str) -> PathBuf {
    config_store::data_dir().join("models").join(id)
}

pub fn is_installed(id: &str) -> bool {
    model_dir(id).join(".installed").is_file()
}

pub fn remove_model(id: &str) -> Result<(), String> {
    let dir = model_dir(id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|err| format!("Could not remove {}: {err}", dir.display()))?;
    }
    Ok(())
}

fn runtime_dir() -> Result<PathBuf, String> {
    let dir = config_store::data_dir().join("runtime");
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("Could not create {}: {err}", dir.display()))?;
    Ok(dir)
}

fn write_worker() -> Result<PathBuf, String> {
    let dir = runtime_dir()?;
    let path = dir.join("voice_worker.py");
    let script = include_str!("../../../scripts/voice_worker.py");
    let same = std::fs::read_to_string(&path)
        .map(|existing| existing == script)
        .unwrap_or(false);
    if !same {
        std::fs::write(&path, script)
            .map_err(|err| format!("Could not write {}: {err}", path.display()))?;
    }
    Ok(path)
}

/// Locate uv even when AlterC was launched from Finder with a minimal PATH.
fn uv_path() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("ALTERC_UV") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/uv"),
        PathBuf::from("/usr/local/bin/uv"),
        PathBuf::from("/usr/bin/uv"),
    ];
    if let Some(home) = &home {
        candidates.push(home.join(".local/bin/uv"));
        candidates.push(home.join(".cargo/bin/uv"));
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| {
            std::process::Command::new("/usr/bin/which")
                .arg("uv")
                .output()
                .ok()
                .filter(|out| out.status.success())
                .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
                .filter(|path| path.is_file())
        })
}

fn extended_path() -> String {
    let mut parts = vec![
        "/opt/homebrew/bin".to_owned(),
        "/usr/local/bin".to_owned(),
        "/usr/bin".to_owned(),
        "/bin".to_owned(),
        "/usr/sbin".to_owned(),
        "/sbin".to_owned(),
    ];
    if let Ok(existing) = std::env::var("PATH") {
        for item in existing.split(':') {
            if !item.is_empty() && !parts.iter().any(|p| p == item) {
                parts.push(item.to_owned());
            }
        }
    }
    parts.join(":")
}

#[derive(Clone, Debug)]
struct WorkerResult {
    ok: bool,
    stdout: String,
    stderr: String,
}

async fn run_worker(
    worker: &PathBuf,
    deps: &[&str],
    args: &[String],
    timeout_secs: u64,
) -> Result<WorkerResult, String> {
    let uv = uv_path().ok_or_else(|| {
        "uv is not installed. Install uv (https://docs.astral.sh/uv) to download local speech models; Apple Speech and cloud transcription still work without it.".to_owned()
    })?;
    let mut cmd = tokio::process::Command::new(uv);
    cmd.arg("run")
        .arg("--no-project")
        .arg("--python")
        .arg("3.12");
    for dep in deps {
        cmd.arg("--with").arg(dep);
    }
    cmd.arg(worker).args(args);
    cmd.env("PATH", extended_path())
        .env("HF_HUB_DISABLE_PROGRESS_BARS", "1")
        .env("HF_HUB_DISABLE_TELEMETRY", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("TOKENIZERS_PARALLELISM", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| {
            format!("Timed out after {timeout_secs}s while running the local speech worker.")
        })?
        .map_err(|err| format!("Could not start uv: {err}"))?;
    Ok(WorkerResult {
        ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn parse_worker_json(result: &WorkerResult) -> Result<(bool, String), String> {
    let line = result
        .stdout
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('{'))
        .and_then(|line| serde_json::from_str::<serde_json::Value>(line).ok());
    if let Some(value) = line {
        if let Some(err) = value.get("error").and_then(|v| v.as_str()) {
            return Ok((false, err.to_owned()));
        }
        if let Some(text) = value.get("text").and_then(|v| v.as_str()) {
            return Ok((true, text.to_owned()));
        }
        if value.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            return Ok((true, "ok".to_owned()));
        }
    }
    let tail: String = result
        .stderr
        .lines()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");
    if result.ok {
        Err("Local speech worker returned no JSON result.".to_owned())
    } else if tail.is_empty() {
        Err(format!(
            "Local speech worker exited with {}.",
            if result.ok { 0 } else { 1 }
        ))
    } else {
        Err(format!(
            "Local speech worker failed: {}",
            truncate(&tail, 400)
        ))
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Download the model files and mark the directory installed.
pub async fn install_model(id: &str) -> Result<(), String> {
    if spec(id).is_none() {
        return Err(format!("Unknown voice model: {id}"));
    }
    let worker = write_worker()?;
    let dir = model_dir(id);
    let args = vec![
        "install".to_owned(),
        "--model".to_owned(),
        id.to_owned(),
        "--dir".to_owned(),
        dir.to_string_lossy().into_owned(),
    ];
    let model = spec(id).expect("checked above");
    let mut deps = vec!["huggingface_hub==2.8.0"];
    deps.extend_from_slice(model.transcribe_deps);
    let result = run_worker(&worker, &deps, &args, 3600).await?;
    let (ok, message) = parse_worker_json(&result)?;
    if !ok {
        return Err(message);
    }
    if !is_installed(id) {
        return Err("Download finished but the install marker is missing.".to_owned());
    }
    Ok(())
}

/// Transcribe a WAV with an installed model. No network, no exposed port.
pub async fn transcribe_local(id: &str, wav_path: &str, language: &str) -> Result<String, String> {
    let Some(model) = spec(id) else {
        return Err(format!("Unknown voice model: {id}"));
    };
    if !is_installed(id) {
        return Err(format!(
            "{} is not installed. Open Settings → Voice and install it first.",
            model.title
        ));
    }
    let worker = write_worker()?;
    let args = vec![
        "transcribe".to_owned(),
        "--model".to_owned(),
        id.to_owned(),
        "--dir".to_owned(),
        model_dir(id).to_string_lossy().into_owned(),
        "--wav".to_owned(),
        wav_path.to_owned(),
        "--language".to_owned(),
        language.to_owned(),
    ];
    let result = run_worker(&worker, model.transcribe_deps, &args, 600).await?;
    let (ok, message) = parse_worker_json(&result)?;
    if !ok {
        return Err(message);
    }
    Ok(message.trim().to_owned())
}

/// Speak text with an installed TTS model (tiny-ava) and play the WAV with afplay.
pub async fn speak_text(model_id: &str, text: &str) -> Result<(), String> {
    let Some(model) = spec(model_id) else {
        return Err(format!("Unknown speech model: {model_id}"));
    };
    if !is_installed(model_id) {
        return Err(format!(
            "{} is not installed. Open Settings → Voice and install it first.",
            model.title
        ));
    }
    let clean: String = text.trim().chars().take(2400).collect();
    if clean.is_empty() {
        return Ok(());
    }
    let worker = write_worker()?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let wav = std::env::temp_dir().join(format!("alterc-tts-{nanos}.wav"));
    let wav_string = wav.to_string_lossy().into_owned();
    let args = vec![
        "speak".to_owned(),
        "--model".to_owned(),
        model_id.to_owned(),
        "--dir".to_owned(),
        model_dir(model_id).to_string_lossy().into_owned(),
        "--text".to_owned(),
        clean,
        "--out".to_owned(),
        wav_string.clone(),
        "--voice".to_owned(),
        "auto".to_owned(),
    ];
    let result = run_worker(&worker, model.transcribe_deps, &args, 300).await?;
    let (ok, message) = parse_worker_json(&result)?;
    if !ok {
        return Err(message);
    }
    let quoted = wav_string.replace('\'', "'\\''");
    let _ = tokio::process::Command::new("/bin/sh")
        .args(["-c", &format!("afplay '{quoted}'; rm -f '{quoted}'")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    Ok(())
}
