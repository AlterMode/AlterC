// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optional T1 recipe router: static model2vec embeddings for trigger/query
//! similarity. Never bundled, only loaded after an explicit Install from
//! Settings → Recipes. T0 keeps working when this model or runtime is absent.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use alterc_core::{T0Match, WorkflowRegistry, normalize_text};
use futures_util::StreamExt;
use model2vec_rs::model::StaticModel;
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

use crate::config_store;
use crate::orchestrator;

pub const MODEL_ID: &str = "blink-multilingual-64M-int8";
pub const REPO: &str = "minishlab/blink-multilingual-64M-int8";
pub const REVISION: &str = "6221f95907a4522e78e9e7663ec65bf86edcffa7";
pub const LICENSE: &str = "MIT";
const CONFIG_SIZE: usize = 86;
const TOKENIZER_SIZE: u64 = 11_647_800;
const SAFETENSORS_SIZE: u64 = 64_000_088;
const TOTAL_INSTALL_BYTES: u64 = CONFIG_SIZE as u64 + TOKENIZER_SIZE + SAFETENSORS_SIZE;
const SAFETENSORS_SHA: &str = "728507cfe6788644c6186c18d883c3804468cd14fa317d938a596c12b34df88d";
const TOKENIZER_SHA: &str = "ef35c27d219591f17dede1e0c14f4c5b9ccf5240faad4b1bb24bcbf51470b97d";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouterPhase {
    Idle,
    Downloading,
    Verifying,
    Installed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RouterProgress {
    pub phase: RouterPhase,
    pub done: u64,
    pub total: Option<u64>,
    pub percent: Option<u8>,
    pub error: Option<String>,
}

impl Default for RouterProgress {
    fn default() -> Self {
        Self {
            phase: RouterPhase::Idle,
            done: 0,
            total: None,
            percent: None,
            error: None,
        }
    }
}

impl RouterProgress {
    pub fn is_active(&self) -> bool {
        matches!(
            self.phase,
            RouterPhase::Downloading | RouterPhase::Verifying
        )
    }
}

static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn progress_sender() -> &'static watch::Sender<RouterProgress> {
    static SENDER: OnceLock<watch::Sender<RouterProgress>> = OnceLock::new();
    SENDER.get_or_init(|| watch::channel(RouterProgress::default()).0)
}

fn report_progress(progress: RouterProgress) {
    progress_sender().send_replace(progress);
}

pub fn subscribe_progress() -> watch::Receiver<RouterProgress> {
    progress_sender().subscribe()
}

pub fn progress_snapshot() -> RouterProgress {
    progress_sender().borrow().clone()
}

pub fn is_installing() -> bool {
    BUSY.load(Ordering::SeqCst)
}

/// Stop an in-flight router download. The staging directory is removed and
/// the progress state reports `Cancelled`.
pub fn cancel_install() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Cosine threshold and required lead over the runner-up. Calibrated by the
/// benchmark in `router_benchmark_corpus` (kept conservative: escalation is
/// cheaper than a wrong local action).
pub const MIN_SCORE: f32 = 0.80;
pub const MIN_MARGIN: f32 = 0.03;

pub fn model_dir() -> PathBuf {
    config_store::data_dir().join("models").join(MODEL_ID)
}

pub fn is_installed() -> bool {
    let dir = model_dir();
    dir.join(".installed").is_file()
        && dir.join("config.json").is_file()
        && dir.join("model.safetensors").is_file()
        && dir.join("tokenizer.json").is_file()
}

pub fn remove() -> Result<(), String> {
    if is_installing() {
        return Err("Wait for the router model download to finish before removing it.".to_owned());
    }
    let dir = model_dir();
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|err| format!("Could not remove {}: {err}", dir.display()))?;
    }
    report_progress(RouterProgress::default());
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let output = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .map_err(|err| format!("shasum failed: {err}"))?;
    if !output.status.success() {
        return Err(format!("shasum failed for {}", path.display()));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase())
}

type ProgressReporter = Arc<dyn Fn(RouterProgress) + Send + Sync>;

async fn wait_for_cancel(cancel: Option<&AtomicBool>) {
    match cancel {
        Some(flag) => {
            while !flag.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
        }
        None => std::future::pending::<()>().await,
    }
}

