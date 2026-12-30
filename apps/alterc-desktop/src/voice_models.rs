// SPDX-License-Identifier: AGPL-3.0-or-later
//! On-device voice models.
//!
//! Speech recognition is TinyASR-only: the kit and language packs are
//! downloaded from the pinned Hugging Face revision in the catalog manifest,
//! verified by SHA-256, staged in `models/tinyasr.installing` and merged into
//! `models/tinyasr` only after every file passed verification.
//!
//! Text-to-speech is a separate optional catalog (آوا/tiny-ava) managed by
//! `scripts/voice_worker.py`; it never participates in speech recognition.

use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use alterc_core::{PackSelection, TinyAsrManifest, TinyFile, TinyPack, select_packs};
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::config_store;

pub const TINYASR_DIR: &str = "tinyasr";
pub const TINYASR_MARKER: &str = ".installed";
pub const TINYASR_ACTIVE: &str = "tinyasr";

// --- TinyASR progress / install state ---------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TinyAsrPhase {
    Idle,
    Downloading,
    Verifying,
    Installed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstallProgress {
    pub phase: TinyAsrPhase,
    pub label: String,
    pub done: u64,
    pub total: Option<u64>,
    pub percent: Option<u8>,
    pub error: Option<String>,
}

impl InstallProgress {
    pub fn idle() -> Self {
        Self {
            phase: TinyAsrPhase::Idle,
            label: String::new(),
            done: 0,
            total: None,
            percent: None,
            error: None,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.phase,
            TinyAsrPhase::Downloading | TinyAsrPhase::Verifying
        )
    }
}

fn progress_sender() -> &'static watch::Sender<InstallProgress> {
    static SENDER: OnceLock<watch::Sender<InstallProgress>> = OnceLock::new();
    SENDER.get_or_init(|| watch::channel(InstallProgress::idle()).0)
}

fn report_progress(progress: InstallProgress) {
    progress_sender().send_replace(progress);
}

pub fn subscribe_progress() -> watch::Receiver<InstallProgress> {
    progress_sender().subscribe()
}

pub fn progress_snapshot() -> InstallProgress {
    progress_sender().borrow().clone()
}

static TINYASR_BUSY: AtomicBool = AtomicBool::new(false);
static TINYASR_CANCEL: AtomicBool = AtomicBool::new(false);

pub fn is_installing() -> bool {
    TINYASR_BUSY.load(Ordering::SeqCst)
}

/// Stop the running TinyASR install. The staging directory and `.part` files
/// are removed by the installer before it reports `Cancelled`.
pub fn cancel_install() {
    TINYASR_CANCEL.store(true, Ordering::SeqCst);
}

#[derive(Clone)]
pub struct FetchCtx {
    cancel: Arc<AtomicBool>,
    progress: Arc<dyn Fn(u64, Option<u64>) + Send + Sync>,
}

impl FetchCtx {
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Report bytes written for the current file and the response
    /// content-length when the server sent one. Passing `None` means the UI
    /// shows an indeterminate progress bar, as required until content-length
    /// arrives.
    pub fn progress(&self, file_done: u64, response_total: Option<u64>) {
        (self.progress)(file_done, response_total);
    }
}

