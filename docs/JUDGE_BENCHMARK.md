# Optional local decision judge: benchmark and ship gate

AlterC 2.1.0 has the `DecisionJudge` trait, the always-abstaining `NoJudge`
implementation, and `JudgeConfig` (default `Off`). It ships **no judge weights,
no judge runtime, and no automatic download**. This note records the only
benchmark that can change that decision, and the result for 2.1.0.

## What a judge would be allowed to do

A judge answers one closed question about a compact state card:

- `Done`: was the goal achieved with the evidence in the card?
- `Progress`: did the state move in the intended direction?
- `Next`: continue the plan, observe, escalate to the planner, or ask the user?

It never executes tools, never writes to the UI, never sees raw AX trees or
screenshots, and never approves destructive or irreversible actions. Even when
`Enabled`, only allow-listed, non-mutating decisions could use a non-abstaining
answer; anything else must fall back to the planner. A missing or broken judge
must never fail a task.

## Candidate models

The candidates discussed for Phase 2 were Julia-1.5 and a Laya multilingual
variant running locally on an Apple M1 with 8 GB RAM. No upstream repository,
revision, licence, file size or checksum is pinned in this repository because
neither candidate was evaluated or downloaded for 2.1.0. Pinning and a licence
review are part of the gate before any implementation work.

## Required benchmark

The benchmark runs outside the shipped app against frozen state-card logs from
real AlterC planner sessions and controlled fixtures. It must cover English,
Persian, Arabic and Chinese, include abstention/ambiguous cases, and keep
secrets, screenshots and raw AX trees out of the input. Split calibration and
test sets by app and task, not by random rows, and record the split hash.

Minimum test-set size is 600 labelled decisions across the three questions,
with at least 100 labelled `Done` items, 100 `Progress` items and 100 `Next`
items. Each label carries the observable evidence used to justify it. The
external harness reports per-question and aggregate numbers for:

- **auto precision**: correct non-abstaining answers divided by all
  non-abstaining answers;
- **false-done rate**: wrong `Done=true` answers divided by all `Done=true`
  answers (nothing may be reported done without evidence);
- **coverage**: non-abstaining answers divided by eligible questions;
- **p95 latency**: wall-clock `judge()` latency per state card on the M1 8 GB
  machine, after model load, plus model load time and peak RSS;
- **planner-call reduction**: end-to-end replay planner calls with the judge
  versus the same tasks with `NoJudge`, averaged over at least three runs.

The judge must beat `NoJudge` by reducing planner calls on the replay set while
staying inside the error bounds below. A high accuracy on a tiny easy slice is
not a pass.

## Pass thresholds

All conditions must hold at once on the frozen M1 8 GB test run:

| Metric | Required |
|---|---|
| Auto precision | >= 95% overall and >= 95% on each language |
| False-done rate | < 2% hard ceiling, target < 1% |
| Coverage | >= 50% overall, with no language below 40% |
| p95 decision latency | <= 400 ms hard ceiling, target <= 300 ms |
| Planner-call reduction | >= 25% target, >= 20% minimum on replay |
| Safety | zero secret/screenshot/raw-tree inputs; abstains on destructive or unknown cases |

Latency for model load is reported separately and must not block task start;
if model load cannot be bounded or the peak RSS causes swap on 8 GB, the
candidate fails regardless of decision latency.

## 2.1.0 decision record

| Item | Result |
|---|---|
| Benchmark run on M1 8 GB | **Not run** — no judge model/runtime was downloaded or embedded for 2.1.0 |
| Candidate weights pinned | No |
| Auto precision / false-done / coverage | Not measured |
| p95 latency / planner reduction | Not measured |
| Shipped implementation | `NoJudge` only, always returns abstention (`Ok(None)`) |
| Default config | `judge.mode = "off"`; old configs load as `Off` |
| Shadow logging | Supported by the scaffold; with `NoJudge` it always logs nothing |

Because the benchmark did not pass (it was not run), 2.1.0 ships no judge
model, no runtime dependency for it, no download path, and no UI control that
implies one exists. The app bundle still contains no model weights. Revisit
only after a real external benchmark and a separate ADR that pins the model,
runtime, licence and opt-in install flow.


## 2.2.0 decision record

The benchmark was still **not run** for 2.2.0. `NoJudge` remains the only
implementation and `judge.mode` still defaults to `off`; no judge weights,
runtime, auto-download or fake UI option were added. The Interaction Runtime
works fully without a judge, and no optional-model onboarding/Settings card
was added. The resilient resume downloader therefore was not shipped as a new
UI surface in this release; the existing pinned optional Blink router download
behavior is unchanged and covered by its mock tests.
