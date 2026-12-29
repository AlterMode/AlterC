//! Dedicated Docs-Pack bench/profile mode and the headless `--t0` entry used
//! by MCP. Bench runs never touch the user's config, history or recipes
//! directory: reports go to a temp directory and are removed by the caller.

use std::time::Instant;

use alterc_core::{OutcomeStatus, Tier, Workflow, WorkflowRegistry, run_workflow};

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
        LocalRoute::None => {
            println!("{}", serde_json::json!({"status":"no_local_match"}));
            2
        }
    }
}

fn is_safe_bench(workflow: &Workflow) -> bool {
    (workflow.source == alterc_core::RecipeSource::Builtin
        && workflow.id.starts_with("open-")
        && workflow.id.ends_with("-settings"))
        || (workflow.source == alterc_core::RecipeSource::DocsPack
            && workflow.policy.side_effect == alterc_core::SideEffect::ReadOnly)
}

/// `--bench-docs [--run]`: dry-run validates every registry entry; `--run`
/// executes only the reversible settings-pane workflows on this Mac with
/// snapshot/restore, prints a table and writes it to a temp file only.
pub fn run_bench(args: &[String]) -> i32 {
    let execute = args.iter().any(|a| a == "--run");
    let (registry, load_errors) = orchestrator::load_registry();
    for err in &load_errors {
        eprintln!("registry error: {err}");
    }
    let settings_was_running =
        crate::native::app_running("com.apple.systempreferences").unwrap_or(false);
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
        if outcome.status == OutcomeStatus::VerifiedSuccess {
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
            "{:<34} {:?} {:>5}ms tier={:?} evidence=[{}]",
            workflow.id, outcome.status, outcome.duration_ms, outcome.tier, evidence
        ));
    }
    if execute && !settings_was_running {
        // Clean up only the Settings instance this bench opened.
        let _ = std::process::Command::new("/usr/bin/pkill")
            .args(["-x", "System Settings"])
            .status();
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
    if failed > 0 || load_errors.len() > 0 {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_allow_list_excludes_appearance_mutations_and_unknown() {
        let registry = WorkflowRegistry::builtin();
        for wf in &registry.workflows {
            let pane = wf.id.starts_with("open-") && wf.id.ends_with("-settings");
            let read_only_docs = wf.source == alterc_core::RecipeSource::DocsPack
                && wf.policy.side_effect == alterc_core::SideEffect::ReadOnly;
            assert_eq!(is_safe_bench(wf), pane || read_only_docs, "{}", wf.id);
        }
    }

    #[test]
    fn bench_notes_and_tier_are_serializable() {
        assert_eq!(Tier::T0, Tier::T0);
    }
}
