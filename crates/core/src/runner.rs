// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deterministic workflow runner. Backends do the OS work; the runner owns
//! step order, bounded retries, fallback, verification and the outcome.

use std::collections::BTreeMap;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::policy::{Change, Evidence, OutcomeStatus, TaskOutcome, Tier};
use crate::workflow::{FailAction, Predicate, Step, Workflow, render_args, render_template};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepResult {
    pub evidence: Vec<Evidence>,
    pub changes: Vec<Change>,
}

/// OS-facing work. Implementations must never claim an action happened when
/// the underlying command failed.
pub trait WorkflowBackend {
    fn check_predicate(&mut self, predicate: &Predicate) -> Result<bool, String>;
    fn execute(&mut self, uses: &str, args: &BTreeMap<String, Value>)
    -> Result<StepResult, String>;

    /// Optional re-localization (for example AX selector -> OCR fallback).
    fn relocalize(&mut self, _step: &Step) -> Result<bool, String> {
        Ok(false)
    }

    /// Run consecutive read-only steps as one batch. The default keeps order
    /// and runs sequentially; OS backends can fan out inside threads.
    fn execute_parallel(
        &mut self,
        steps: Vec<(String, BTreeMap<String, Value>)>,
    ) -> Vec<Result<StepResult, String>> {
        steps
            .into_iter()
            .map(|(uses, args)| self.execute(&uses, &args))
            .collect()
    }

    /// Capture reversible state before execution when `policy.snapshot` is on.
    fn snapshot(&mut self) -> Result<Option<Value>, String> {
        Ok(None)
    }