async fn download_file(
    client: &reqwest::Client,
    name: &str,
    dest: &Path,
    base_done: u64,
    report: &ProgressReporter,
    cancel: Option<&AtomicBool>,
) -> Result<u64, String> {
    let url = format!("https://huggingface.co/{REPO}/resolve/{REVISION}/{name}");
    if cancel
        .map(|flag| flag.load(Ordering::SeqCst))
        .unwrap_or(false)
    {
        return Err("Router model download cancelled.".to_owned());
    }
    let request = client
        .get(&url)
        .header(
            "User-Agent",
            format!(
                "AlterC/{} optional-model-install",
                env!("CARGO_PKG_VERSION")
            ),
        )
        .send();
    let response = if cancel.is_some() {
        tokio::select! {
            res = request => res.map_err(|err| format!("Download failed for {name}: {err}"))?,
            _ = wait_for_cancel(cancel) => return Err("Router model download cancelled.".to_owned()),
        }
    } else {
        request
            .await
            .map_err(|err| format!("Download failed for {name}: {err}"))?
    };
    if !response.status().is_success() {
        return Err(format!(
            "Download {name} returned HTTP {}.",
            response.status()
        ));
    }
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|err| format!("Could not write {name}: {err}"))?;
    let mut stream = response.bytes_stream();
    let mut done = 0u64;
    report(RouterProgress {
        phase: RouterPhase::Downloading,
        done: base_done,
        total: Some(TOTAL_INSTALL_BYTES),
        percent: Some(((base_done.min(TOTAL_INSTALL_BYTES) * 100) / TOTAL_INSTALL_BYTES) as u8),
        error: None,
    });
    loop {
        let next = if cancel.is_some() {
            tokio::select! {
                next = stream.next() => next,
                _ = wait_for_cancel(cancel) => return Err("Router model download cancelled.".to_owned()),
            }
        } else {
            stream.next().await
        };
        let chunk = match next {
            None => break,
            Some(chunk) => chunk.map_err(|err| format!("Read failed for {name}: {err}"))?,
        };
        file.write_all(&chunk)
            .await
            .map_err(|err| format!("Could not write {name}: {err}"))?;
        done += chunk.len() as u64;
        let total_done = base_done.saturating_add(done);
        report(RouterProgress {
            phase: RouterPhase::Downloading,
            done: total_done,
            total: Some(TOTAL_INSTALL_BYTES),
            percent: Some(
                ((total_done.min(TOTAL_INSTALL_BYTES) * 100) / TOTAL_INSTALL_BYTES) as u8,
            ),
            error: None,
        });
    }
    file.flush()
        .await
        .map_err(|err| format!("Could not finish {name}: {err}"))?;
    Ok(done)
}

async fn download_optional(
    client: &reqwest::Client,
    name: &str,
    dest: &Path,
) -> Result<(), String> {
    let url = format!("https://huggingface.co/{REPO}/resolve/{REVISION}/{name}");
    let response = client
        .get(&url)
        .header(
            "User-Agent",
            format!(
                "AlterC/{} optional-model-install",
                env!("CARGO_PKG_VERSION")
            ),
        )
        .send()
        .await
        .map_err(|err| format!("Download failed for {name}: {err}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Download {name} returned HTTP {}.",
            response.status()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|err| format!("Read failed for {name}: {err}"))?;
    std::fs::write(dest, &bytes).map_err(|err| format!("Could not write {name}: {err}"))
}

/// Explicit Install action. Downloads into a sibling temp directory, verifies
/// sizes and SHA-256, then swaps atomically; an existing install stays intact
/// when anything fails. Progress is published to a global watch channel so
/// switching Settings sections or re-rendering does not cancel or hide it.
pub async fn install() -> Result<(), String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Router model is already downloading.".to_owned());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let report: ProgressReporter = Arc::new(|progress| report_progress(progress));
    report(RouterProgress {
        phase: RouterPhase::Downloading,
        done: 0,
        total: Some(TOTAL_INSTALL_BYTES),
        percent: Some(0),
        error: None,
    });
    let result = install_to_with_report(&model_dir(), report.clone(), Some(&CANCEL)).await;
    match &result {
        Ok(()) => report(RouterProgress {
            phase: RouterPhase::Installed,
            done: TOTAL_INSTALL_BYTES,
            total: Some(TOTAL_INSTALL_BYTES),
            percent: Some(100),
            error: None,
        }),
        Err(err) if CANCEL.load(Ordering::SeqCst) => report(RouterProgress {
            phase: RouterPhase::Cancelled,
            done: 0,
            total: Some(TOTAL_INSTALL_BYTES),
            percent: None,
            error: None,
        }),
        Err(err) => report(RouterProgress {
            phase: RouterPhase::Failed,
            done: 0,
            total: Some(TOTAL_INSTALL_BYTES),
            percent: None,
            error: Some(err.clone()),
        }),
    }
    CANCEL.store(false, Ordering::SeqCst);
    BUSY.store(false, Ordering::SeqCst);
    result
}