pub struct InstallFile {
    pub file: TinyFile,
    pub user_agent: &'static str,
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|err| format!("Could not read {}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| format!("Could not read {}: {err}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn unpack_gz(src: &Path, dest: &Path) -> Result<(), String> {
    let input = std::fs::File::open(src)
        .map_err(|err| format!("Could not open {}: {err}", src.display()))?;
    let decoder = GzDecoder::new(input);
    let mut output = std::fs::File::create(dest)
        .map_err(|err| format!("Could not create {}: {err}", dest.display()))?;
    let mut decoder = decoder;
    std::io::copy(&mut decoder, &mut output)
        .map_err(|err| format!("Could not unpack {}: {err}", src.display()))?;
    output
        .flush()
        .map_err(|err| format!("Could not write {}: {err}", dest.display()))
}

fn staging_dir(target: &Path) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(TINYASR_DIR);
    parent.join(format!("{name}.installing"))
}

fn cleanup_staging(staging: &Path) {
    let _ = std::fs::remove_dir_all(staging);
}

fn marker_matches(target: &Path, manifest: &TinyAsrManifest) -> bool {
    std::fs::read_to_string(target.join(TINYASR_MARKER))
        .map(|raw| raw.lines().next().map(str::trim) == Some(manifest.revision.as_str()))
        .unwrap_or(false)
}

fn file_is_current(target: &Path, manifest: &TinyAsrManifest, file: &TinyFile) -> bool {
    marker_matches(target, manifest) && target.join(&file.unpacked).is_file()
}

/// Shared install loop. Generic over `fetch` so CI tests can use a mock
/// filesystem/downloader without touching Hugging Face.
pub async fn install_files<F, Fut>(
    manifest: &TinyAsrManifest,
    files: &[TinyFile],
    target: &Path,
    fetch: F,
    cancel: Arc<AtomicBool>,
    report: Arc<dyn Fn(InstallProgress) + Send + Sync>,
) -> Result<(), String>
where
    F: Fn(String, PathBuf, FetchCtx) -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    let staging = staging_dir(target);
    cleanup_staging(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|err| format!("Could not create {}: {err}", staging.display()))?;

    let needed: Vec<&TinyFile> = files
        .iter()
        .filter(|file| !file_is_current(target, manifest, file))
        .collect();
    let total_all: u64 = needed.iter().map(|file| file.size).sum();
    let total_known = Arc::new(AtomicBool::new(false));
    let base_done = Arc::new(AtomicU64::new(0));

    let fail = |phase: TinyAsrPhase, message: String| -> String {
        cleanup_staging(&staging);
        report(InstallProgress {
            phase,
            label: String::new(),
            done: 0,
            total: if total_known.load(Ordering::SeqCst) {
                Some(total_all)
            } else {
                None
            },
            percent: if phase == TinyAsrPhase::Cancelled {
                Some(0)
            } else {
                None
            },
            error: Some(message.clone()),
        });
        message
    };

    for file in &needed {
        if cancel.load(Ordering::SeqCst) {
            return Err(fail(
                TinyAsrPhase::Cancelled,
                "TinyASR download cancelled.".to_owned(),
            ));
        }
        let label = file.name.clone();
        report(InstallProgress {
            phase: TinyAsrPhase::Downloading,
            label: label.clone(),
            done: base_done.load(Ordering::SeqCst),
            total: if total_known.load(Ordering::SeqCst) {
                Some(total_all)
            } else {
                None
            },
            percent: if total_known.load(Ordering::SeqCst) && total_all > 0 {
                Some(
                    ((base_done.load(Ordering::SeqCst).min(total_all)) * 100 / total_all).min(100)
                        as u8,
                )
            } else {
                None
            },
            error: None,
        });

        let part = staging.join(format!("{}.part", file.name));
        let file_size = file.size;
        let label_for_progress = label.clone();
        let report_for_file = report.clone();
        let known_for_file = total_known.clone();
        let base_for_file = base_done.clone();
        let ctx = FetchCtx {
            cancel: cancel.clone(),
            progress: Arc::new(move |file_done, response_total| {
                if response_total.is_some() || known_for_file.load(Ordering::SeqCst) {
                    known_for_file.store(true, Ordering::SeqCst);
                }
                let known = known_for_file.load(Ordering::SeqCst);
                let base = base_for_file.load(Ordering::SeqCst);
                let done = base + file_done.min(file_size);
                let total = if known { Some(total_all) } else { None };
                let percent = total.and_then(|total| {
                    if total == 0 {
                        Some(100)
                    } else {
                        Some(((done.min(total)) * 100 / total).min(100) as u8)
                    }
                });
                report_for_file(InstallProgress {
                    phase: TinyAsrPhase::Downloading,
                    label: label_for_progress.clone(),
                    done,
                    total,
                    percent,
                    error: None,
                });
            }),
        };

        let url = manifest.resolve_url(&file.path);
        let result = fetch(url, part.clone(), ctx).await;
        if cancel.load(Ordering::SeqCst) {
            return Err(fail(
                TinyAsrPhase::Cancelled,
                "TinyASR download cancelled.".to_owned(),
            ));
        }
        if let Err(err) = result {
            return Err(fail(TinyAsrPhase::Failed, err));
        }
        if !part.is_file() {
            return Err(fail(
                TinyAsrPhase::Failed,
                format!("Download finished but {} is missing.", file.name),
            ));
        }

        report(InstallProgress {
            phase: TinyAsrPhase::Verifying,
            label: label.clone(),
            done: base_done.load(Ordering::SeqCst),
            total: if total_known.load(Ordering::SeqCst) {
                Some(total_all)
            } else {
                None
            },
            percent: None,
            error: None,
        });
        let sha = match sha256_file(&part) {
            Ok(sha) => sha,
            Err(err) => return Err(fail(TinyAsrPhase::Failed, err)),
        };
        if !sha.eq_ignore_ascii_case(&file.sha256) {
            return Err(fail(
                TinyAsrPhase::Failed,
                format!(
                    "SHA-256 mismatch for {}: got {sha}, expected {}. Refusing to install.",
                    file.name, file.sha256
                ),
            ));
        }
        let unpacked_path = staging.join(&file.unpacked);
        if let Err(err) = unpack_gz(&part, &unpacked_path) {
            return Err(fail(TinyAsrPhase::Failed, err));
        }
        let _ = std::fs::remove_file(&part);

        base_done.fetch_add(file.size, Ordering::SeqCst);
        let done = base_done.load(Ordering::SeqCst);
        report(InstallProgress {
            phase: TinyAsrPhase::Downloading,
            label: label.clone(),
            done,
            total: if total_known.load(Ordering::SeqCst) {
                Some(total_all)
            } else {
                None
            },
            percent: if total_known.load(Ordering::SeqCst) && total_all > 0 {
                Some((done.min(total_all) * 100 / total_all).min(100) as u8)
            } else {
                None
            },
            error: None,
        });
    }

