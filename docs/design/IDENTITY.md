# AlterC identity: the live rotary dial

AlterC is a local-first command layer for macOS. A prompt becomes a real task: the model plans, calls tools, controls the desktop, and reports back in plain language. The interface has to show that work honestly without turning the screen into a dashboard.

The whole app is one continuous instrument. It starts as a quiet ink dock. While you type it stretches to fit the text. Voice turns it into a recorder. Sending a task collapses the dock into the mark, flies it to a corner as a 48 px puck, and opens into a live panel or a report when there is something to read. Only the final answer lives in the floating host. Steps, tool output and interim model text stay in Settings → History & logs behind **Show request logs**.

## The metaphor: a dial that reports real state

The AlterMode mark is an open ring, a centre hub and an orange needle. We treat it as a dial, not a logo sticker:

- the ring is the task. The gap is unfinished work; filling it with signal colour means the task completed.
- the needle is attention. It rests at 45° north-east (Keys), swings around 90° while recording with live input level, points at the current 18-tick step while a planner runs, and points at 135° for an error.
- the 18 ticks are the real planner steps (`MAX_STEPS = 18`). Ticks only fill when a real `Step` arrives. Before the first step the ticks are empty and the needle orbits; no fake progress is drawn.

Every angle in the app is measured from the top, clockwise positive:

| Position | Angle | Use |
|---|---:|---|
| 0° | top | orbit origin and tick 0 |
| 45° | north-east | rest, Keys, completed task |
| 90° | east | recording centre |
| 135° | south-east | error |
| 120° | — | reserved Voice mode (not a mode switcher in this pass) |
| 195° | — | reserved Recipe mode |
| 270° | — | reserved Agents mode |

The dial, the needle, the gap, the arc and the tick fill direction are never mirrored in RTL. They always run clockwise. Only layout order, directional icons and `start`/`end` paddings mirror.

## Anatomy of the mark

The master grid is 64 × 64 with the centre at (32, 32).

| Part | Geometry |
|---|---|
| Ring | `r = 21`, `stroke = 4.2`, `stroke-dasharray="98 35"`, rotated `-60°` around the centre |
| Hub | solid circle `r = 4` at the centre |
| Needle | line from (32, 32) to (43.5, 20.5), length 16.25, `stroke = 4.2`, round caps |

Rest position is the needle at 45° (the drawn direction toward 43.5, 20.5).

### Size variants

| Use | Size | Geometry |
|---|---:|---|
| Dock, recording, live/report header | 24 px (28 px recording) | Optical version: ring stroke 2 px, hub radius 2.5 px, needle stroke 2 px, drawn in a 24-unit viewBox and scaled for 28 px |
| Puck | 48 px | Master geometry × 48/64: ring `r = 15.75 px`, stroke 3.15 px, hub `r = 3 px`, needle 12.19 px, stroke 3.15 px |
| About | 64 px | Master geometry at 1:1 |

### The 18-tick scale (puck only)

Eighteen round-capped lines, 1.5 × 2 px, sit on radius 20.5 px outside the ring, starting at 0° (top) and stepping 20° clockwise. Unfilled ticks are bone at 20% opacity; completed ticks are signal `#FF7A3D`. Tick `k` belongs to planner step `k + 1`. `k` is clamped to 18.

The needle angle for a completed step count `k` is `20° × k`, clamped to 18, approached in 160 ms. With `k = 0` and a running task the needle makes one full linear turn every 2.4 s. While transcription runs it makes one linear turn every 1.4 s. In idle there is no rotation at all.

### Gap and state variants

- Running before first step: open ring, empty ticks, needle orbit.
- Running with steps: open ring, `k` filled ticks, needle fixed on tick `k`.
- Done: the gap fills with signal (full ring), the mark pulses scale 1.0 → 1.06 → 1.0, and the needle snaps to 45° with 6–8% overshoot in 240 ms.
- Stopped: needle returns to 45° in 200 ms, gap stays open, no success motion.
- Failed: ring alpha 40%, needle moves to 135° in 240 ms. No new colour is introduced for errors.

## One surface, one host

The floating host is always ink `#0C1415` in both themes, with no border, no drop shadow, no blur, no vibrancy and no OS material. Its four sizes are the same object at different scales:

```
puck 48  →  peek 280  →  live / report 420
```

