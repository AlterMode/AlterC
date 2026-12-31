// SPDX-License-Identifier: AGPL-3.0-or-later
//! Manual real-macOS smoke for `alterc_gui::MacDesktop`.
//!
//! Run through `scripts/gui-smoke.sh` (never in CI). It needs Accessibility
//! and Screen Recording permission for the process and a logged-in desktop.
//! Optional `--inspect <app>` prints the mapped AX tree for debugging.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use alterc_gui::{
    ActOutcome, Action, ActionPlan, DesktopBackend, Element, ElementRef, GuiError, GuiResult,
    MacDesktop, MacOptions, Observation, ObserveRequest, Predicate, Step,
};

fn gui<T>(result: GuiResult<T>) -> Result<T, String> {
    result.map_err(|err| err.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--inspect") {
        let Some(app) = args.get(2) else {
            eprintln!("usage: macos_smoke --inspect <app>");
            std::process::exit(2);
        };
        inspect(app);
        return;
    }
    let desktop = match MacDesktop::with_options(MacOptions::from_env()) {
        Ok(desktop) => desktop,
        Err(err) => {
            println!("FATAL backend_init error={err}");
            std::process::exit(1);
        }
    };
    let permissions = desktop.permissions();
    println!(
        "PERMISSIONS accessibility={} screen_recording={}",
        permissions.accessibility, permissions.screen_recording
    );

    let started = Instant::now();
    let mut passed = 0usize;
    let total = 10usize;
    let mut tasks: Vec<(&str, bool)> = Vec::new();

    // 1. Full AX observe on TextEdit.
    tasks.push((
        "observe_textedit",
        run_task("observe_textedit", || {
            let obs = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
            if obs.elements.is_empty() {
                return Err("TextEdit returned no elements".to_owned());
            }
            let detail = format!(
                "snapshot={} elements={} truncated={}",
                obs.snapshot.0,
                obs.elements.len(),
                obs.truncated
            );
            Ok(detail)
        }),
    ));

    // 2. Query + page observe on TextEdit.
    tasks.push((
        "observe_query_paging",
        run_task("observe_query_paging", || {
            let mut req = ObserveRequest::new("TextEdit");
            req.query = Some("text".to_owned());
            req.page_size = Some(10);
            req.page = Some(0);
            let obs = gui(desktop.observe(&req))?;
            Ok(format!(
                "snapshot={} matched={} returned={} truncated={}",
                obs.snapshot.0,
                obs.total_elements,
                obs.elements.len(),
                obs.truncated
            ))
        }),
    ));

    // 3. SetValue on the document text area, then verify.
    tasks.push((
        "set_value_textedit",
        run_task("set_value_textedit", || {
            let obs = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
            let text_area = find_text_area(&obs)
                .ok_or_else(|| "no editable text area in TextEdit".to_owned())?;
            let target = ElementRef::new(obs.snapshot, text_area.id);
            let outcome = gui(desktop.act(
                ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(
                        Some(target),
                        Action::SetValue("AlterC GUI smoke line".to_owned()),
                    )],
                ),
                &AtomicBool::new(false),
            ))?;
            check_outcome(&outcome)?;
            let fresh = outcome
                .observation
                .clone()
                .ok_or_else(|| "act returned no fresh observation".to_owned())?;
            let area = find_text_area(&fresh)
                .ok_or_else(|| "text area missing after set_value".to_owned())?;
            let value = area.value.as_deref().unwrap_or("");
            if !value.contains("AlterC GUI smoke line") {
                return Err(format!("value after set_value was {value:?}"));
            }
            Ok(format!(
                "snapshot={} value_bytes={} elapsed={}ms",
                fresh.snapshot.0,
                value.len(),
                outcome.results.iter().map(|r| r.elapsed_ms).sum::<u64>()
            ))
        }),
    ));

    // 4. Focus text area, cmd+a, type replacement text, verify.
    tasks.push((
        "type_text_and_key",
        run_task("type_text_and_key", || {
            let obs = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
            let text_area = find_text_area(&obs)
                .ok_or_else(|| "no editable text area in TextEdit".to_owned())?;
            let target = ElementRef::new(obs.snapshot, text_area.id);
            let plan = ActionPlan::new(
                obs.snapshot,
                vec![
                    Step::new(Some(target), Action::Press),
                    Step::new(
                        None,
                        Action::Key {
                            combo: "cmd+a".to_owned(),
                        },
                    ),
                    Step::new(None, Action::TypeText("AlterC GUI smoke typed".to_owned())),
                ],
            );
            let outcome = gui(desktop.act(plan, &AtomicBool::new(false)))?;
            check_outcome(&outcome)?;
            let fresh = outcome
                .observation
                .ok_or_else(|| "act returned no fresh observation".to_owned())?;
            let value = find_text_area(&fresh)
                .and_then(|area| area.value.clone())
                .unwrap_or_default();
            if !value.contains("AlterC GUI smoke typed") {
                return Err(format!("value after type_text was {value:?}"));
            }
            Ok(format!(
                "snapshot={} value_bytes={} steps={}",
                fresh.snapshot.0,
                value.len(),
                outcome.results.len()
            ))
        }),
    ));

    // 5. WaitFor predicate against TextEdit.
    tasks.push((
        "wait_for_text",
        run_task("wait_for_text", || {
            let obs = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
            let outcome = gui(desktop.act(
                ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(
                        None,
                        Action::WaitFor {
                            predicate: Predicate::TextAppears {
                                text: "AlterC GUI smoke typed".to_owned(),
                            },
                            timeout_ms: 3000,
                        },
                    )],
                ),
                &AtomicBool::new(false),
            ))?;
            check_outcome(&outcome)?;
            Ok(format!(
                "snapshot={} waited={}ms",
                outcome.new_snapshot.map(|s| s.0).unwrap_or(0),
                outcome.results.iter().map(|r| r.elapsed_ms).sum::<u64>()
            ))
        }),
    ));

    // 6. SelectText inside the text area.
    tasks.push((
        "select_text",
        run_task("select_text", || {
            let obs = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
            let text_area = find_text_area(&obs)
                .ok_or_else(|| "no editable text area in TextEdit".to_owned())?;
            let target = ElementRef::new(obs.snapshot, text_area.id);
            let outcome = gui(desktop.act(
                ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(
                        Some(target),
                        Action::SelectText("smoke".to_owned()),
                    )],
                ),
                &AtomicBool::new(false),
            ))?;
            check_outcome(&outcome)?;
            Ok(format!(
                "snapshot={} elapsed={}ms",
                outcome.new_snapshot.map(|s| s.0).unwrap_or(0),
                outcome.results.iter().map(|r| r.elapsed_ms).sum::<u64>()
            ))
        }),
    ));

    // 7. Screenshot capture (permission + PNG sanity).
    tasks.push((
        "observe_screenshot",
        run_task("observe_screenshot", || {
            let mut req = ObserveRequest::new("TextEdit");
            req.include_screenshot = true;
            req.page_size = Some(20);
            let obs = gui(desktop.observe(&req))?;
            let shot = obs
                .screenshot
                .ok_or_else(|| "screenshot missing".to_owned())?;
            if !shot.png.starts_with(&[0x89, b'P', b'N', b'G']) {
                return Err("screenshot bytes are not PNG".to_owned());
            }
            Ok(format!(
                "snapshot={} png_bytes={} size={}x{}",
                obs.snapshot.0,
                shot.png.len(),
                shot.width,
                shot.height
            ))
        }),
    ));

    // 8. Observe Calculator.
    tasks.push((
        "observe_calculator",
        run_task("observe_calculator", || {
            let obs = gui(desktop.observe(&ObserveRequest::new("Calculator")))?;
            let buttons = obs
                .elements
                .iter()
                .filter(|element| element.role.to_lowercase().contains("button"))
                .count();
            if obs.elements.is_empty() {
                return Err("Calculator returned no elements".to_owned());
            }
            Ok(format!(
                "snapshot={} elements={} buttons={}",
                obs.snapshot.0,
                obs.elements.len(),
                buttons
            ))
        }),
    ));

    // 9. Press 1 + 2 + 3 = on Calculator and verify 15.
    tasks.push((
        "act_calculator_sequence",
        run_task("act_calculator_sequence", || {
            let obs = gui(desktop.observe(&ObserveRequest::new("Calculator")))?;
            let mut steps: Vec<Step> = Vec::new();
            if let Some(clear) = find_button(&obs, &["AC", "Clear", "C", "All Clear"]) {
                steps.push(Step::new(
                    Some(ElementRef::new(obs.snapshot, clear.id)),
                    Action::Press,
                ));
            }
            let sequence = [
                find_button(&obs, &["1"]).ok_or_else(|| "button 1 missing".to_owned())?,
                find_button(&obs, &["2"]).ok_or_else(|| "button 2 missing".to_owned())?,
                find_button(&obs, &["+", "Plus", "Add", "add"])
                    .ok_or_else(|| "button + missing".to_owned())?,
                find_button(&obs, &["3"]).ok_or_else(|| "button 3 missing".to_owned())?,
                find_button(&obs, &["=", "Equals", "Result"])
                    .ok_or_else(|| "button = missing".to_owned())?,
            ];
            for button in sequence {
                steps.push(Step::new(
                    Some(ElementRef::new(obs.snapshot, button.id)),
                    Action::Press,
                ));
            }
            let outcome = gui(desktop.act(
                ActionPlan::new(obs.snapshot, steps),
                &AtomicBool::new(false),
            ))?;
            check_outcome(&outcome)?;
            let fresh = outcome
                .observation
                .ok_or_else(|| "act returned no fresh observation".to_owned())?;
            let found_15 = fresh.elements.iter().any(|element| {
                element
                    .label
                    .as_deref()
                    .map(|label| label.trim() == "15")
                    .unwrap_or(false)
                    || element
                        .value
                        .as_deref()
                        .map(|value| value.trim() == "15")
                        .unwrap_or(false)
            });
            if !found_15 {
                let labels: Vec<String> = fresh
                    .elements
                    .iter()
                    .take(14)
                    .filter_map(|element| element.label.clone().or(element.value.clone()))
                    .collect();
                return Err(format!("15 not present after sequence; visible={labels:?}"));
            }
            Ok(format!(
                "snapshot={} steps={}",
                fresh.snapshot.0,
                outcome.results.len()
            ))
        }),
    ));

    // 10. Stale snapshot is rejected with expected/current and no state change.
    let stale_ok = run_task("stale_snapshot_rejected", || {
        let first = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
        let area =
            find_text_area(&first).ok_or_else(|| "no editable text area in TextEdit".to_owned())?;
        let stale_target = ElementRef::new(first.snapshot, area.id);
        let second = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
        let plan = ActionPlan::new(
            first.snapshot,
            vec![Step::new(
                Some(stale_target),
                Action::SetValue("stale smoke must not apply".to_owned()),
            )],
        );
        match desktop.act(plan, &AtomicBool::new(false)) {
            Err(GuiError::StaleSnapshot { expected, current }) => {
                if expected != first.snapshot || current != second.snapshot {
                    return Err(format!(
                        "unexpected stale ids expected={} current={} (first={} second={})",
                        expected.0, current.0, first.snapshot.0, second.snapshot.0
                    ));
                }
                let fresh = gui(desktop.observe(&ObserveRequest::new("TextEdit")))?;
                let value = find_text_area(&fresh)
                    .and_then(|area| area.value.clone())
                    .unwrap_or_default();
                if value.contains("stale smoke must not apply") {
                    return Err("stale plan mutated the note".to_owned());
                }
                Ok(format!(
                    "expected_snapshot={} current_snapshot={} untouched=true",
                    expected.0, current.0
                ))
            }
            Err(other) => Err(format!("expected StaleSnapshot, got {other}")),
            Ok(_) => Err("stale plan unexpectedly succeeded".to_owned()),
        }
    });
    tasks.push(("stale_snapshot_rejected", stale_ok));

    for (name, ok) in &tasks {
        if *ok {
            passed += 1;
        }
        println!("TASK_RESULT name={name} ok={ok}");
    }
    let total_ms = started.elapsed().as_millis();
    println!(
        "SUMMARY passed={passed}/{total} total_ms={total_ms} private_skylight={}",
        std::env::var("ALTERC_GUI_PRIVATE_SKYLIGHT")
            .map(|value| value == "1")
            .unwrap_or(false)
    );
    if passed != total {
        std::process::exit(1);
    }
}