    if cancel.load(Ordering::SeqCst) {
        return Err(fail(
            TinyAsrPhase::Cancelled,
            "TinyASR download cancelled.".to_owned(),
        ));
    }

    if let Err(err) = std::fs::create_dir_all(target) {
        return Err(fail(
            TinyAsrPhase::Failed,
            format!("Could not create {}: {err}", target.display()),
        ));
    }
    for file in &needed {
        let from = staging.join(&file.unpacked);
        let to = target.join(&file.unpacked);
        if let Err(err) = std::fs::rename(&from, &to) {
            return Err(fail(
                TinyAsrPhase::Failed,
                format!("Could not install {}: {err}", to.display()),
            ));
        }
    }
    if let Err(err) = std::fs::write(
        target.join(TINYASR_MARKER),
        format!("{}\n", manifest.revision),
    ) {
        return Err(fail(
            TinyAsrPhase::Failed,
            format!("Could not write install marker: {err}"),
        ));
    }
    cleanup_staging(&staging);
    report(InstallProgress {
        phase: TinyAsrPhase::Installed,
        label: String::new(),
        done: total_all,
        total: Some(total_all),
        percent: Some(100),
        error: None,
    });
    Ok(())
}

/// Real Hugging Face download streamed to a `.part` file. Logs only to
/// stderr through the caller; the returned error is shown by the UI.
pub async fn http_fetch(url: String, dest: PathBuf, ctx: FetchCtx) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|err| format!("Could not create HTTP client: {err}"))?;
    let response = client
        .get(&url)
        .header(
            "User-Agent",
            format!("AlterC/{} tinyasr-install", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|err| format!("Download failed for {url}: {err}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "Download returned HTTP {} for {url}.",
            status.as_u16()
        ));
    }
    let content_length = response.content_length();
    ctx.progress(0, content_length);
    let mut file = tokio::fs::File::create(&dest)
        .await
        .map_err(|err| format!("Could not create {}: {err}", dest.display()))?;
    let mut stream = response.bytes_stream();
    let mut done = 0u64;
    let mut last_report = Instant::now()
        .checked_sub(Duration::from_millis(150))
        .unwrap_or_else(Instant::now);
    while let Some(chunk) = stream.next().await {
        if ctx.is_cancelled() {
            drop(file);
            let _ = tokio::fs::remove_file(&dest).await;
            return Err("TinyASR download cancelled.".to_owned());
        }
        let chunk = chunk.map_err(|err| format!("Download stream failed for {url}: {err}"))?;
        tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
            .await
            .map_err(|err| format!("Could not write {}: {err}", dest.display()))?;
        done += chunk.len() as u64;
        if last_report.elapsed() >= Duration::from_millis(120) {
            ctx.progress(done, content_length);
            last_report = Instant::now();
        }
    }
    tokio::io::AsyncWriteExt::flush(&mut file)
        .await
        .map_err(|err| format!("Could not write {}: {err}", dest.display()))?;
    ctx.progress(done, content_length);
    Ok(())
}