/// Direct install into an explicit target used by tests/benchmarks. Does not
/// publish global progress; callers can wrap with [`install_to_with_report`].
pub async fn install_to(target: &Path) -> Result<(), String> {
    install_to_with_report(target, Arc::new(|_| {}), None).await
}

async fn install_to_with_report(
    target: &Path,
    report: ProgressReporter,
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    let parent = target.parent().ok_or("model directory has no parent")?;
    std::fs::create_dir_all(parent).map_err(|err| format!("create {}: {err}", parent.display()))?;
    let tmp = target.with_extension("installing");
    if tmp.exists() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    std::fs::create_dir_all(&tmp).map_err(|err| err.to_string())?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|err| err.to_string())?;

    let cancelled = |cancel: Option<&AtomicBool>| {
        cancel
            .map(|flag| flag.load(Ordering::SeqCst))
            .unwrap_or(false)
    };
    let result: Result<(), String> = async {
        if cancelled(cancel) {
            return Err("Router model download cancelled.".to_owned());
        }
        // config.json first so we can reject an unexpected schema early.
        let config_done = download_file(
            &client,
            "config.json",
            &tmp.join("config.json"),
            0,
            &report,
            cancel,
        )
        .await?;
        let config_bytes = std::fs::metadata(tmp.join("config.json"))
            .map(|m| m.len() as usize)
            .unwrap_or(0);
        if config_bytes != CONFIG_SIZE {
            return Err(format!(
                "config.json size mismatch ({} bytes, expected {CONFIG_SIZE}).",
                config_bytes
            ));
        }
        if cancelled(cancel) {
            return Err("Router model download cancelled.".to_owned());
        }
        let tokenizer_done = download_file(
            &client,
            "tokenizer.json",
            &tmp.join("tokenizer.json"),
            config_done,
            &report,
            cancel,
        )
        .await?;
        if cancelled(cancel) {
            return Err("Router model download cancelled.".to_owned());
        }
        let model_done = download_file(
            &client,
            "model.safetensors",
            &tmp.join("model.safetensors"),
            config_done.saturating_add(tokenizer_done),
            &report,
            cancel,
        )
        .await?;
        let _ = model_done;
        report(RouterProgress {
            phase: RouterPhase::Verifying,
            done: TOTAL_INSTALL_BYTES,
            total: Some(TOTAL_INSTALL_BYTES),
            percent: Some(100),
            error: None,
        });
        let tok = sha256_file(&tmp.join("tokenizer.json"))?;
        if tok != TOKENIZER_SHA {
            return Err(format!(
                "tokenizer.json SHA-256 mismatch ({tok}). Refusing to install."
            ));
        }
        let weights = sha256_file(&tmp.join("model.safetensors"))?;
        if weights != SAFETENSORS_SHA {
            return Err(format!(
                "model.safetensors SHA-256 mismatch ({weights}). Refusing to install."
            ));
        }
        let _ = download_optional(&client, "README.md", &tmp.join("README.md")).await;
        std::fs::write(
            tmp.join("SOURCE.txt"),
            format!(
                "{MODEL_ID}\nrepo: https://huggingface.co/{REPO}\nrevision: {REVISION}\nlicense: {LICENSE}\nweight sha256: {SAFETENSORS_SHA}\ntokenizer sha256: {TOKENIZER_SHA}\n"
            ),
        )
        .map_err(|err| err.to_string())?;
        std::fs::write(tmp.join(".installed"), "ok\n").map_err(|err| err.to_string())?;
        // Keep the previous good install until the verified directory is ready.
        if target.exists() {
            let old = target.with_extension("old");
            if old.exists() {
                let _ = std::fs::remove_dir_all(&old);
            }
            std::fs::rename(target, &old).map_err(|err| format!("swap old model: {err}"))?;
            match std::fs::rename(&tmp, target) {
                Ok(()) => {
                    let _ = std::fs::remove_dir_all(&old);
                }
                Err(err) => {
                    let _ = std::fs::rename(&old, target);
                    return Err(format!("could not activate new model: {err}"));
                }
            }
        } else {
            std::fs::rename(&tmp, target).map_err(|err| format!("activate model: {err}"))?;
        }
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

#[derive(Clone, Debug, PartialEq)]
pub enum T1Match {
    None,
    One { workflow_id: String, score: f32 },
    Ambiguous { candidates: Vec<String> },
}

static MODEL: OnceLock<Mutex<Option<(PathBuf, StaticModel)>>> = OnceLock::new();

fn load_cached() -> Result<Option<StaticModel>, String> {
    let Some(dir) = installed_dir() else {
        return Ok(None);
    };
    let cell = MODEL.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().map_err(|_| "router lock poisoned".to_owned())?;
    if let Some((path, model)) = guard.as_ref() {
        if path == &dir {
            return Ok(Some(model.clone()));
        }
    }
    let model = StaticModel::from_pretrained(&dir, None, Some(true), None)
        .map_err(|err| format!("router model load failed: {err}"))?;
    *guard = Some((dir, model.clone()));
    Ok(Some(model))
}

fn installed_dir() -> Option<PathBuf> {
    if !is_installed() {
        return None;
    }
    let dir = model_dir();
    // The checksum is verified at install time; skip a truncated/replaced file.
    let weights_ok = dir
        .join("model.safetensors")
        .metadata()
        .map(|m| m.len() as usize == 64_000_088)
        .unwrap_or(false);
    let tok_ok = dir
        .join("tokenizer.json")
        .metadata()
        .map(|m| m.len() as usize == 11_647_800)
        .unwrap_or(false);
    (weights_ok && tok_ok).then_some(dir)
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return -1.0;
    }
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        -1.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

fn has_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| {
        let norm = normalize_text(needle).to_lowercase();
        !norm.is_empty() && haystack.contains(&norm)
    })
}