The dock is the same ink surface before a task starts. Settings is the only surface that follows `config.theme`, because it is the place where you configure the app, not part of the instrument.

The single authored motion moment is the collapse and flight: the dock content gathers into the mark in 180 ms, the mark spins in place, then flies to the puck position in 320 ms with a spring (`stiffness 320`, `damping 26`, `mass 1`) and settles as a 48 px puck. Everything else stays quiet: fades and state changes are 120–260 ms, the prompt rotates without animation, and idle has zero per-frame work.

## Voice and copy

Interface text names what happens and what to do next. It avoids product adjectives, exclamation marks and apologies. Existing Settings strings, notice messages, tool errors and translations stay as they are in v0.2.6 unless a plural or a new state needs a line from the table in `TOKENS.md`.

- Say the actual error from the provider or tool, then the fix. Never replace it with a generic "Something went wrong".
- Report body is the final model answer, or the local command output. It never includes Activity, planner steps or tool logs.
- Buttons name their action: `Stop`, `Close`, `Use`, `Install`, `Remove`, `Grant Screen Recording`.
- Success, stopped and error are stated in text as well as shape: "Done", "Stopped", "Stopped — error". Colour is never the only signal.
- The composer placeholder rotates real example prompts only in the resolved interface language (Auto follows the macOS language; English when unsupported). It never mixes four languages or pretends to be typed text.

### Should

- show real timings and real step counts from events;
- make the report card follow the report's dominant language and direction while dock/menu/Settings follow ui_dir; technical values stay LTR isolated;
- keep one 32 × 32 X at the header end edge; pending confirmation uses the footer for Confirm & run / Cancel only;
- keep the reported host answer-only;
- give errors the real message and a recovery path;
- keep the dial clockwise and never mirrored;
- respect Reduce Motion with the same information delivered by shape and text;
- leave keyboard focus on the user's app unless they click into AlterC.

### Shouldn't

- add gradients, glass, glow orbs, sparkle icons, fake depth, heavy shadows or OS chrome;
- use cobalt `#2B46FF` in UI; it belongs inside the app icon and brand asset only;
- add a new danger colour (destructive actions are secondary buttons with in-place confirmation);
- add percentage bars, synthetic ticks or placeholder narration;
- auto-send a transcript;
- rotate or pulse anything in idle;
- take focus when a report opens automatically;
- hide or simplify v0.2.6 behaviour: report-only host, Settings logs behind a toggle, Ollama opt-in, Keychain-only keys, MCP opt-in, pick region, permissions, TTS.

## References: mechanism, not visual copy

| Source | What we take |
|---|---|
| `AlterMode/.github/assets/mark.svg`, `altermode.xyz`, `apps/alterc-desktop/assets/icon.svg` | Brand geometry and colour ownership; the dial is the same mark at every size |
| Dynamic Island patterns (`designspells.com/?tag=dynamic-island`) | One host that changes state and size instead of a new window per mode |
| Linear progress indicator (`designspells.com/spells/progress-indicator-animation-in-linear`) | Segmented, finite progress instead of an indeterminate bar when real steps exist |
| Hold-to-see / background dock patterns (`interfaces.show/photo-dials/`, `background-dock/`, `voice-recorder/`) | A small puck that reveals status on hover or hold while the real app stays in front |
| Wispr Flow HUD | Recording stays compact and level-reactive without becoming a separate studio UI |
| boring.notch | Desktop proof that hover-to-expand from a small anchor is discoverable |
| `emil-design-eng` | Frequency gating, named durations, exit matching entrance, reduce-motion shipped with motion |
| `impeccable` / `ui-taste` / `frontend-design` / `web-design-guidelines` | Grounded craft floor, clear hierarchy, restrained motion, real states |

Where a reference conflicts with the brief, the brief wins.

## Out of scope for this pass

These are recorded so they are not smuggled in later: menu-bar puck or tray icon, mouse halo / driving mode / global input snooping, auto-pause on user input, in-peek confirmation for sensitive actions, changes to autonomous behaviour, a mode switcher, or changes to `agent.rs` and the planner protocol. The 1.0.0 global shortcut comes from onboarding/Settings General and is stored as keycode + modifiers; the Swift helper is limited to permissions and 16 kHz WAV recording with `--levels`.