fn run_task<F>(name: &str, body: F) -> bool
where
    F: FnOnce() -> Result<String, String>,
{
    let started = Instant::now();
    match body() {
        Ok(detail) => {
            println!(
                "TASK name={name} ok=true ms={} detail={}",
                started.elapsed().as_millis(),
                detail.replace('\n', " ")
            );
            true
        }
        Err(error) => {
            println!(
                "TASK name={name} ok=false ms={} error={}",
                started.elapsed().as_millis(),
                error.replace('\n', " ")
            );
            false
        }
    }
}

fn check_outcome(outcome: &ActOutcome) -> Result<(), String> {
    for (index, result) in outcome.results.iter().enumerate() {
        if !result.ok {
            return Err(format!(
                "step {} failed: {}",
                index + 1,
                result.error.as_deref().unwrap_or("unknown error")
            ));
        }
    }
    Ok(())
}

fn find_text_area(observation: &Observation) -> Option<&Element> {
    observation
        .elements
        .iter()
        .find(|element| {
            element.editable
                && !element.secure
                && (element.role.to_lowercase().contains("textarea")
                    || element.role.to_lowercase().contains("text area")
                    || element.role.to_lowercase().contains("textfield")
                    || element.role.to_lowercase().contains("text field")
                    || element.role.to_lowercase().contains("edit"))
        })
        .or_else(|| {
            observation
                .elements
                .iter()
                .find(|element| element.editable && !element.secure)
        })
}