/// Deterministic multilingual intent rules for the small, safe set of
/// parameterless system-settings workflows. These run without any model or
/// download and are the primary T1 path; Blink similarity remains the
/// fallback for paraphrases the rules do not cover.
pub fn rule_workflow_id(input: &str) -> Option<&'static str> {
    let q = normalize_text(input).to_lowercase();
    if q.is_empty() {
        return None;
    }
    let dark = [
        "dark mode",
        "dark appearance",
        "dark theme",
        "night mode",
        "night theme",
        "حالت شب",
        "حالت تیره",
        "حالت تاریک",
        "دارک مود",
        "الوضع الداكن",
        "الوضع الليلي",
        "الوضع المظلم",
        "深色模式",
        "深色外观",
        "暗色模式",
        "夜间模式",
    ];
    let appearance_context = [
        "appearance",
        "theme",
        "mode",
        "ظاهر",
        "حالت",
        "المظهر",
        "الوضع",
        "模式",
        "外观",
        "主题",
    ];
    if has_any(&q, &dark)
        || (has_any(&q, &["深色", "暗色", "夜间", "مظلم", "داكن"])
            && has_any(&q, &appearance_context))
    {
        return Some("set-appearance-dark");
    }
    let light = [
        "light mode",
        "light appearance",
        "light theme",
        "day mode",
        "حالت روشن",
        "حالت روز",
        "الوضع الفاتح",
        "الوضع النهاري",
        "浅色模式",
        "浅色外观",
        "日间模式",
    ];
    if has_any(&q, &light)
        || (has_any(&q, &["浅色", "亮色", "日间", "فاتح", "نهاري"])
            && has_any(&q, &appearance_context))
    {
        return Some("set-appearance-light");
    }
    let open_intent = [
        "open",
        "show",
        "where",
        "find",
        "change",
        "switch",
        "panel",
        "controls",
        "settings",
        "preferences",
        "page",
        "باز",
        "نشان",
        "کجا",
        "تغییر",
        "پنل",
        "تنظیمات",
        "افتح",
        "فتح",
        "أظهر",
        "أين",
        "غيّر",
        "إعدادات",
        "打开",
        "显示",
        "哪里",
        "更改",
        "设置",
        "页面",
    ];
    if !has_any(&q, &open_intent) {
        return None;
    }
    let panes: &[(&str, &[&str])] = &[
        (
            "open-privacy-settings",
            &[
                "privacy",
                "private controls",
                "حریم خصوصی",
                "الخصوصية",
                "الخصوصیه",
                "隐私",
            ],
        ),
        (
            "open-keyboard-settings",
            &["keyboard", "کیبورد", "صفحه کلید", "لوحة المفاتيح", "键盘"],
        ),
        (
            "open-network-settings",
            &[
                "wifi",
                "wi-fi",
                "wireless",
                "network",
                "وای فای",
                "شبکه",
                "الشبكة",
                "واي فاي",
                "网络",
                "无线",
            ],
        ),
        (
            "open-sound-settings",
            &[
                "sound",
                "audio",
                "output volume",
                "صدا",
                "بلندی صدا",
                "الصوت",
                "声音",
                "音量",
            ],
        ),
        (
            "open-accessibility-settings",
            &[
                "accessibility",
                "دسترسی پذیری",
                "إمكانية الوصول",
                "辅助功能",
            ],
        ),
        (
            "open-microphone-settings",
            &["microphone", "میکروفون", "الميكروفون", "麦克风"],
        ),
        (
            "open-display-settings",
            &["display", "monitor", "نمایشگر", "الشاشة", "显示器", "屏幕"],
        ),
        (
            "open-appearance-settings",
            &["appearance", "theme", "ظاهر", "المظهر", "外观", "主题"],
        ),
    ];
    for (workflow_id, needles) in panes {
        if has_any(&q, needles) {
            return Some(workflow_id);
        }
    }
    None
}