// --- TinyASR catalog paths / state ------------------------------------------

pub fn models_root() -> PathBuf {
    config_store::data_dir().join("models")
}

pub fn model_dir(id: &str) -> PathBuf {
    models_root().join(id)
}

pub fn tinyasr_dir() -> PathBuf {
    model_dir(TINYASR_DIR)
}

pub fn manifest() -> TinyAsrManifest {
    TinyAsrManifest::embedded()
}

pub fn kit_installed() -> bool {
    let manifest = manifest();
    let dir = tinyasr_dir();
    marker_matches(&dir, &manifest)
        && manifest
            .kit
            .files
            .iter()
            .all(|file| dir.join(&file.unpacked).is_file())
}

pub fn installed_pack_ids() -> Vec<String> {
    let manifest = manifest();
    let dir = tinyasr_dir();
    if !marker_matches(&dir, &manifest) {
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
        .map(|pack| pack.id.clone())
        .collect()
}

pub fn pack_installed(id: &str) -> bool {
    let manifest = manifest();
    let dir = tinyasr_dir();
    marker_matches(&dir, &manifest)
        && manifest
            .pack(id)
            .map(|pack| {
                pack.files
                    .iter()
                    .all(|file| dir.join(&file.unpacked).is_file())
            })
            .unwrap_or(false)
}

pub fn installed_languages() -> Vec<String> {
    let manifest = manifest();
    let mut set = std::collections::BTreeSet::new();
    for pack in installed_packs(&manifest) {
        for lang in &pack.languages {
            set.insert(lang.clone());
        }
    }
    set.into_iter().collect()
}

fn installed_packs(manifest: &TinyAsrManifest) -> Vec<TinyPack> {
    let dir = tinyasr_dir();
    if !marker_matches(&dir, manifest) {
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

/// True when the worker can run: kit files are installed and at least one
/// language pack exists.
pub fn tinyasr_ready() -> bool {
    kit_installed() && !installed_packs(&manifest()).is_empty()
}

pub fn tinyasr_missing_hint() -> &'static str {
    if !kit_installed() {
        "TinyASR kit is not installed."
    } else if installed_packs(&manifest()).is_empty() {
        "No TinyASR language pack is installed."
    } else {
        "TinyASR is not ready."
    }
}

pub fn remove_tinyasr_pack(id: &str) -> Result<(), String> {
    let manifest = manifest();
    let Some(pack) = manifest.pack(id) else {
        return Err(format!("Unknown TinyASR pack: {id}"));
    };
    let dir = tinyasr_dir();
    for file in &pack.files {
        let path = dir.join(&file.unpacked);
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|err| format!("Could not remove {}: {err}", path.display()))?;
        }
    }
    Ok(())
}

pub fn remove_tinyasr_all() -> Result<(), String> {
    let dir = tinyasr_dir();
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|err| format!("Could not remove {}: {err}", dir.display()))?;
    }
    cleanup_staging(&staging_dir(&dir));
    Ok(())
}

/// Old model directories from the preview speech catalog. Only removes
/// directories under `models/` that are not the current TinyASR, tiny-ava or
/// router directories; invoked only by the explicit Settings button.
pub fn legacy_model_dirs() -> Vec<PathBuf> {
    let root = models_root();
    let allowed = [TINYASR_DIR, "tiny-ava", "blink-multilingual-64M-int8"];
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".installing") || allowed.contains(&name.as_str()) {
            continue;
        }
        // Skip runtime caches that are not model directories.
        if name == "runtime" {
            continue;
        }
        dirs.push(path);
    }
    dirs.sort();
    dirs
}