fn find_button<'a>(observation: &'a Observation, labels: &[&str]) -> Option<&'a Element> {
    observation.elements.iter().find(|element| {
        let role_ok = element.role.to_lowercase().contains("button");
        let label = element
            .label
            .as_deref()
            .or(element.value.as_deref())
            .unwrap_or("")
            .trim();
        role_ok
            && labels
                .iter()
                .any(|wanted| label.eq_ignore_ascii_case(wanted))
    })
}

fn inspect(app: &str) {
    let desktop = match MacDesktop::with_options(MacOptions::from_env()) {
        Ok(desktop) => desktop,
        Err(err) => {
            println!("backend_init_error={err}");
            std::process::exit(1);
        }
    };
    let permissions = desktop.permissions();
    println!(
        "PERMISSIONS accessibility={} screen_recording={}",
        permissions.accessibility, permissions.screen_recording
    );
    match desktop.observe(&ObserveRequest::new(app)) {
        Ok(obs) => {
            println!(
                "OBSERVE app={} snapshot={} elements={} truncated={} total={}",
                obs.app,
                obs.snapshot.0,
                obs.elements.len(),
                obs.truncated,
                obs.total_elements
            );
            for element in &obs.elements {
                println!(
                    "[{}] role={} label={:?} value={:?} enabled={} editable={} secure={} focused={} actions={:?}",
                    element.id.0,
                    element.role,
                    element.label,
                    element.value,
                    element.enabled,
                    element.editable,
                    element.secure,
                    element.focused,
                    element.actions
                );
            }
        }
        Err(err) => println!("OBSERVE_ERROR {err}"),
    }
}