/// Rules-first T1 matching against an explicit registry; no model needed.
pub fn route_rules(input: &str, registry: &WorkflowRegistry) -> T1Match {
    let Some(workflow_id) = rule_workflow_id(input) else {
        return T1Match::None;
    };
    match registry
        .find(workflow_id)
        .filter(|workflow| workflow.enabled)
    {
        Some(workflow) if workflow.validate().is_ok() => T1Match::One {
            workflow_id: workflow.id.clone(),
            score: 1.0,
        },
        _ => T1Match::None,
    }
}

fn log_route(source: &str, result: &T1Match) {
    match result {
        T1Match::One { workflow_id, score } => {
            eprintln!("ROUTER_ROUTE source={source} workflow={workflow_id} score={score:.3}");
        }
        T1Match::Ambiguous { candidates } => {
            eprintln!("ROUTER_ROUTE source={source} ambiguous={candidates:?}");
        }
        T1Match::None => {
            eprintln!("ROUTER_ROUTE source={source} outcome=none");
        }
    }
}

/// Lazy routes-first T1 route: deterministic rules always run, then the
/// optional installed model (never downloaded here) is used as fallback.
pub fn route(input: &str, registry: &WorkflowRegistry) -> T1Match {
    let by_rule = route_rules(input, registry);
    if !matches!(by_rule, T1Match::None) {
        log_route("rule", &by_rule);
        return by_rule;
    }
    if !is_installed() {
        log_route("none", &T1Match::None);
        return T1Match::None;
    }
    let model = match load_cached() {
        Ok(Some(model)) => model,
        Ok(None) => {
            log_route("none", &T1Match::None);
            return T1Match::None;
        }
        Err(err) => {
            eprintln!("optional router unavailable, using planner fallback: {err}");
            log_route("none", &T1Match::None);
            return T1Match::None;
        }
    };
    let result = route_with_model(&model, input, registry);
    log_route("blink", &result);
    result
}

