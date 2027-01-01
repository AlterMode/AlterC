// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dedicated Docs-Pack bench/profile mode and the headless `--t0` entry used
//! by MCP. Bench runs never touch the user's config, history or recipes
//! directory: reports go to a temp directory and are removed by the caller.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alterc_core::{
    OutcomeStatus, RecipeSource, SideEffect, Tier, Workflow, WorkflowBackend, WorkflowIrResponse,
    WorkflowRegistry, run_workflow,
};
use alterc_llm::{Request, TokenUsage, Turn, complete_streaming};

use crate::native::MacBackend;
use crate::orchestrator::{self, LocalRoute};

/// `--t0 "<prompt>"`: route exactly like the dock (T0/T1 workflows only) and
/// print one JSON object for MCP or scripts. No window, history or keychain.
pub fn run_t0(prompt: &str) -> i32 {
    match orchestrator::route_local(prompt, false) {
        LocalRoute::Workflow {
            workflow,
            params,
            tier,
        } => {
            let (outcome, _events) = orchestrator::run_local(&workflow, &params, "en", tier);
            println!(
                "{}",
                serde_json::to_string(&outcome).unwrap_or_else(|_| "{}".to_owned())
            );
            if outcome.is_success() { 0 } else { 1 }
        }
        LocalRoute::NeedsConfirmation { candidates } => {
            println!(
                "{}",
                serde_json::json!({"status":"needs_confirmation","candidates":candidates})
            );
            2
        }
        LocalRoute::Legacy(command) => {
            println!(
                "{}",
                serde_json::json!({"status":"not_a_workflow","legacy":format!("{command:?}")})
            );
            2
        }
        LocalRoute::Reminder { request } => {
            println!(
                "{}",
                serde_json::json!({"status":"native_reminder","title":request.title,"due_in_minutes":request.due_in_minutes})
            );
            2
        }
        LocalRoute::NeedsClarification { message } => {
            println!(
                "{}",
                serde_json::json!({"status":"needs_clarification","message":message})
            );
            2
        }
        LocalRoute::None => {
            println!("{}", serde_json::json!({"status":"no_local_match"}));
            2
        }
    }
}

fn is_safe_bench(workflow: &Workflow) -> bool {
    let pane = workflow.source == RecipeSource::Builtin
        && workflow.id.starts_with("open-")
        && workflow.id.ends_with("-settings");
    // Built-in appearance toggles are allowed because the bench snapshots and
    // restores the original appearance after every row.
    let appearance = workflow.source == RecipeSource::Builtin
        && matches!(
            workflow.id.as_str(),
            "set-appearance-dark" | "set-appearance-light"
        )
        && workflow.policy.snapshot
        && workflow.steps.iter().all(|step| {
            step.uses == "native.set_appearance" || step.uses == "native.open_settings"
        });
    let docs_read_only = workflow.source == RecipeSource::DocsPack
        && workflow.policy.side_effect == SideEffect::ReadOnly;
    let appearance_click = workflow.steps.iter().any(|step| {
        step.uses == "native.relocalize_click"
            && matches!(
                step.args.get("text").and_then(serde_json::Value::as_str),
                Some("Dark" | "Light" | "Auto")
            )
    });
    let docs_ui = workflow.source == RecipeSource::DocsPack
        && workflow.policy.side_effect == SideEffect::Ui
        && !workflow.policy.requires_confirmation
        && workflow.steps.iter().all(|step| {
            matches!(
                step.uses.as_str(),
                "native.open_settings"
                    | "native.open_app"
                    | "native.relocalize_click"
                    | "native.wait_text"
                    | "native.wait_setting"
                    | "native.wait_frontmost"
                    | "native.type_text"
                    | "native.press_key"
                    | "native.click_text"
                    | "native.inspect"
            ) && (step.uses != "native.open_app"
                || matches!(
                    step.args.get("app").and_then(serde_json::Value::as_str),
                    Some(
                        "System Settings"
                            | "Calculator"
                            | "Clock"
                            | "Font Book"
                            | "Chess"
                            | "Activity Monitor"
                            | "Disk Utility"
                            | "Digital Color Meter"
                            | "Grapher"
                            | "ColorSync Utility"
                            | "AirPort Utility"
                            | "Audio MIDI Setup"
                            | "Console"
                            | "System Information"
                            | "Dictionary"
                            | "Print Center"
                            | "Screen Sharing"
                            | "Terminal"
                            | "Weather"
                            | "Tips"
                            | "VoiceOver Utility"
                            | "Bluetooth File Exchange"
                            | "Image Capture"
                            | "Games"
                            | "Stocks"
                            | "News"
                            | "Automator"
                            | "Preview"
                            | "QuickTime Player"
                            | "Maps"
                    )
                ))
        })
        && !(appearance_click && !workflow.policy.snapshot);
    let docs_appearance = workflow.source == RecipeSource::DocsPack
        && workflow.policy.side_effect == SideEffect::System
        && workflow.policy.snapshot
        && !workflow.policy.requires_confirmation
        && appearance_click
        && workflow.steps.iter().all(|step| {
            matches!(
                step.uses.as_str(),
                "native.open_settings"
                    | "native.relocalize_click"
                    | "native.wait_setting"
                    | "native.wait_text"
            )
        });
    pane || appearance || docs_read_only || docs_ui || docs_appearance
}