    /// Restore a snapshot captured above. Returning Err is a hard failure and
    /// must never be hidden as a successful run.
    fn restore(&mut self, _snapshot: &Value) -> Result<(), String> {
        Err("restore is not supported by this backend".to_owned())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RunEvent {
    Progress {
        text: String,
    },
    StepStarted {
        step: usize,
        total: usize,
        id: String,
        uses: String,
    },
    StepFinished {
        step: usize,
        id: String,
        ok: bool,
        detail: String,
    },
    Verify {
        predicate: String,
        ok: bool,
        detail: String,
    },
}

pub trait Emitter {
    fn emit(&mut self, event: RunEvent);
}

impl Emitter for Vec<RunEvent> {
    fn emit(&mut self, event: RunEvent) {
        self.push(event);
    }
}

pub struct NoopEmitter;
impl Emitter for NoopEmitter {
    fn emit(&mut self, _event: RunEvent) {}
}

fn predicate_name(predicate: &Predicate) -> String {
    serde_json::to_value(predicate)
        .ok()
        .and_then(|v| {
            v.get("predicate")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "predicate".to_owned())
}

fn emit(emitter: &mut dyn Emitter, event: RunEvent) {
    emitter.emit(event);
}

/// Run one compiled workflow with already-resolved parameters. `started` is
/// the wall-clock start used for the timeout and `duration_ms`.
pub fn run_workflow(
    backend: &mut dyn WorkflowBackend,
    workflow: &Workflow,
    params: &BTreeMap<String, String>,
    lang: &str,
    emitter: &mut dyn Emitter,
    started: Instant,
) -> TaskOutcome {
    let snapshot = if workflow.policy.snapshot {
        match backend.snapshot() {
            Ok(snapshot) => snapshot,
            Err(err) => {
                return TaskOutcome {
                    workflow_id: workflow.id.clone(),
                    status: OutcomeStatus::Failed,
                    tier: Tier::T0,
                    report: format!("Could not snapshot state before `{}`: {err}", workflow.id),
                    changes: Vec::new(),
                    evidence: vec![Evidence {
                        check: "snapshot".to_owned(),
                        ok: false,
                        detail: err,
                    }],
                    duration_ms: started.elapsed().as_millis() as u64,
                    token_estimate: 0,
                    retries: 0,
                    fallbacks: 0,
                };
            }
        }
    } else {
        None
    };
    let mut outcome = run_workflow_inner(backend, workflow, params, lang, emitter, started);
    if !outcome.is_success() && outcome.status != OutcomeStatus::NeedsConfirmation {
        if let Some(snapshot) = snapshot {
            match backend.restore(&snapshot) {
                Ok(()) => {
                    outcome.evidence.push(Evidence {
                        check: "restore".to_owned(),
                        ok: true,
                        detail: "state restored after failed run".to_owned(),
                    });
                    outcome.duration_ms = started.elapsed().as_millis() as u64;
                }
                Err(err) => {
                    outcome.status = OutcomeStatus::Failed;
                    outcome.evidence.push(Evidence {
                        check: "restore".to_owned(),
                        ok: false,
                        detail: err.clone(),
                    });
                    outcome.report = format!(
                        "{}\nRestore failed: {err}. Check the affected setting manually before retrying.",
                        outcome.report
                    );
                    outcome.duration_ms = started.elapsed().as_millis() as u64;
                }
            }
        }
    }
    outcome
}

fn run_workflow_inner(
    backend: &mut dyn WorkflowBackend,
    workflow: &Workflow,
    params: &BTreeMap<String, String>,
    lang: &str,
    emitter: &mut dyn Emitter,
    started: Instant,
) -> TaskOutcome {
    let mut evidence = Vec::new();
    let mut changes = Vec::new();
    let mut retries = 0u32;
    let mut fallbacks = 0u32;
    let fail_early = |status: OutcomeStatus,
                      report: String,
                      evidence: Vec<Evidence>,
                      changes: Vec<Change>,
                      retries: u32,
                      fallbacks: u32| TaskOutcome {
        workflow_id: workflow.id.clone(),
        status,
        tier: Tier::T0,
        report,
        changes,
        evidence,
        duration_ms: started.elapsed().as_millis() as u64,
        token_estimate: 0,
        retries,
        fallbacks,
    };

    if let Err(errors) = workflow.validate() {
        return fail_early(
            OutcomeStatus::Failed,
            format!("Invalid workflow: {}", errors.join("; ")),
            evidence,
            changes,
            0,
            0,
        );
    }
    if workflow.policy.requires_confirmation {
        return fail_early(
            OutcomeStatus::NeedsConfirmation,
            render_template(workflow.report.get(lang), params),
            evidence,
            changes,
            0,
            0,
        );
    }

    // Preconditions are checked before any side effect.
    for predicate in &workflow.preconditions {
        let ok = match backend.check_predicate(predicate) {
            Ok(ok) => ok,
            Err(err) => {
                evidence.push(Evidence {
                    check: format!("precondition:{}", predicate_name(predicate)),
                    ok: false,
                    detail: err.clone(),
                });
                return fail_early(
                    OutcomeStatus::Failed,
                    format!("Precondition check failed: {err}"),
                    evidence,
                    changes,
                    0,
                    0,
                );
            }
        };
        emit(
            emitter,
            RunEvent::Verify {
                predicate: format!("precondition:{}", predicate_name(predicate)),
                ok,
                detail: String::new(),
            },
        );
        evidence.push(Evidence {
            check: format!("precondition:{}", predicate_name(predicate)),
            ok,
            detail: String::new(),
        });
        if !ok {
            return fail_early(
                OutcomeStatus::Failed,
                format!("Precondition `{}` is not met.", predicate_name(predicate)),
                evidence,
                changes,
                0,
                0,
            );
        }
    }

    let total = workflow.steps.len();
    let mut index = 0usize;
    while index < total {
        let step = &workflow.steps[index];
        // Read-only DAG: consecutive `parallel` steps execute as one batch.
        if step.parallel {
            let mut indices = vec![index];
            while index + indices.len() < total
                && indices.len() < 8
                && workflow.steps[index + indices.len()].parallel
            {
                indices.push(index + indices.len());
            }
            if indices.len() > 1 {
                let mut calls = Vec::new();
                for &i in &indices {
                    let st = &workflow.steps[i];
                    emit(
                        emitter,
                        RunEvent::StepStarted {
                            step: i + 1,
                            total,
                            id: st.id.clone(),
                            uses: st.uses.clone(),
                        },
                    );
                    calls.push((st.uses.clone(), render_args(&st.args, params)));
                }
                let results = backend.execute_parallel(calls);
                for (pos, &i) in indices.iter().enumerate() {
                    let st = &workflow.steps[i];
                    let res = match results
                        .get(pos)
                        .cloned()
                        .unwrap_or_else(|| Err("parallel result missing".to_owned()))
                    {
                        Ok(res) => {
                            let mut ok = true;
                            let mut ev = Vec::new();
                            for pred in &st.expect {
                                match backend.check_predicate(pred) {
                                    Ok(true) => ev.push(Evidence {
                                        check: predicate_name(pred),
                                        ok: true,
                                        detail: String::new(),
                                    }),
                                    Ok(false) => {
                                        ok = false;
                                        ev.push(Evidence {
                                            check: predicate_name(pred),
                                            ok: false,
                                            detail: "expected state not observed".to_owned(),
                                        });
                                    }
                                    Err(err) => {
                                        ok = false;
                                        ev.push(Evidence {
                                            check: predicate_name(pred),
                                            ok: false,
                                            detail: err,
                                        });
                                    }
                                }
                            }
                            if ok {
                                Ok((res, ev))
                            } else {
                                Err(format!("parallel step `{}` expectation failed", st.id))
                            }
                        }
                        Err(err) => Err(err),
                    };
                    match res {
                        Ok((step_res, ev)) => {
                            evidence.extend(ev);
                            evidence.extend(step_res.evidence);
                            changes.extend(step_res.changes);
                            emit(
                                emitter,
                                RunEvent::StepFinished {
                                    step: i + 1,
                                    id: st.id.clone(),
                                    ok: true,
                                    detail: "parallel batch".to_owned(),
                                },
                            );
                        }
                        Err(err) => {
                            emit(
                                emitter,
                                RunEvent::StepFinished {
                                    step: i + 1,
                                    id: st.id.clone(),
                                    ok: false,
                                    detail: err.clone(),
                                },
                            );
                            return fail_early(
                                OutcomeStatus::Failed,
                                err,
                                evidence,
                                changes,
                                retries,
                                fallbacks,
                            );
                        }
                    }
                }
                index += indices.len();
                continue;
            }
        }
        if started.elapsed().as_millis() as u64 > workflow.policy.timeout_ms {
            return fail_early(
                OutcomeStatus::Failed,
                format!(
                    "Workflow timed out after {} ms.",
                    workflow.policy.timeout_ms
                ),
                evidence,
                changes,
                retries,
                fallbacks,
            );
        }
        emit(
            emitter,
            RunEvent::Progress {
                text: format!("{}…", step.id),
            },
        );
        let mut uses = step.uses.clone();
        let mut args = render_args(&step.args, params);
        emit(
            emitter,
            RunEvent::StepStarted {
                step: index + 1,
                total,
                id: step.id.clone(),
                uses: uses.clone(),
            },
        );
        let mut attempts = 0u8;
        let mut used_fallback = false;
        let mut last_error;
        let step_result;
        loop {
            attempts = attempts.saturating_add(1);
            let result = backend.execute(&uses, &args);
            let ok = match result {
                Ok(res) => {
                    let mut expected_ok = true;
                    let mut expect_evidence = Vec::new();
                    for predicate in &step.expect {
                        match backend.check_predicate(predicate) {
                            Ok(true) => expect_evidence.push(Evidence {
                                check: predicate_name(predicate),
                                ok: true,
                                detail: String::new(),
                            }),
                            Ok(false) => {
                                expected_ok = false;
                                expect_evidence.push(Evidence {
                                    check: predicate_name(predicate),
                                    ok: false,
                                    detail: "expected state not observed".to_owned(),
                                });
                            }
                            Err(err) => {
                                expected_ok = false;
                                expect_evidence.push(Evidence {
                                    check: predicate_name(predicate),
                                    ok: false,
                                    detail: err,
                                });
                            }
                        }
                    }
                    if expected_ok {
                        Ok((res, expect_evidence))
                    } else {
                        Err(format!(
                            "step `{}` ran, but its expectation failed: {}",
                            step.id,
                            expect_evidence
                                .iter()
                                .filter(|e| !e.ok)
                                .map(|e| e.detail.as_str())
                                .collect::<Vec<_>>()
                                .join("; ")
                        ))
                    }
                }
                Err(err) => Err(err),
            };
            match ok {
                Ok((res, expect_evidence)) => {
                    evidence.extend(expect_evidence);
                    step_result = res;
                    break;
                }
                Err(err) => {
                    last_error = err;
                    if attempts <= workflow.policy.max_retries && !used_fallback {
                        retries += 1;
                        continue;
                    }
                    // Deterministic on_fail order; each action can run at most once.
                    let mut handled = false;
                    for action in &step.on_fail {
                        match action {
                            FailAction::Retry { max } => {
                                if attempts <= *max {
                                    retries += 1;
                                    handled = true;
                                    break;
                                }
                            }
                            FailAction::Relocalize => match backend.relocalize(step) {
                                Ok(true) => {
                                    fallbacks += 1;
                                    handled = true;
                                    break;
                                }
                                Ok(false) => {}
                                Err(relocalize_err) => {
                                    evidence.push(Evidence {
                                        check: format!("relocalize:{}", step.id),
                                        ok: false,
                                        detail: relocalize_err,
                                    });
                                }
                            },
                            FailAction::Fallback {
                                uses: fb_uses,
                                args: fb_args,
                            } if !used_fallback => {
                                if !workflow.allows(fb_uses) {
                                    return fail_early(
                                        OutcomeStatus::Failed,
                                        format!("Fallback `{fb_uses}` is not allowed by policy."),
                                        evidence,
                                        changes,
                                        retries,
                                        fallbacks,
                                    );
                                }
                                emit(
                                    emitter,
                                    RunEvent::Progress {
                                        text: format!("fallback: {}", step.id),
                                    },
                                );
                                uses = fb_uses.clone();
                                args = render_args(fb_args, params);
                                used_fallback = true;
                                fallbacks += 1;
                                handled = true;
                                break;
                            }
                            FailAction::Fallback { .. } => {}
                            FailAction::Escalate => {
                                evidence.push(Evidence {
                                    check: format!("step:{}", step.id),
                                    ok: false,
                                    detail: last_error.clone(),
                                });
                                return fail_early(
                                    OutcomeStatus::Failed,
                                    format!("{last_error}\nRepair needed for step `{}`.", step.id),
                                    evidence,
                                    changes,
                                    retries,
                                    fallbacks,
                                );
                            }
                            FailAction::Abort => {
                                evidence.push(Evidence {
                                    check: format!("step:{}", step.id),
                                    ok: false,
                                    detail: last_error.clone(),
                                });
                                return fail_early(
                                    OutcomeStatus::Failed,
                                    last_error,
                                    evidence,
                                    changes,
                                    retries,
                                    fallbacks,
                                );
                            }
                        }
                    }
                    if handled && attempts < 8 {
                        continue;
                    }
                    evidence.push(Evidence {
                        check: format!("step:{}", step.id),
                        ok: false,
                        detail: last_error.clone(),
                    });
                    emit(
                        emitter,
                        RunEvent::StepFinished {
                            step: index + 1,
                            id: step.id.clone(),
                            ok: false,
                            detail: last_error.clone(),
                        },
                    );
                    return fail_early(
                        OutcomeStatus::Failed,
                        last_error,
                        evidence,
                        changes,
                        retries,
                        fallbacks,
                    );
                }
            }
        }
        evidence.extend(step_result.evidence);
        changes.extend(step_result.changes);
        emit(
            emitter,
            RunEvent::StepFinished {
                step: index + 1,
                id: step.id.clone(),
                ok: true,
                detail: uses,
            },
        );
        index += 1;
    }

    // Final verification from real state, never from the fact that steps ran.
    let mut passed = 0usize;
    for predicate in &workflow.verify {
        let (ok, detail) = match backend.check_predicate(predicate) {
            Ok(true) => (true, String::new()),
            Ok(false) => (false, "expected state not observed".to_owned()),
            Err(err) => (false, err),
        };
        if ok {
            passed += 1;
        }
        emit(
            emitter,
            RunEvent::Verify {
                predicate: predicate_name(predicate),
                ok,
                detail: detail.clone(),
            },
        );
        evidence.push(Evidence {
            check: predicate_name(predicate),
            ok,
            detail,
        });
    }
    let report_ok = render_template(workflow.report.get(lang), params);
    if passed == workflow.verify.len() && !workflow.verify.is_empty() {
        TaskOutcome {
            workflow_id: workflow.id.clone(),
            status: OutcomeStatus::VerifiedSuccess,
            tier: Tier::T0,
            report: report_ok,
            changes,
            evidence,
            duration_ms: started.elapsed().as_millis() as u64,
            token_estimate: 0,
            retries,
            fallbacks,
        }
    } else {
        let failed = evidence
            .iter()
            .rev()
            .find(|e| !e.ok)
            .map(|e| format!("{}: {}", e.check, e.detail))
            .unwrap_or_else(|| "verification failed".to_owned());
        let status = if passed > 0 {
            OutcomeStatus::Partial
        } else {
            OutcomeStatus::Failed
        };
        fail_early(
            status,
            format!(
                "Verification failed after running `{}`: {failed}",
                workflow.id
            ),
            evidence,
            changes,
            retries,
            fallbacks,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{Policy, SideEffect};
    use crate::workflow::{
        FailAction, LocalizedText, ParamKind, ParamSpec, Predicate, RecipeSource, Step,
    };
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::time::Instant;

    struct Mock {
        fail_first: bool,
        state: String,
        executed: Vec<String>,
        predicate_ok: bool,
        calls: usize,
        snapshots: usize,
        restores: usize,
        fail_restore: bool,
        batches: usize,
    }
    impl WorkflowBackend for Mock {
        fn execute_parallel(
            &mut self,
            steps: Vec<(String, BTreeMap<String, Value>)>,
        ) -> Vec<Result<StepResult, String>> {
            self.batches += 1;
            steps
                .into_iter()
                .map(|(uses, args)| self.execute(&uses, &args))
                .collect()
        }
        fn check_predicate(&mut self, predicate: &Predicate) -> Result<bool, String> {
            match predicate {
                Predicate::Always => Ok(true),
                Predicate::SettingEquals { value, .. } => {
                    Ok(self.predicate_ok && &self.state == value)
                }
                _ => Ok(self.predicate_ok),
            }
        }
        fn snapshot(&mut self) -> Result<Option<Value>, String> {
            self.snapshots += 1;
            Ok(Some(serde_json::json!({"state": self.state})))
        }
        fn restore(&mut self, snapshot: &Value) -> Result<(), String> {
            if self.fail_restore {
                return Err("simulated restore failure".to_owned());
            }
            self.restores += 1;
            self.state = snapshot
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            Ok(())
        }
        fn execute(
            &mut self,
            uses: &str,
            args: &BTreeMap<String, Value>,
        ) -> Result<StepResult, String> {
            self.calls += 1;
            self.executed.push(uses.to_owned());
            if self.fail_first && self.calls == 1 {
                return Err("simulated failure".to_owned());
            }
            if uses == "native.set_appearance" {
                self.state = args
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
            }
            Ok(StepResult::default())
        }
    }
    fn wf() -> Workflow {
        Workflow {
            schema: 1,
            id: "dark".into(),
            source: RecipeSource::Builtin,
            triggers: vec!["dark".into()],
            params: [(
                "mode".to_owned(),
                ParamSpec {
                    kind: ParamKind::Enum {
                        values: vec!["dark".into()],
                    },
                    from: Some("slot".into()),
                    required: true,
                },
            )]
            .into_iter()
            .collect(),
            preconditions: vec![Predicate::Always],
            steps: vec![Step {
                id: "apply".into(),
                uses: "native.set_appearance".into(),
                args: [("mode".to_owned(), json!("{{params.mode}}"))]
                    .into_iter()
                    .collect(),
                expect: vec![Predicate::SettingEquals {
                    key: "appearance".into(),
                    value: "dark".into(),
                }],
                parallel: false,
                on_fail: vec![FailAction::Fallback {
                    uses: "native.open_settings".into(),
                    args: BTreeMap::new(),
                }],
            }],
            verify: vec![Predicate::SettingEquals {
                key: "appearance".into(),
                value: "dark".into(),
            }],
            policy: Policy {
                side_effect: SideEffect::System,
                tools: vec![
                    "native.set_appearance".into(),
                    "native.open_settings".into(),
                ],
                max_retries: 0,
                ..Policy::default()
            },
            report: LocalizedText {
                en: "Dark on".into(),
                fa: "تیره".into(),
                ar: "داكن".into(),
                zh: "深色".into(),
            },
            source_url: None,
            verified_on: None,
            status: None,
            enabled: true,
        }
    }
    fn params() -> BTreeMap<String, String> {
        [("mode".to_owned(), "dark".to_owned())]
            .into_iter()
            .collect()
    }

    #[test]
    fn verified_success_only_when_predicate_holds() {
        let mut backend = Mock {
            fail_first: false,
            state: String::new(),
            executed: vec![],
            predicate_ok: true,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let outcome = run_workflow(
            &mut backend,
            &wf(),
            &params(),
            "fa",
            &mut NoopEmitter,
            Instant::now(),
        );
        assert_eq!(outcome.status, OutcomeStatus::VerifiedSuccess);
        assert_eq!(outcome.report, "تیره");
        assert_eq!(outcome.token_estimate, 0);
        assert_eq!(outcome.evidence.last().unwrap().ok, true);
    }

    #[test]
    fn failed_verify_never_reports_success() {
        let mut backend = Mock {
            fail_first: false,
            state: String::new(),
            executed: vec![],
            predicate_ok: false,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let outcome = run_workflow(
            &mut backend,
            &wf(),
            &params(),
            "en",
            &mut NoopEmitter,
            Instant::now(),
        );
        assert_eq!(outcome.status, OutcomeStatus::Failed);
        assert!(
            outcome.report.contains("expectation failed"),
            "{}",
            outcome.report
        );
        assert!(!outcome.report.contains("Dark on"));
    }

    #[test]
    fn fallback_runs_only_when_allowed_and_keeps_failure_honest() {
        let mut backend = Mock {
            fail_first: true,
            state: String::new(),
            executed: vec![],
            predicate_ok: true,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let outcome = run_workflow(
            &mut backend,
            &wf(),
            &params(),
            "en",
            &mut NoopEmitter,
            Instant::now(),
        );
        assert_eq!(outcome.status, OutcomeStatus::Failed);
        assert_eq!(outcome.fallbacks, 1);
        assert_eq!(
            backend.executed,
            vec!["native.set_appearance", "native.open_settings"]
        );
        assert!(!outcome.report.contains("Dark on"));
    }

    #[test]
    fn failed_verify_restores_snapshot_and_reports_restore_failure() {
        let mut wf = wf();
        wf.policy.snapshot = true;
        let mut backend = Mock {
            fail_first: false,
            state: "light".into(),
            executed: vec![],
            predicate_ok: false,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let outcome = run_workflow(
            &mut backend,
            &wf,
            &params(),
            "en",
            &mut NoopEmitter,
            Instant::now(),
        );
        assert_eq!(outcome.status, OutcomeStatus::Failed);
        assert_eq!(backend.snapshots, 1);
        assert_eq!(backend.restores, 1);
        assert_eq!(backend.state, "light");
        assert!(
            outcome
                .evidence
                .iter()
                .any(|e| e.check == "restore" && e.ok)
        );
        let mut backend = Mock {
            fail_first: false,
            state: "light".into(),
            executed: vec![],
            predicate_ok: false,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: true,
            batches: 0,
        };
        let outcome = run_workflow(
            &mut backend,
            &wf,
            &params(),
            "en",
            &mut NoopEmitter,
            Instant::now(),
        );
        assert!(outcome.report.contains("Restore failed"));
        assert!(
            outcome
                .evidence
                .iter()
                .any(|e| e.check == "restore" && !e.ok)
        );
    }

    #[test]
    fn event_stream_has_real_step_numbers() {
        let mut backend = Mock {
            fail_first: false,
            state: String::new(),
            executed: vec![],
            predicate_ok: true,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let mut events = Vec::new();
        let _ = run_workflow(
            &mut backend,
            &wf(),
            &params(),
            "en",
            &mut events,
            Instant::now(),
        );
        assert!(events.iter().any(|e| matches!(
            e,
            RunEvent::StepStarted {
                step: 1,
                total: 1,
                ..
            }
        )));
        assert!(
            events
                .iter()
                .any(|e| matches!(e, RunEvent::Verify { ok: true, .. }))
        );
    }

    #[test]
    fn parallel_readonly_steps_run_as_one_batch_and_verify() {
        let mut wf = wf();
        wf.steps = vec![
            Step {
                id: "a".into(),
                uses: "native.set_appearance".into(),
                args: [("mode".to_owned(), json!("dark"))].into_iter().collect(),
                expect: vec![],
                on_fail: vec![],
                parallel: true,
            },
            Step {
                id: "b".into(),
                uses: "native.set_appearance".into(),
                args: [("mode".to_owned(), json!("dark"))].into_iter().collect(),
                expect: vec![],
                on_fail: vec![],
                parallel: true,
            },
        ];
        wf.policy.tools = vec!["native.set_appearance".into()];
        wf.policy.max_retries = 0;
        let mut backend = Mock {
            fail_first: false,
            state: "dark".into(),
            executed: vec![],
            predicate_ok: true,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let mut events = Vec::new();
        let outcome = run_workflow(
            &mut backend,
            &wf,
            &BTreeMap::new(),
            "en",
            &mut events,
            Instant::now(),
        );
        assert_eq!(
            outcome.status,
            OutcomeStatus::VerifiedSuccess,
            "{:?}",
            outcome.report
        );
        assert_eq!(backend.batches, 1);
        assert_eq!(backend.calls, 2);
        assert!(events.iter().any(
            |e| matches!(e, RunEvent::StepFinished { detail, .. } if detail == "parallel batch")
        ));
    }

    #[test]
    fn requires_confirmation_blocks_until_authorized_once_copy() {
        let mut wf = wf();
        wf.source = RecipeSource::Learned;
        wf.status = Some("pending-confirmation".to_owned());
        wf.policy.side_effect = SideEffect::Ui;
        wf.policy.requires_confirmation = true;
        let params: BTreeMap<String, String> =
            BTreeMap::from([("mode".to_owned(), "dark".to_owned())]);
        let mut backend = Mock {
            fail_first: false,
            state: "light".into(),
            executed: vec![],
            predicate_ok: true,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let mut events = Vec::new();
        let blocked = run_workflow(
            &mut backend,
            &wf,
            &params,
            "en",
            &mut events,
            Instant::now(),
        );
        assert_eq!(blocked.status, OutcomeStatus::NeedsConfirmation);
        assert_eq!(backend.calls, 0, "no step may run before confirmation");
        assert!(wf.policy.requires_confirmation);
        // Dock Confirm & run uses exactly this single-run copy.
        let authorized = wf.authorize_once();
        assert!(!authorized.policy.requires_confirmation);
        assert!(wf.policy.requires_confirmation);
        let mut backend = Mock {
            fail_first: false,
            state: "light".into(),
            executed: vec![],
            predicate_ok: true,
            calls: 0,
            snapshots: 0,
            restores: 0,
            fail_restore: false,
            batches: 0,
        };
        let ran = run_workflow(
            &mut backend,
            &authorized,
            &params,
            "en",
            &mut events,
            Instant::now(),
        );
        assert_eq!(
            ran.status,
            OutcomeStatus::VerifiedSuccess,
            "{:?}",
            ran.report
        );
        assert_eq!(backend.calls, 1);
    }
}