pub fn route_with_model(model: &StaticModel, input: &str, registry: &WorkflowRegistry) -> T1Match {
    let query = normalize_text(input);
    if query.is_empty() {
        return T1Match::None;
    }
    let q = model.encode_single(&query);
    let mut scored: Vec<(f32, String)> = Vec::new();
    for workflow in registry.enabled() {
        if workflow.params.values().any(|spec| spec.required) {
            // Slot-filling workflows need T2 even if embeddings look close.
            continue;
        }
        let mut triggers: Vec<String> = workflow
            .triggers
            .iter()
            .map(|t| normalize_text(t))
            .filter(|t| !t.is_empty())
            .collect();
        triggers.sort();
        triggers.dedup();
        if triggers.is_empty() {
            continue;
        }
        let refs: Vec<String> = triggers.clone();
        let embeddings = model.encode(&refs);
        let best = embeddings
            .iter()
            .map(|e| cosine(&q, e))
            .fold(-1.0f32, f32::max);
        scored.push((best, workflow.id.clone()));
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let Some((top_score, top_id)) = scored.first().cloned() else {
        return T1Match::None;
    };
    if top_score < MIN_SCORE {
        return T1Match::None;
    }
    let second = scored.get(1).map(|(s, _)| *s).unwrap_or(-1.0);
    if top_score - second < MIN_MARGIN {
        let mut candidates = vec![top_id.clone()];
        for (score, id) in scored.iter().skip(1) {
            if top_score - *score < MIN_MARGIN {
                candidates.push(id.clone());
            }
        }
        return T1Match::Ambiguous { candidates };
    }
    T1Match::One {
        workflow_id: top_id,
        score: top_score,
    }
}

/// Registry-level helper used by the orchestrator. Keeps T0 exact matching
/// first; rules run without any model, and Blink is an optional fallback.
pub fn t1_route(input: &str) -> T1Match {
    let (registry, _) = orchestrator::load_registry();
    route(input, &registry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn cosine_is_bounded_and_handles_shape_mismatch() {
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!((cosine(&[1.0, 0.0], &[0.0, 1.0])).abs() < 1e-6);
        assert_eq!(cosine(&[1.0], &[1.0, 2.0]), -1.0);
        assert_eq!(cosine(&[], &[]), -1.0);
    }

    #[test]
    fn deterministic_rules_cover_multilingual_paraphrases_without_a_model() {
        let registry = WorkflowRegistry::builtin();
        let cases: &[(&str, Option<&str>)] = &[
            (
                "please open the appearance panel",
                Some("open-appearance-settings"),
            ),
            (
                "show me where the privacy controls live",
                Some("open-privacy-settings"),
            ),
            (
                "تنظیمات ظاهر را برایم باز کن",
                Some("open-appearance-settings"),
            ),
            ("می‌خواهم حالت شب را روشن کنم", Some("set-appearance-dark")),
            ("حالت روز را فعال کن", Some("set-appearance-light")),
            (
                "افتح إعدادات الخصوصية من فضلك",
                Some("open-privacy-settings"),
            ),
            (
                "قم بتبديل المظهر إلى الوضع الداكن",
                Some("set-appearance-dark"),
            ),
            ("请帮我把外观切换到浅色", Some("set-appearance-light")),
            ("打开键盘设置页面", Some("open-keyboard-settings")),
            ("open sound preferences", Some("open-sound-settings")),
            ("where do i change my wifi", Some("open-network-settings")),
            ("turn on dark appearance", Some("set-appearance-dark")),
            ("switch macOS to night theme", Some("set-appearance-dark")),
            ("open display settings", Some("open-display-settings")),
            (
                "write an email to my manager about the quarterly report",
                None,
            ),
            ("find a good italian restaurant near me", None),
            ("خرید شیر و نان از سوپرمارکت", None),
            ("لخّص لي هذا المقال الطويل", None),
            ("帮我写一段 Python 代码", None),
        ];
        for (input, expected) in cases {
            let got = route_rules(input, &registry);
            let got_id = match &got {
                T1Match::One { workflow_id, .. } => Some(workflow_id.as_str()),
                _ => None,
            };
            assert_eq!(got_id, *expected, "rule route for {input:?}");
        }
    }

    #[test]
    fn no_router_model_means_no_t1_route_locally_but_rules_still_work() {
        // Rules are local and model-free; without an installed model only the
        // rule corpus matches, never unrelated text.
        let registry = WorkflowRegistry::builtin();
        let ruled = route("switch macOS to night theme", &registry);
        assert!(
            matches!(ruled, T1Match::One { workflow_id, .. } if workflow_id == "set-appearance-dark")
        );
        let fallback = route("summarize the quarterly report", &registry);
        assert_eq!(fallback, T1Match::None);
    }

    #[test]
    fn manifest_constants_are_pinned() {
        assert_eq!(REVISION.len(), 40);
        assert_eq!(SAFETENSORS_SHA.len(), 64);
        assert_eq!(TOKENIZER_SHA.len(), 64);
        assert_eq!(MODEL_ID, "blink-multilingual-64M-int8");
    }

    /// Explicit benchmark: downloads the pinned optional model into a temp
    /// directory (not the user's installed models), measures routing latency
    /// and quality on a fixed fa/en/ar/zh corpus, then removes it. Run with:
    /// `cargo test -p alterc-desktop --bin alterc-desktop router_benchmark_corpus -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn router_benchmark_corpus() {
        let dir = std::env::temp_dir().join("alterc-router-bench-blink");
        let _ = std::fs::remove_dir_all(&dir);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(install_to(&dir))
            .expect("download + checksum pin");
        let load_start = Instant::now();
        let model = StaticModel::from_pretrained(&dir, None, Some(true), None).expect("load model");
        let load_ms = load_start.elapsed().as_millis();
        let registry = WorkflowRegistry::builtin();

        // Paraphrases that are NOT literal triggers, four languages, plus
        // unrelated sentences that must stay unmatched (T2).
        let cases: &[(&str, Option<&str>)] = &[
            (
                "please open the appearance panel",
                Some("open-appearance-settings"),
            ),
            (
                "show me where the privacy controls live",
                Some("open-privacy-settings"),
            ),
            (
                "تنظیمات ظاهر را برایم باز کن",
                Some("open-appearance-settings"),
            ),
            ("می‌خواهم حالت شب را روشن کنم", Some("set-appearance-dark")),
            ("حالت روز را فعال کن", Some("set-appearance-light")),
            (
                "افتح إعدادات الخصوصية من فضلك",
                Some("open-privacy-settings"),
            ),
            (
                "قم بتبديل المظهر إلى الوضع الداكن",
                Some("set-appearance-dark"),
            ),
            ("请帮我把外观切换到浅色", Some("set-appearance-light")),
            ("打开键盘设置页面", Some("open-keyboard-settings")),
            ("open sound preferences", Some("open-sound-settings")),
            ("where do i change my wifi", Some("open-network-settings")),
            ("turn on dark appearance", Some("set-appearance-dark")),
            (
                "write an email to my manager about the quarterly report",
                None,
            ),
            ("find a good italian restaurant near me", None),
            ("خرید شیر و نان از سوپرمارکت", None),
            ("لخّص لي هذا المقال الطويل", None),
            ("帮我写一段 Python 代码", None),
        ];
        let mut passed = 0usize;
        let mut false_local = 0usize;
        let mut negatives = 0usize;
        let mut latencies = Vec::new();
        for (query, expected) in cases {
            let start = Instant::now();
            let got = route_with_model(&model, query, &registry);
            latencies.push(start.elapsed().as_micros() as u64);
            let got_id = match &got {
                T1Match::One { workflow_id, .. } => Some(workflow_id.as_str()),
                _ => None,
            };
            let ok = got_id == *expected;
            if ok {
                passed += 1;
            }
            if expected.is_none() {
                negatives += 1;
                if got_id.is_some() {
                    false_local += 1;
                }
            }
            println!("BENCH {query:?} => {got:?} expected={expected:?}");
        }
        latencies.sort_unstable();
        let p50 = latencies[latencies.len() / 2] as f64 / 1000.0;
        let p95 = latencies[(latencies.len() * 95) / 100] as f64 / 1000.0;
        println!(
            "ROUTER_BENCH cases={} passed={} false_local={}/{} load_ms={} route_p50_ms={p50:.2} route_p95_ms={p95:.2}",
            cases.len(),
            passed,
            false_local,
            negatives,
            load_ms
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