pub fn remove_legacy_models() -> Result<usize, String> {
    let dirs = legacy_model_dirs();
    let mut removed = 0usize;
    for dir in dirs {
        std::fs::remove_dir_all(&dir)
            .map_err(|err| format!("Could not remove {}: {err}", dir.display()))?;
        removed += 1;
    }
    Ok(removed)
}

fn all_files_for_selection(selection: &PackSelection, manifest: &TinyAsrManifest) -> Vec<TinyFile> {
    let mut files = manifest.kit.files.clone();
    for pack in &selection.packs {
        files.extend(pack.files.iter().cloned());
    }
    files
}

struct BusyResetGuard {
    staging: PathBuf,
}

impl Drop for BusyResetGuard {
    fn drop(&mut self) {
        // Runs even if the owning UI task is cancelled because its window
        // closed: remove `.part` staging files and release the install lock.
        cleanup_staging(&self.staging);
        TINYASR_BUSY.store(false, Ordering::SeqCst);
        TINYASR_CANCEL.store(false, Ordering::SeqCst);
    }
}

async fn run_install_files(files: Vec<TinyFile>) -> Result<(), String> {
    if TINYASR_BUSY.swap(true, Ordering::SeqCst) {
        return Err("A TinyASR install is already running.".to_owned());
    }
    TINYASR_CANCEL.store(false, Ordering::SeqCst);
    let manifest = manifest();
    let target = tinyasr_dir();
    let guard = BusyResetGuard {
        staging: staging_dir(&target),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_for_external = cancel.clone();
    let bridge = tokio::spawn(async move {
        while TINYASR_BUSY.load(Ordering::SeqCst) {
            if TINYASR_CANCEL.load(Ordering::SeqCst) {
                cancel_for_external.store(true, Ordering::SeqCst);
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    let report = Arc::new(|progress: InstallProgress| report_progress(progress));
    let result = install_files(
        &manifest,
        &files,
        &target,
        |url, dest, ctx| http_fetch(url, dest, ctx),
        cancel,
        report,
    )
    .await;
    bridge.abort();
    drop(guard);
    if let Err(err) = &result {
        let snapshot = progress_snapshot();
        if snapshot.phase != TinyAsrPhase::Cancelled {
            report_progress(InstallProgress {
                phase: TinyAsrPhase::Failed,
                label: String::new(),
                done: snapshot.done,
                total: snapshot.total,
                percent: snapshot.percent,
                error: Some(err.clone()),
            });
        }
    }
    result
}

/// Install only the TinyASR kit files (tinylid, silero_vad, tinypar).
pub async fn install_kit() -> Result<(), String> {
    let manifest = manifest();
    run_install_files(manifest.kit.files.clone()).await
}

/// Install (or with `force`, reinstall) one language pack plus the kit when
/// missing.
pub async fn install_pack(id: &str, force: bool) -> Result<(), String> {
    let manifest = manifest();
    let Some(pack) = manifest.pack(id) else {
        return Err(format!("Unknown TinyASR pack: {id}"));
    };
    if force {
        remove_tinyasr_pack(id)?;
    }
    let mut files = manifest.kit.files.clone();
    files.extend(pack.files.iter().cloned());
    run_install_files(files).await
}

/// Download and install the kit plus the minimum pack set for `languages`.
/// Reports progress to the global watch channel and updates the UI. Returns
/// the selected packs on success.
pub async fn install_languages(languages: &[&str]) -> Result<PackSelection, String> {
    if TINYASR_BUSY.load(Ordering::SeqCst) {
        return Err("A TinyASR install is already running.".to_owned());
    }
    let manifest = manifest();
    let selection = select_packs(&manifest, languages);
    if !selection.uncovered.is_empty() {
        return Err(format!(
            "TinyASR has no pack for: {}.",
            selection.uncovered.join(", ")
        ));
    }
    if selection.packs.is_empty() {
        return Err("Choose at least one language first.".to_owned());
    }
    let files = all_files_for_selection(&selection, &manifest);
    run_install_files(files).await.map(|()| selection)
}

pub fn dismiss_progress() {
    if !is_installing() {
        report_progress(InstallProgress::idle());
    }
}

// --- Optional TTS catalog ---------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct VoiceModelSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub size_label: &'static str,
    pub license: &'static str,
    /// `uv run --with` dependencies for the TTS-only worker.
    pub deps: &'static [&'static str],
}

pub const TTS_MODELS: &[VoiceModelSpec] = &[VoiceModelSpec {
    id: "tiny-ava",
    title: "آوا · tiny-ava v2",
    subtitle: "Persian + English text to speech · 3 voices (Parisa, Mana, Maya)",
    size_label: "~49 MB",
    license: "Code Apache-2.0 · weights CC BY 4.0",
    deps: &["onnxruntime==1.32.0", "numpy==2.6.0"],
}];

pub fn tts_spec(id: &str) -> Option<&'static VoiceModelSpec> {
    TTS_MODELS.iter().find(|model| model.id == id)
}

pub fn is_tts(id: &str) -> bool {
    TTS_MODELS.iter().any(|model| model.id == id)
}

pub fn is_tts_installed(id: &str) -> bool {
    is_tts(id) && model_dir(id).join(".installed").is_file()
}

/// Read-aloud gate: switch on, a known TTS voice selected and installed.
/// Callers invoke this only on a successful final report (Finished), never
/// Stop or Failed.
pub fn should_speak_final_report(speak_replies: bool, model_id: &str, installed: bool) -> bool {
    speak_replies && is_tts(model_id.trim()) && installed
}

pub fn remove_tts_model(id: &str) -> Result<(), String> {
    if !is_tts(id) {
        return Err(format!("Unknown TTS voice: {id}"));
    }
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
        parts.push(existing);
    }
    parts.join(":")
}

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
        "uv is not installed. Install uv (https://docs.astral.sh/uv) to download the optional TTS voice.".to_owned()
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
            format!("Timed out after {timeout_secs}s while running the local TTS worker.")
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
        Err("Local TTS worker returned no JSON result.".to_owned())
    } else if tail.is_empty() {
        Err(format!(
            "Local TTS worker exited with {}.",
            if result.ok { 0 } else { 1 }
        ))
    } else {
        Err(format!("Local TTS worker failed: {}", truncate(&tail, 400)))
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

/// Download the optional TTS model (tiny-ava) with pinned commits/revisions
/// and mark the directory installed. The worker is TTS-only.
pub async fn install_tts_model(id: &str) -> Result<(), String> {
    let Some(model) = tts_spec(id) else {
        return Err(format!("Unknown TTS voice: {id}"));
    };
    let worker = write_worker()?;
    let dir = model_dir(id);
    let args = vec![
        "install".to_owned(),
        "--model".to_owned(),
        id.to_owned(),
        "--dir".to_owned(),
        dir.to_string_lossy().into_owned(),
    ];
    let result = run_worker(&worker, model.deps, &args, 1800).await?;
    let (ok, message) = parse_worker_json(&result)?;
    if !ok {
        return Err(message);
    }
    if !is_tts_installed(id) {
        return Err("Download finished but the TTS install marker is missing.".to_owned());
    }
    Ok(())
}

/// Speak text with an installed TTS voice (tiny-ava) and play the WAV with afplay.
pub async fn speak_text(model_id: &str, text: &str) -> Result<(), String> {
    let Some(model) = tts_spec(model_id) else {
        return Err(format!("Unknown TTS voice: {model_id}"));
    };
    if !is_tts_installed(model_id) {
        return Err(format!(
            "{} is not installed. Open Settings → Voice → Speech output and install it first.",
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
    let result = run_worker(&worker, model.deps, &args, 300).await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::sync::Mutex;

    fn gz_bytes(content: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(content).unwrap();
        encoder.finish().unwrap()
    }

    fn test_manifest(files: Vec<(&str, Vec<u8>)>) -> (TinyAsrManifest, Vec<Vec<u8>>) {
        let mut kit_files = Vec::new();
        let mut raw = Vec::new();
        for (index, (name, content)) in files.into_iter().enumerate() {
            let compressed = gz_bytes(&content);
            let sha = format!("{:x}", Sha256::digest(&compressed));
            kit_files.push(TinyFile {
                id: Some(format!("t{index}")),
                path: format!("models/{name}.gz"),
                name: format!("{name}.gz"),
                unpacked: name.to_owned(),
                size: compressed.len() as u64,
                sha256: sha,
            });
            raw.push(compressed);
        }
        let manifest = TinyAsrManifest {
            schema_version: 1,
            repo_id: "test".to_owned(),
            revision: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            license: "Apache-2.0".to_owned(),
            base_url: "https://example.invalid/".to_owned(),
            kit: alterc_core::TinyKit {
                id: "kit".to_owned(),
                size: kit_files.iter().map(|f| f.size).sum(),
                files: kit_files,
            },
            packs: Vec::new(),
        };
        (manifest, raw)
    }

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "alterc-voice-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn mock_install_progress_verify_and_atomic_rename() {
        let (manifest, raw) = test_manifest(vec![
            ("a.bin", b"hello".to_vec()),
            ("b.bin", b"world".to_vec()),
        ]);
        let target = temp_dir("ok");
        let reports: Arc<Mutex<Vec<InstallProgress>>> = Arc::new(Mutex::new(Vec::new()));
        let reports_for_fetch = reports.clone();
        let raw_for_fetch = raw.clone();
        let result = install_files(
            &manifest,
            &manifest.kit.files,
            &target,
            move |_url, dest, ctx| {
                let raw = raw_for_fetch.clone();
                async move {
                    ctx.progress(1, None);
                    let index = if dest.to_string_lossy().contains("a.bin") {
                        0
                    } else {
                        1
                    };
                    ctx.progress(1, Some(raw[index].len() as u64));
                    tokio::task::yield_now().await;
                    std::fs::write(&dest, &raw[index]).unwrap();
                    ctx.progress(raw[index].len() as u64, Some(raw[index].len() as u64));
                    Ok(())
                }
            },
            Arc::new(AtomicBool::new(false)),
            Arc::new(move |progress| reports_for_fetch.lock().unwrap().push(progress)),
        )
        .await;
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(std::fs::read(target.join("a.bin")).unwrap(), b"hello");
        assert_eq!(std::fs::read(target.join("b.bin")).unwrap(), b"world");
        assert!(marker_matches(&target, &manifest));
        assert!(!staging_dir(&target).exists());
        let reports = reports.lock().unwrap();
        assert!(reports.iter().any(|r| r.phase == TinyAsrPhase::Verifying));
        assert!(
            reports
                .iter()
                .any(|r| r.phase == TinyAsrPhase::Downloading && r.total.is_none())
        );
        let last = reports.last().unwrap();
        assert_eq!(last.phase, TinyAsrPhase::Installed);
        assert_eq!(last.percent, Some(100));
        let _ = std::fs::remove_dir_all(&target);
    }

    #[tokio::test]
    async fn mock_checksum_mismatch_fails_without_installing() {
        let (manifest, _raw) = test_manifest(vec![("a.bin", b"hello".to_vec())]);
        let target = temp_dir("badsha");
        let reports: Arc<Mutex<Vec<InstallProgress>>> = Arc::new(Mutex::new(Vec::new()));
        let reports_for_callback = reports.clone();
        let result = install_files(
            &manifest,
            &manifest.kit.files,
            &target,
            |_url, dest, ctx| async move {
                ctx.progress(5, Some(5));
                std::fs::write(&dest, b"tampered").unwrap();
                Ok(())
            },
            Arc::new(AtomicBool::new(false)),
            Arc::new(move |progress| reports_for_callback.lock().unwrap().push(progress)),
        )
        .await;
        let err = result.unwrap_err();
        assert!(err.contains("SHA-256 mismatch"), "{err}");
        assert!(!target.join("a.bin").exists());
        assert!(!target.join(TINYASR_MARKER).exists());
        assert!(!staging_dir(&target).exists());
        assert_eq!(
            reports.lock().unwrap().last().unwrap().phase,
            TinyAsrPhase::Failed
        );
        let _ = std::fs::remove_dir_all(&target);
    }

    #[tokio::test]
    async fn mock_cancel_removes_staging_and_part_files() {
        let (manifest, raw) = test_manifest(vec![("a.bin", b"hello".to_vec())]);
        let target = temp_dir("cancel");
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_for_fetch = cancel.clone();
        let reports: Arc<Mutex<Vec<InstallProgress>>> = Arc::new(Mutex::new(Vec::new()));
        let reports_for_fetch = reports.clone();
        let result = install_files(
            &manifest,
            &manifest.kit.files,
            &target,
            move |_url, dest, ctx| {
                let cancel = cancel_for_fetch.clone();
                let raw = raw[0].clone();
                async move {
                    std::fs::write(&dest, b"partial").unwrap();
                    ctx.progress(3, Some(raw.len() as u64));
                    cancel.store(true, Ordering::SeqCst);
                    if ctx.is_cancelled() {
                        return Err("TinyASR download cancelled.".to_owned());
                    }
                    Ok(())
                }
            },
            cancel,
            Arc::new(move |progress| reports_for_fetch.lock().unwrap().push(progress)),
        )
        .await;
        assert!(result.is_err());
        assert!(!target.exists());
        assert!(!staging_dir(&target).exists());
        assert_eq!(
            reports.lock().unwrap().last().unwrap().phase,
            TinyAsrPhase::Cancelled
        );
    }

    #[tokio::test]
    async fn mock_error_then_retry_succeeds() {
        let (manifest, raw) = test_manifest(vec![("a.bin", b"hello".to_vec())]);
        let target = temp_dir("retry");
        let attempts = Arc::new(AtomicU64::new(0));
        let make_fetch = |attempts: Arc<AtomicU64>, raw: Vec<Vec<u8>>| {
            move |_url: String, dest: PathBuf, ctx: FetchCtx| {
                let attempts = attempts.clone();
                let raw = raw.clone();
                async move {
                    let attempt = attempts.fetch_add(1, Ordering::SeqCst);
                    if attempt == 0 {
                        std::fs::write(&dest, b"part").unwrap();
                        return Err("network failed".to_owned());
                    }
                    std::fs::write(&dest, &raw[0]).unwrap();
                    ctx.progress(raw[0].len() as u64, Some(raw[0].len() as u64));
                    Ok(())
                }
            }
        };
        let first = install_files(
            &manifest,
            &manifest.kit.files,
            &target,
            make_fetch(attempts.clone(), raw.clone()),
            Arc::new(AtomicBool::new(false)),
            Arc::new(|_| {}),
        )
        .await;
        assert_eq!(first.unwrap_err(), "network failed");
        assert!(!target.exists());
        assert!(!staging_dir(&target).exists());
        let second = install_files(
            &manifest,
            &manifest.kit.files,
            &target,
            make_fetch(attempts.clone(), raw),
            Arc::new(AtomicBool::new(false)),
            Arc::new(|_| {}),
        )
        .await;
        assert!(second.is_ok());
        assert_eq!(std::fs::read(target.join("a.bin")).unwrap(), b"hello");
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        let _ = std::fs::remove_dir_all(&target);
    }

    #[test]
    fn tts_toggle_requires_installed_voice_and_never_reads_other_events() {
        assert!(should_speak_final_report(true, "tiny-ava", true));
        assert!(!should_speak_final_report(false, "tiny-ava", true));
        assert!(!should_speak_final_report(true, "tiny-ava", false));
        assert!(!should_speak_final_report(true, "not-a-voice", true));
        assert!(!should_speak_final_report(true, "", true));
    }

    #[test]
    fn tts_catalog_is_separate_from_tinyasr_and_legacy_cleanup_is_generic() {
        assert!(is_tts("tiny-ava"));
        assert!(tts_spec("tiny-ava").is_some());
        assert!(tts_spec("not-a-voice").is_none());
        let manifest = manifest();
        assert_eq!(manifest.repo_id, "TelegramMessenger/TinyASR");
        assert_eq!(manifest.license, "Apache-2.0");
        // 6.5 MB kit and the 38-pack catalog from the pinned manifest.
        assert_eq!(manifest.kit.size, 6_529_683);
        assert_eq!(manifest.packs.len(), 38);
    }
}