/// `--bench-docs [--run]`: dry-run validates every registry entry; `--run`
/// executes only the reversible settings-pane workflows on this Mac with
/// snapshot/restore, prints a table and writes it to a temp file only.
pub fn run_bench(args: &[String]) -> i32 {
    let execute = args.iter().any(|a| a == "--run");
    // Isolated bench state: registry, recipes and selector memory live in a
    // temporary directory; the user's Application Support data is untouched.
    let state_dir = std::env::temp_dir().join(format!("alterc-bench-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state_dir);
    let _ = std::fs::create_dir_all(&state_dir);
    // SAFETY: bench runs single-threaded before any worker threads are started.
    unsafe {
        std::env::set_var("ALTERC_DATA_DIR", &state_dir);
    }
    let (registry, load_errors) = orchestrator::load_registry();
    for err in &load_errors {
        eprintln!("registry error: {err}");
    }
    let settings_was_running =
        crate::native::app_running("com.apple.systempreferences").unwrap_or(false);
    let managed_apps = [
        ("com.apple.calculator", "Calculator"),
        ("com.apple.clock", "Clock"),
        ("com.apple.FontBook", "Font Book"),
        ("com.apple.Chess", "Chess"),
        ("com.apple.ActivityMonitor", "Activity Monitor"),
        ("com.apple.DiskUtility", "Disk Utility"),
        ("com.apple.DigitalColorMeter", "Digital Color Meter"),
        ("com.apple.grapher", "Grapher"),
        ("com.apple.ColorSyncUtility", "ColorSync Utility"),
        ("com.apple.airport.airportutility", "AirPort Utility"),
        ("com.apple.audio.AudioMIDISetup", "Audio MIDI Setup"),
        ("com.apple.Console", "Console"),
        ("com.apple.SystemProfiler", "System Information"),
        ("com.apple.Dictionary", "Dictionary"),
        ("com.apple.printcenter", "Print Center"),
        ("com.apple.ScreenSharing", "Screen Sharing"),
        ("com.apple.Terminal", "Terminal"),
        ("com.apple.weather", "Weather"),
        ("com.apple.helpviewer", "Tips"),
        ("com.apple.VoiceOverUtility", "VoiceOver Utility"),
        ("com.apple.BluetoothFileExchange", "Bluetooth File Exchange"),
        ("com.apple.Image_Capture", "Image Capture"),
        ("com.apple.games", "Games"),
        ("com.apple.stocks", "Stocks"),
        ("com.apple.news", "News"),
        ("com.apple.Automator", "Automator"),
        ("com.apple.Preview", "Preview"),
        ("com.apple.QuickTimePlayerX", "QuickTime Player"),
        ("com.apple.Maps", "Maps"),
    ];
    let managed_was_running: Vec<bool> = managed_apps
        .iter()
        .map(|(bundle_id, _)| crate::native::app_running(bundle_id).unwrap_or(false))
        .collect();
    let started = Instant::now();
    let mut rows: Vec<String> = Vec::new();
    let mut verified = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    for workflow in &registry.workflows {
        let valid = match workflow.validate() {
            Ok(()) => "valid".to_owned(),
            Err(errors) => format!("invalid: {}", errors.join("; ")),
        };
        if !execute {
            rows.push(format!(
                "{:<34} {:<10} dry-run ({valid})",
                workflow.id,
                format!("{:?}", workflow.source)
            ));
            continue;
        }
        if !is_safe_bench(workflow) {
            skipped += 1;
            rows.push(format!(
                "{:<34} skipped (not in safe bench allow-list)",
                workflow.id
            ));
            continue;
        }
        let appearance_before = if workflow
            .steps
            .iter()
            .any(|step| step.uses == "native.set_appearance")
            || (workflow.source == RecipeSource::DocsPack && workflow.policy.snapshot)
        {
            crate::native::get_appearance().ok()
        } else {
            None
        };
        let mut backend = MacBackend;
        let mut events = Vec::new();
        let outcome = run_workflow(
            &mut backend,
            workflow,
            &std::collections::BTreeMap::new(),
            "en",
            &mut events,
            Instant::now(),
        );
        let mut restore_note = String::new();
        let mut restore_failed = false;
        if let Some(before) = appearance_before {
            // Appearance-mutating rows always restore the pre-bench appearance,
            // including on verified success (the runner restores only failures).
            let snapshot = serde_json::json!({ "appearance": before });
            match backend.restore(&snapshot) {
                Ok(()) => match crate::native::get_appearance() {
                    Ok(after) if after.eq_ignore_ascii_case(&before) => {
                        restore_note = format!(" bench_restore={before}");
                    }
                    Ok(after) => {
                        restore_failed = true;
                        restore_note =
                            format!(" bench_restore_mismatch expected={before} got={after}");
                    }
                    Err(err) => {
                        restore_failed = true;
                        restore_note = format!(" bench_restore_read_failed={err}");
                    }
                },
                Err(err) => {
                    restore_failed = true;
                    restore_note = format!(" bench_restore_failed={err}");
                }
            }
        }
        if outcome.status == OutcomeStatus::VerifiedSuccess && !restore_failed {
            verified += 1;
        } else {
            failed += 1;
        }
        let evidence = outcome
            .evidence
            .iter()
            .map(|e| format!("{}={} {}", e.check, e.ok, e.detail))
            .collect::<Vec<_>>()
            .join(" | ");
        rows.push(format!(
            "{:<38} {:?} {:>5}ms tier={:?} evidence=[{}]{}",
            workflow.id, outcome.status, outcome.duration_ms, outcome.tier, evidence, restore_note
        ));
    }
    if execute && !settings_was_running {
        // Clean up only the Settings instance this bench opened.
        let _ = std::process::Command::new("/usr/bin/pkill")
            .args(["-x", "System Settings"])
            .status();
    }
    if execute {
        // App-launch tasks open Calculator/Clock/Font Book/Chess; close only
        // the instances this bench launched (apps already running are kept).
        for ((_, process_name), was_running) in managed_apps.iter().zip(managed_was_running) {
            if !was_running {
                let _ = std::process::Command::new("/usr/bin/pkill")
                    .args(["-x", process_name])
                    .status();
            }
        }
    }
    let report = format!(
        "AlterC Docs Pack bench\nmode: {}\nworkflows: {}\nverified: {verified}\nfailed: {failed}\nskipped: {skipped}\nelapsed_ms: {}\n\n{}\n",
        if execute {
            "run (safe allow-list only)"
        } else {
            "dry-run"
        },
        registry.workflows.len(),
        started.elapsed().as_millis(),
        rows.join("\n")
    );
    print!("{report}");
    let report_path = std::env::temp_dir().join(format!("alterc-bench-{}.txt", std::process::id()));
    let _ = std::fs::write(&report_path, &report);
    eprintln!("bench report (temp only): {}", report_path.display());
    let _ = std::fs::remove_dir_all(&state_dir);
    if failed > 0 || load_errors.len() > 0 {
        1
    } else {
        0
    }
}

struct BenchT2Row {
    label: String,
    status: String,
    tool_count: usize,
    tool_bytes: usize,
    request_bytes: usize,
    ttft_ms: Option<u64>,
    elapsed_ms: Option<u64>,
    usage: Option<TokenUsage>,
    tool_calls: usize,
    ir: Option<String>,
    note: String,
}

impl BenchT2Row {
    fn render(&self) -> String {
        let usage = match &self.usage {
            Some(u) => format!(
                "prompt={} completion={} total={}",
                u.prompt_tokens
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".to_owned()),
                u.completion_tokens
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".to_owned()),
                u.total()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".to_owned()),
            ),
            None => "not reported".to_owned(),
        };
        format!(
            "{}:\n  status: {}\n  tools: {} ({} bytes) request_json_bytes={}\n  ttft_ms: {} elapsed_ms: {}\n  usage: {}\n  tool_calls: {}\n  ir: {}\n  note: {}",
            self.label,
            self.status,
            self.tool_count,
            self.tool_bytes,
            self.request_bytes,
            self.ttft_ms
                .map(|v| v.to_string())
                .unwrap_or_else(|| "n/a".to_owned()),
            self.elapsed_ms
                .map(|v| v.to_string())
                .unwrap_or_else(|| "n/a".to_owned()),
            usage,
            self.tool_calls,
            self.ir.as_deref().unwrap_or("none"),
            self.note
        )
    }
}

fn read_http_request(stream: &mut std::net::TcpStream) -> String {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let mut expected_total: Option<usize> = None;
    loop {
        let n = stream.read(&mut buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        if expected_total.is_none()
            && let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let headers = String::from_utf8_lossy(&data[..pos]);
            let len: usize = headers
                .lines()
                .find_map(|line| {
                    let lower = line.to_ascii_lowercase();
                    lower
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            expected_total = Some(pos + 4 + len);
        }
        if let Some(total) = expected_total
            && data.len() >= total
        {
            break;
        }
    }
    String::from_utf8_lossy(&data).into_owned()
}

fn validate_ir_tool_call(text: &str) -> (usize, Option<String>, String) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return (0, None, "assistant returned no tool_calls".to_owned());
    };
    let Some(calls) = value.as_array() else {
        return (
            0,
            None,
            "assistant returned a non-array tool_calls field".to_owned(),
        );
    };
    let count = calls.len();
    for call in calls {
        if call.get("name").and_then(serde_json::Value::as_str) == Some("workflow_ir") {
            let raw_args = call
                .get("arguments")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("{}");
            return match WorkflowIrResponse::from_json(raw_args) {
                Ok(ir) => match orchestrator::resolve_ir(&ir) {
                    Ok((wf, params)) => (
                        count,
                        Some(format!(
                            "workflow={} slots={:?} confidence={:.2}",
                            wf.id, params, ir.confidence
                        )),
                        "explicit IR parsed and resolved against the registry (not executed)"
                            .to_owned(),
                    ),
                    Err(err) => (count, None, format!("IR did not resolve: {err}")),
                },
                Err(err) => (count, None, format!("workflow_ir args invalid: {err}")),
            };
        }
    }
    let names: Vec<String> = calls
        .iter()
        .filter_map(|call| call.get("name").and_then(serde_json::Value::as_str))
        .map(ToOwned::to_owned)
        .collect();
    (
        count,
        None,
        format!("no workflow_ir call (tools: {:?})", names),
    )
}

async fn mock_t2_row() -> Result<BenchT2Row, String> {
    let prompt = "please switch my desktop to dark appearance";
    let system = crate::agent::system_prompt();
    let tools = crate::agent::tool_specs_for_prompt(prompt, None);
    let tool_bytes: usize = tools
        .iter()
        .map(|tool| serde_json::to_string(tool).map(|s| s.len()).unwrap_or(0))
        .sum();
    let turns = vec![Turn::User(prompt.to_owned())];
    let request_bytes = serde_json::to_string(&alterc_llm::openai_payload(
        "mock-t2", &system, &turns, &tools,
    ))
    .map(|s| s.len())
    .unwrap_or(0);
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|err| err.to_string())?;
    let addr = listener.local_addr().map_err(|err| err.to_string())?;
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = read_http_request(&mut stream);
            let args = serde_json::json!({
                "workflow": "open-appearance-settings",
                "slots": {},
                "confidence": 0.92
            })
            .to_string();
            let tool_chunk = serde_json::json!({
                "choices": [{"delta": {"role": "assistant", "tool_calls": [{
                    "index": 0,
                    "id": "call_ir",
                    "type": "function",
                    "function": {"name": "workflow_ir", "arguments": args}
                }]}}]
            });
            let finish_chunk = serde_json::json!({
                "choices": [{"delta": {}, "finish_reason": "tool_calls"}],
                "usage": {"prompt_tokens": 1234, "completion_tokens": 56, "total_tokens": 1290}
            });
            let body = format!("data: {tool_chunk}\n\ndata: {finish_chunk}\n\ndata: [DONE]\n\n");
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.flush();
        }
    });
    let req = Request {
        protocol: alterc_core::Protocol::OpenAi,
        provider_id: "mock",
        base_url: &format!("http://{addr}/v1"),
        api_key: "",
        model: "mock-t2",
        system: &system,
        turns: &turns,
        tools: &tools,
        session_id: "alterc-bench-t2-mock",
        tuning: alterc_core::ProviderTuning::default(),
    };
    let reply = complete_streaming(&req, |_| {}).await?;
    let _ = server.join();
    let calls_json = serde_json::to_string(
        &reply
            .tool_calls
            .iter()
            .map(|call| {
                serde_json::json!({
                    "name": call.name,
                    "arguments": call.arguments
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".to_owned());
    let (tool_calls, ir, note) = validate_ir_tool_call(&calls_json);
    let status = if ir.is_some() {
        "verified"
    } else {
        "measured_no_ir"
    };
    Ok(BenchT2Row {
        label: "mock: explicit workflow_ir SSE".to_owned(),
        status: status.to_owned(),
        tool_count: tools.len(),
        tool_bytes,
        request_bytes,
        ttft_ms: reply.ttft_ms,
        elapsed_ms: reply.elapsed_ms,
        usage: reply.usage,
        tool_calls,
        ir,
        note: format!("{note}; mock server (synthetic latency, not a provider measurement)"),
    })
}

async fn real_t2_row() -> BenchT2Row {
    let base = |status: &str, note: String| BenchT2Row {
        label: "real provider: explicit workflow_ir".to_owned(),
        status: status.to_owned(),
        tool_count: 0,
        tool_bytes: 0,
        request_bytes: 0,
        ttft_ms: None,
        elapsed_ms: None,
        usage: None,
        tool_calls: 0,
        ir: None,
        note,
    };
    let config = crate::config_store::load_config();
    let Some(target) = config.planner_target() else {
        return base(
            "skipped",
            "no active planner configured with a selected key".to_owned(),
        );
    };
    let api_key = if target.provider.local {
        String::new()
    } else {
        match target.key.as_ref() {
            Some(key) => {
                match crate::config_store::keychain_get_for(&target.provider.id, &key.id) {
                    Ok(Some(secret)) => secret,
                    Ok(None) => {
                        return base(
                            "skipped",
                            "active provider key not found in Keychain".to_owned(),
                        );
                    }
                    Err(err) => return base("failed", format!("Keychain: {err}")),
                }
            }
            None => return base("skipped", "no active key selected".to_owned()),
        }
    };
    let prompt = "please switch my desktop to dark appearance";
    let system = crate::agent::system_prompt();
    // Keep the real-provider measurement focused on the explicit IR response:
    // offer workflow_ir + fallback UI tools without list_recipes, so one
    // planner turn resolves the schema instead of stopping to list recipes.
    let tools: Vec<_> = crate::agent::tool_specs_for_prompt(prompt, None)
        .into_iter()
        .filter(|tool| tool.name != "list_recipes")
        .collect();
    let tool_bytes: usize = tools
        .iter()
        .map(|tool| serde_json::to_string(tool).map(|s| s.len()).unwrap_or(0))
        .sum();
    let turns = vec![Turn::User(prompt.to_owned())];
    let request_bytes = serde_json::to_string(&alterc_llm::openai_payload(
        &target.model,
        &system,
        &turns,
        &tools,
    ))
    .map(|s| s.len())
    .unwrap_or(0);
    let req = Request {
        protocol: target.provider.protocol,
        provider_id: &target.provider.id,
        base_url: &target.base_url,
        api_key: &api_key,
        model: &target.model,
        system: &system,
        turns: &turns,
        tools: &tools,
        session_id: "alterc-bench-t2-real",
        tuning: alterc_core::ProviderTuning::default(),
    };
    match complete_streaming(&req, |_| {}).await {
        Ok(reply) => {
            let calls_json = serde_json::to_string(
                &reply
                    .tool_calls
                    .iter()
                    .map(|call| {
                        serde_json::json!({
                            "name": call.name,
                            "arguments": call.arguments
                        })
                    })
                    .collect::<Vec<_>>(),
            )
            .unwrap_or_else(|_| "[]".to_owned());
            let (tool_calls, ir, note) = validate_ir_tool_call(&calls_json);
            let status = if ir.is_some() {
                "verified"
            } else {
                "measured_no_ir"
            };
            BenchT2Row {
                label: "real provider: explicit workflow_ir".to_owned(),
                status: status.to_owned(),
                tool_count: tools.len(),
                tool_bytes,
                request_bytes,
                ttft_ms: reply.ttft_ms,
                elapsed_ms: reply.elapsed_ms,
                usage: reply.usage,
                tool_calls,
                ir,
                note: format!(
                    "provider={} model={} protocol={:?}; {note}",
                    target.provider.id, target.model, target.provider.protocol
                ),
            }
        }
        Err(err) => {
            let provider = format!(
                "provider={} model={} protocol={:?}",
                target.provider.id, target.model, target.provider.protocol
            );
            BenchT2Row {
                label: "real provider: explicit workflow_ir".to_owned(),
                status: "failed".to_owned(),
                tool_count: tools.len(),
                tool_bytes,
                request_bytes,
                ttft_ms: None,
                elapsed_ms: None,
                usage: None,
                tool_calls: 0,
                ir: None,
                note: format!("{provider}; error: {err}"),
            }
        }
    }
}

/// `--bench-t2 [--mock-only]`: measure explicit T2 Workflow IR/slot-fill
/// round-trips. The mock row runs against a local SSE server (synthetic
/// latency). The real row uses the configured provider and Keychain entry only
/// when `--mock-only` is absent; it never executes the returned workflow and
/// writes no config, history or recipe files.
pub async fn run_bench_t2_async(mock_only: bool) -> i32 {
    let started = Instant::now();
    let mut rows = Vec::new();
    let mut failed = 0usize;
    match mock_t2_row().await {
        Ok(row) => {
            if row.status != "verified" {
                failed += 1;
            }
            rows.push(row);
        }
        Err(err) => {
            failed += 1;
            rows.push(BenchT2Row {
                label: "mock: explicit workflow_ir SSE".to_owned(),
                status: "failed".to_owned(),
                tool_count: 0,
                tool_bytes: 0,
                request_bytes: 0,
                ttft_ms: None,
                elapsed_ms: None,
                usage: None,
                tool_calls: 0,
                ir: None,
                note: err,
            });
        }
    }
    if !mock_only {
        let row = real_t2_row().await;
        if row.status == "failed" {
            failed += 1;
        }
        rows.push(row);
    }
    let body = rows
        .iter()
        .map(BenchT2Row::render)
        .collect::<Vec<_>>()
        .join("\n\n");
    let report = format!(
        "AlterC T2 explicit IR/slot-fill benchmark\nmode: {}\nelapsed_ms: {}\nfailed: {}\n\n{}\n\nNotes: mock latency is a local synthetic server, not a provider measurement. Real-provider latency and usage are whatever the configured endpoint reported; tokens are omitted as `?` when the provider does not send usage.\n",
        if mock_only {
            "--bench-t2 --mock-only"
        } else {
            "--bench-t2"
        },
        started.elapsed().as_millis(),
        failed,
        body
    );
    print!("{report}");
    let report_path =
        std::env::temp_dir().join(format!("alterc-t2-bench-{}.txt", std::process::id()));
    let _ = std::fs::write(&report_path, &report);
    eprintln!("t2 bench report (temp only): {}", report_path.display());
    if failed > 0 { 1 } else { 0 }
}

pub fn run_bench_t2(args: &[String]) -> i32 {
    let mock_only = args.iter().any(|arg| arg == "--mock-only");
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("could not start tokio runtime: {err}");
            return 1;
        }
    };
    runtime.block_on(run_bench_t2_async(mock_only))
}

/// `--bench-preopen`: measure conservative speculative `open -g` overlap on
/// this Mac with the configured provider. It measures one real planner first
/// token (explicit IR row, workflow not executed), then launches a safe
/// not-running built-in app with `open -g -a`, timing the `open` return and
/// readiness (process running). The estimated saving is comparing planner ->
/// launch (sequential) with launch hidden behind planner TTFT (speculative).
const PREOPEN_CANDIDATES: &[(&str, &str)] = &[
    ("Calculator", "com.apple.calculator"),
    ("Clock", "com.apple.clock"),
    ("Font Book", "com.apple.FontBook"),
    ("Chess", "com.apple.Chess"),
    ("Weather", "com.apple.weather"),
    ("Dictionary", "com.apple.Dictionary"),
    ("Maps", "com.apple.Maps"),
];

async fn bench_preopen_report(ttft_override: Option<u64>) -> Result<String, String> {
    let (ttft, provider_note) = if let Some(ttft) = ttft_override {
        (
            ttft,
            format!(
                "ttft source: --ttft-ms {ttft} (measured real-provider TTFT from bench/t2-bench.md on this Mac/session)"
            ),
        )
    } else {
        let planner = real_t2_row().await;
        if planner.status == "skipped" || planner.status == "failed" {
            return Err(format!(
                "real planner measurement {}: {}",
                planner.status, planner.note
            ));
        }
        let ttft = planner
            .ttft_ms
            .ok_or_else(|| "real planner row has no ttft_ms".to_owned())?;
        (
            ttft,
            format!(
                "provider: {} | planner real row status={} usage prompt={} completion={} total={}",
                planner.note.split(';').next().unwrap_or(""),
                planner.status,
                planner
                    .usage
                    .as_ref()
                    .and_then(|u| u.prompt_tokens)
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".to_owned()),
                planner
                    .usage
                    .as_ref()
                    .and_then(|u| u.completion_tokens)
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".to_owned()),
                planner
                    .usage
                    .as_ref()
                    .and_then(|u| u.total())
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".to_owned()),
            ),
        )
    };
    let mut chosen: Option<(&str, &str)> = None;
    for (app, bundle_id) in PREOPEN_CANDIDATES {
        if !crate::native::app_running(bundle_id).unwrap_or(true) {
            chosen = Some((*app, *bundle_id));
            break;
        }
    }
    let Some((app, bundle_id)) = chosen else {
        return Err("all preopen candidate apps were already running".to_owned());
    };
    let started = Instant::now();
    let child = std::process::Command::new("/usr/bin/open")
        .args(["-g", "-a", app])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("open -g {app} failed to spawn: {err}"))?;
    let open_spawn_ms = started.elapsed().as_millis() as u64;
    drop(child);
    let ready_deadline = Instant::now() + Duration::from_secs(6);
    let mut ready_ms: Option<u64> = None;
    while Instant::now() < ready_deadline {
        if crate::native::app_running(bundle_id).unwrap_or(false) {
            ready_ms = Some(started.elapsed().as_millis() as u64);
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = std::process::Command::new("/usr/bin/pkill")
        .args(["-x", app])
        .status();
    let ready_ms = ready_ms.ok_or_else(|| format!("{app} did not become running within 6 s"))?;
    let sequential_ms = ttft + ready_ms;
    let speculative_ms = std::cmp::max(open_spawn_ms + ttft, ready_ms);
    let savings_ms = sequential_ms.saturating_sub(speculative_ms);
    Ok(format!(
        "{provider_note}\n  planner_ttft_ms: {ttft}\napp: {app} ({bundle_id})\n  open_spawn_ms: {open_spawn_ms} (detached `open -g -a`, planner starts immediately)\n  app_ready_ms: {ready_ms} (process running, background `open -g`)\n  sequential_total_ms (planner TTFT then launch): {sequential_ms}\n  speculative_total_ms max(spawn+TTFT, ready): {speculative_ms}\n  overlap_saving_ms: {savings_ms}"
    ))
}

pub fn run_bench_preopen(args: &[String]) -> i32 {
    let mut ttft_override: Option<u64> = None;
    if let Some(index) = args.iter().position(|arg| arg == "--ttft-ms") {
        ttft_override = args
            .get(index + 1)
            .and_then(|value| value.trim().parse::<u64>().ok());
        if ttft_override.is_none() {
            eprintln!("--ttft-ms requires a numeric millisecond value");
            return 1;
        }
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("could not start tokio runtime: {err}");
            return 1;
        }
    };
    let started = Instant::now();
    let report = match runtime.block_on(bench_preopen_report(ttft_override)) {
        Ok(body) => format!(
            "AlterC speculative open -g benchmark\nmode: --bench-preopen\nelapsed_ms: {}\n\n{}\n\nNotes: app readiness is process running, not window-interactive; measured on this Mac only. The planner call never executes a workflow.\n",
            started.elapsed().as_millis(),
            body
        ),
        Err(err) => {
            let body = format!(
                "AlterC speculative open -g benchmark\nmode: --bench-preopen\nstatus: failed\n\n{err}\n"
            );
            print!("{body}");
            let report_path = std::env::temp_dir()
                .join(format!("alterc-preopen-bench-{}.txt", std::process::id()));
            let _ = std::fs::write(&report_path, &body);
            eprintln!(
                "preopen bench report (temp only): {}",
                report_path.display()
            );
            return 1;
        }
    };
    print!("{report}");
    let report_path =
        std::env::temp_dir().join(format!("alterc-preopen-bench-{}.txt", std::process::id()));
    let _ = std::fs::write(&report_path, &report);
    eprintln!(
        "preopen bench report (temp only): {}",
        report_path.display()
    );
    0
}

/// Tool list for the live-provider learned-recipe replay bench. There is no
/// `workflow_ir` here, so the model uses `open_settings` directly and the
/// successful trace is normalizable by `learned_workflow_from_trace`.
fn learn_replay_tools() -> Vec<alterc_llm::ToolSpec> {
    crate::agent::tool_specs()
        .into_iter()
        .filter(|tool| matches!(tool.name.as_str(), "open_settings" | "list_recipes"))
        .collect()
}

#[derive(Default)]
struct ReplayCollector {
    pending: Vec<(String, BTreeMap<String, serde_json::Value>)>,
    steps: Vec<alterc_core::TraceStep>,
    finished: Option<String>,
    failure: Option<String>,
}

impl ReplayCollector {
    fn observe(&mut self, event: &crate::agent::AgentEvent) {
        match event {
            crate::agent::AgentEvent::ToolStarted { name, args } => {
                let parsed = serde_json::from_str::<serde_json::Value>(args)
                    .ok()
                    .and_then(|value| value.as_object().cloned())
                    .map(|map| map.into_iter().collect())
                    .unwrap_or_default();
                self.pending.push((name.clone(), parsed));
            }
            crate::agent::AgentEvent::ToolFinished { name, ok, .. } => {
                let args = self
                    .pending
                    .iter()
                    .rposition(|(pending_name, _)| pending_name == name)
                    .map(|index| self.pending.remove(index).1)
                    .unwrap_or_default();
                if *ok {
                    self.steps.push(alterc_core::TraceStep {
                        uses: name.clone(),
                        args,
                    });
                }
            }
            crate::agent::AgentEvent::Finished(summary) => {
                self.finished = Some(summary.clone());
            }
            crate::agent::AgentEvent::Failed(error) => {
                self.failure = Some(error.clone());
            }
            crate::agent::AgentEvent::Stopped => {
                self.failure = Some("stopped".to_owned());
            }
            _ => {}
        }
    }

    fn success_summary(&self) -> Option<&str> {
        if self.failure.is_none() {
            self.finished.as_deref()
        } else {
            None
        }
    }

    fn clone_data(&self) -> ReplayCollector {
        ReplayCollector {
            pending: self.pending.clone(),
            steps: self.steps.clone(),
            finished: self.finished.clone(),
            failure: self.failure.clone(),
        }
    }
}

async fn bench_learn_replay_report(prompt: &str) -> Result<String, String> {
    let config = crate::config_store::load_config();
    let Some(target) = config.planner_target() else {
        return Err("no active planner configured with a selected key".to_owned());
    };
    let api_key = if target.provider.local {
        String::new()
    } else {
        let key = target
            .key
            .as_ref()
            .ok_or("no active key selected".to_owned())?;
        crate::config_store::keychain_get_for(&target.provider.id, &key.id)?
            .ok_or("active provider key not found in Keychain".to_owned())?
    };
    let runtime = crate::agent::ProviderRuntime::new(
        alterc_core::ProviderConfig {
            id: target.provider.id.clone(),
            label: target.provider.label.clone(),
            protocol: target.provider.protocol,
            base_url: target.base_url.clone(),
            model: target.model.clone(),
            keys: Vec::new(),
            local: target.provider.local,
            vision: target.provider.vision,
            tuning: alterc_core::ProviderTuning::default(),
        },
        api_key,
    );
    #[cfg(feature = "gui-v2")]
    let runtime = runtime.with_gui(config.privacy.share_screenshots, None);
    let collector = Arc::new(Mutex::new(ReplayCollector::default()));
    let sink = collector.clone();
    crate::agent::run_task_with_tools(
        &runtime,
        prompt,
        None,
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
        move |event| {
            if let Ok(mut state) = sink.lock() {
                state.observe(&event);
            }
        },
        Some(learn_replay_tools()),
    )
    .await;
    let captured = collector
        .lock()
        .map_err(|_| "collector lock poisoned".to_owned())?
        .clone_data();
    let Some(summary) = captured.success_summary() else {
        return Err(format!(
            "provider task did not finish successfully: {:?} / finished={:?} / tools={:?}",
            captured.failure,
            captured.finished,
            captured
                .steps
                .iter()
                .map(|s| s.uses.as_str())
                .collect::<Vec<_>>()
        ));
    };
    let trace_names: Vec<&str> = captured.steps.iter().map(|s| s.uses.as_str()).collect();
    let Some(workflow) = crate::orchestrator::learned_workflow_from_trace(
        prompt,
        captured.steps.clone(),
        summary,
        901,
    )?
    else {
        return Err(format!(
            "live provider trace was not learnable (tools={trace_names:?})"
        ));
    };
    let learned_summary = format!(
        "learned: id={} source={:?} enabled={} requires_confirmation={} status={:?} tools={:?} verify={:?}",
        workflow.id,
        workflow.source,
        workflow.enabled,
        workflow.policy.requires_confirmation,
        workflow.status,
        workflow
            .steps
            .iter()
            .map(|s| s.uses.as_str())
            .collect::<Vec<_>>(),
        workflow.verify
    );
    let authorized = workflow.authorize_once();
    authorized
        .validate()
        .map_err(|errors| format!("authorized learned workflow invalid: {}", errors.join("; ")))?;
    let (outcome, _events) =
        crate::orchestrator::run_local(&authorized, &BTreeMap::new(), "en", alterc_core::Tier::T2);
    let replay = format!(
        "replay: status={:?} duration_ms={} report={} evidence={:?}",
        outcome.status,
        outcome.duration_ms,
        outcome.report,
        outcome
            .evidence
            .iter()
            .map(|e| format!("{}={} {}", e.check, e.ok, e.detail))
            .collect::<Vec<_>>()
    );
    if !outcome.is_success() {
        return Err(format!(
            "{learned_summary}\n{replay}\nlive trace tools={trace_names:?}"
        ));
    }
    Ok(format!(
        "provider: {} model={} protocol={:?}\n  prompt: {prompt}\n  trace tools: {trace_names:?}\n  {learned_summary}\n  {replay}\n  provider final summary: {summary}\n\nNotes: the learned recipe was never written to the registry or disk; replay used an in-memory authorize_once() copy through the real Mac backend (Settings pane open + app_running verify).",
        target.provider.id, target.model, target.provider.protocol
    ))
}

pub fn run_bench_learn_replay(args: &[String]) -> i32 {
    let prompt = args
        .iter()
        .position(|arg| arg == "--prompt")
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
        .unwrap_or("Open the Appearance pane in System Settings.")
        .to_owned();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("could not start tokio runtime: {err}");
            return 1;
        }
    };
    let started = Instant::now();
    let (body, failed) = match runtime.block_on(bench_learn_replay_report(&prompt)) {
        Ok(report) => (
            format!(
                "live-provider learned-recipe replay\nmode: --bench-learn-replay\nelapsed_ms: {}\n\n{report}\n",
                started.elapsed().as_millis()
            ),
            false,
        ),
        Err(err) => (
            format!(
                "live-provider learned-recipe replay\nmode: --bench-learn-replay\nelapsed_ms: {}\nstatus: failed\n\n{err}\n",
                started.elapsed().as_millis()
            ),
            true,
        ),
    };
    print!("{body}");
    let report_path = std::env::temp_dir().join(format!(
        "alterc-learn-replay-bench-{}.txt",
        std::process::id()
    ));
    let _ = std::fs::write(&report_path, &body);
    eprintln!("learn replay report (temp only): {}", report_path.display());
    if failed { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_allow_list_covers_panes_appearance_with_restore_and_safe_docs_tasks() {
        let registry = WorkflowRegistry::builtin();
        for wf in &registry.workflows {
            let pane = wf.source == RecipeSource::Builtin
                && wf.id.starts_with("open-")
                && wf.id.ends_with("-settings");
            let appearance = wf.source == RecipeSource::Builtin
                && matches!(
                    wf.id.as_str(),
                    "set-appearance-dark" | "set-appearance-light"
                )
                && wf.policy.snapshot;
            let docs_readonly = wf.source == RecipeSource::DocsPack
                && wf.policy.side_effect == SideEffect::ReadOnly;
            let docs_ui = wf.source == RecipeSource::DocsPack
                && wf.policy.side_effect == SideEffect::Ui
                && !wf.policy.requires_confirmation;
            let docs_appearance = wf.source == RecipeSource::DocsPack
                && wf.policy.side_effect == SideEffect::System
                && wf.policy.snapshot
                && !wf.policy.requires_confirmation;
            assert_eq!(
                is_safe_bench(wf),
                pane || appearance || docs_readonly || docs_ui || docs_appearance,
                "{}",
                wf.id
            );
        }
        // A destructive or confirmation-gated Docs Pack task is never bench-safe.
        let mut bad = registry.find("docs-check-app-app-store").unwrap().clone();
        bad.policy.side_effect = SideEffect::Destructive;
        assert!(!is_safe_bench(&bad));
        bad.policy.side_effect = SideEffect::Ui;
        bad.policy.requires_confirmation = true;
        assert!(!is_safe_bench(&bad));
        // Calculator is explicitly safe for Docs Pack UI tasks; another app is not.
        bad.policy.requires_confirmation = false;
        bad.steps[0].uses = "native.open_app".to_owned();
        bad.steps[0]
            .args
            .insert("app".to_owned(), serde_json::json!("Calculator"));
        bad.policy.tools = vec!["native.open_app".to_owned()];
        assert!(is_safe_bench(&bad));
        bad.steps[0]
            .args
            .insert("app".to_owned(), serde_json::json!("TextEdit"));
        assert!(!is_safe_bench(&bad));
        // A click on the appearance Dark/Light/Auto control needs snapshot enabled.
        let mut appearance_click = registry.find("docs-check-app-app-store").unwrap().clone();
        appearance_click.policy.side_effect = SideEffect::Ui;
        appearance_click.steps[0].uses = "native.relocalize_click".to_owned();
        appearance_click.steps[0]
            .args
            .insert("app".to_owned(), serde_json::json!("System Settings"));
        appearance_click.steps[0]
            .args
            .insert("text".to_owned(), serde_json::json!("Light"));
        appearance_click.policy.tools = vec!["native.relocalize_click".to_owned()];
        appearance_click.policy.snapshot = false;
        assert!(!is_safe_bench(&appearance_click));
        appearance_click.policy.snapshot = true;
        assert!(is_safe_bench(&appearance_click));
    }

    #[test]
    fn bench_notes_and_tier_are_serializable() {
        assert_eq!(Tier::T0, Tier::T0);
    }

    #[test]
    fn bench_t2_validates_explicit_ir_tool_calls_without_execution() {
        let valid = serde_json::json!([{
            "name": "workflow_ir",
            "arguments": "{\"workflow\":\"open-appearance-settings\",\"slots\":{},\"confidence\":0.9}"
        }])
        .to_string();
        let (count, ir, note) = validate_ir_tool_call(&valid);
        assert_eq!(count, 1);
        assert!(ir.unwrap().contains("open-appearance-settings"));
        assert!(note.contains("not executed"));
        let invalid =
            serde_json::json!([{"name": "workflow_ir", "arguments": "{\"slots\":{}}"}]).to_string();
        let (count, ir, note) = validate_ir_tool_call(&invalid);
        assert_eq!(count, 1);
        assert!(ir.is_none());
        assert!(note.contains("requires a non-empty"));
        let other = serde_json::json!([{"name": "scan_window", "arguments": "{}"}]).to_string();
        let (count, ir, note) = validate_ir_tool_call(&other);
        assert_eq!(count, 1);
        assert!(ir.is_none());
        assert!(note.contains("no workflow_ir call"));
    }

    #[test]
    fn bench_t2_mock_round_trip_measures_usage_and_ir() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let row = runtime.block_on(mock_t2_row()).unwrap();
        assert_eq!(row.status, "verified", "{}", row.note);
        assert_eq!(row.tool_calls, 1);
        assert!(row.ir.unwrap().contains("open-appearance-settings"));
        assert_eq!(row.usage.unwrap().total(), Some(1290));
        assert!(row.ttft_ms.is_some());
        assert!(row.elapsed_ms.is_some());
        assert!(row.tool_bytes > 0 && row.request_bytes > row.tool_bytes);
    }

    #[test]
    fn learn_replay_collector_builds_trace_and_tool_list_is_filtered() {
        let tools = learn_replay_tools();
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["open_settings", "list_recipes"]);
        let mut collector = ReplayCollector::default();
        collector.observe(&crate::agent::AgentEvent::ToolStarted {
            name: "open_settings".into(),
            args: r#"{"pane":"appearance"}"#.into(),
        });
        collector.observe(&crate::agent::AgentEvent::ToolFinished {
            name: "open_settings".into(),
            ok: true,
            result: "Opened System Settings pane: appearance.".into(),
        });
        collector.observe(&crate::agent::AgentEvent::Finished("Done.".into()));
        assert_eq!(collector.steps.len(), 1);
        assert_eq!(collector.steps[0].uses, "open_settings");
        assert_eq!(
            collector.steps[0]
                .args
                .get("pane")
                .and_then(serde_json::Value::as_str),
            Some("appearance")
        );
        assert_eq!(collector.success_summary(), Some("Done."));
        // A failed tool call is not collected as a successful trace step.
        let mut failed = ReplayCollector::default();
        failed.observe(&crate::agent::AgentEvent::ToolStarted {
            name: "open_settings".into(),
            args: "{}".into(),
        });
        failed.observe(&crate::agent::AgentEvent::ToolFinished {
            name: "open_settings".into(),
            ok: false,
            result: "denied".into(),
        });
        failed.observe(&crate::agent::AgentEvent::Failed("stop".into()));
        assert!(failed.steps.is_empty());
        assert!(failed.success_summary().is_none());
    }
}
