# AlterC design tokens

These are the values the UI code uses. They live in `apps/alterc-desktop/src/palette.rs`, `motion.rs` and `i18n.rs`. If a value is not in this file, it does not exist in the UI.

## Colour

### Ink host (always, in light and dark)

The dock, puck, peek, live panel, report card, recording state, mark menu and Settings hand-off all render on ink, independent of `config.theme`.

| Role | Hex / value | Use | Contrast on ink |
|---|---|---|---:|
| ink | `#0C1415` | background of every floating surface | — |
| bone | `#E9F0EA` | primary text and icons | 16.08 : 1 |
| signal | `#FF7A3D` | primary action fill, completed ticks, needle, gap fill, success accent | 7.19 : 1 |
| dim | `#8FA09B` | secondary text, meta, neutral notice dot | 6.81 : 1 |
| cobalt | `#2B46FF` | app icon / brand asset only, never UI | 3.04 : 1 |
| hover | `#182527` | hover fill on ink (also `bone @ 8%`) | — |
| hint | `bone @ 40%` | placeholder, multiline hint | — |
| tick off | `bone @ 20%` | unused 18-tick segments | — |
| secondary hover | `bone @ 10%` | secondary button hover | — |

Primary button on ink = signal fill with ink icon/text. Secondary buttons on ink = transparent with bone text, hover `bone @ 10%`. Notice dot: bone = success, dim = neutral, signal = error.

### Settings — light (`config.theme = Light`, or System when macOS is light)

| Role | Hex | Use | Contrast |
|---|---|---|---:|
| bg | `#F1F5F1` | window background | — |
| surface | `#FFFFFF` | tables, inputs, raised controls | — |
| border | `#D5DDD9` | 1 px row/control borders and hairlines | 1.26 : 1 (decorative) |
| text | `#0C1415` | primary text | 16.93 : 1 on bg |
| muted | `#5C6B68` | helper text, meta, secondary labels | 5.07 : 1 on bg, 5.59 : 1 on surface |
| signal | `#B23A12` | selected segment/link/primary fill, focus border | 5.44 : 1 on bg, 5.99 : 1 on surface |
| on signal | `#FFFFFF` | text/icon on signal fill | 5.99 : 1 |

`#FF7A3D` is never painted on light Settings surfaces. Light primary buttons use signal `#B23A12` fill with white text.

### Settings — dark (`config.theme = Dark`, or System when macOS is dark)

| Role | Hex | Use | Contrast |
|---|---|---|---:|
| bg | `#0C1415` | window background | — |
| surface | `#141F21` | tables, inputs | — |
| surface-2 | `#182527` | nested rows, hover tint, code blocks | — |
| border | `#223032` | 1 px borders and hairlines | 1.23 : 1 (decorative) |
| text | `#E9F0EA` | primary text | 16.08 : 1 on bg, 14.52 : 1 on surface |
| muted | `#8FA09B` | helper text, meta | 6.81 : 1 on bg, 6.15 : 1 on surface, 5.75 : 1 on surface-2 |
| signal | `#FF7A3D` | selected segment/link/primary fill, focus border | 6.49 : 1 on surface, 6.08 : 1 on surface-2 |
| on signal | `#0C1415` | text/icon on signal fill | 7.19 : 1 |

There is no separate danger, success or warning hue in Settings. Destructive actions are secondary buttons. Selection, focus, active state and the primary action use signal; text carries the meaning.

### Transparency and isolation

- Hover fills, focus rings and disabled states use the listed colours with alpha; no new hue is mixed.
- Every ink surface is solid. No blur, vibrancy, backdrop filters, gradients or shadows.
- Contrast values are WCAG 2.x sRGB ratios computed from the hex codes above; `palette.rs` tests enforce the accessibility floors.

## Typography

Script slots, not per-language components:

| Slot | Family | Notes |
|---|---|---|
| latin | Instrument Sans | bundled (Regular / Medium / SemiBold / Bold), SIL OFL 1.1 |
| arabic | Vazirmatn | bundled (Regular / Medium / SemiBold / Bold), SIL OFL 1.1; covers Persian and Arabic |
| cjk | System CJK fallback | PingFang SC on macOS, Microsoft YaHei on Windows, Noto Sans CJK on Linux; not bundled |

Adding a language later means adding one font slot and one row in the copy table, not touching components. Free text takes the font of its strong script; mixed text uses that slot with glyph fallback for the other script. Numbers and technical readouts use tabular numerals and stay LTR.

| Role | Size / line height | Weight | Family |
|---|---|---|---|
| Typed input (and hint) | 15 / 22 (CJK 24) | 500 | active script; hint uses UI language |
| Report body | 14 / 22 | 400 | per-paragraph script |
| Report header, live panel title | 16 / 24 | 600 | UI slot |
| Peek status line | 13 / 18 | 400 | per-status script |
| Peek meta | 11 / 16 | 400 | UI slot, LTR digits isolated |
| Chip / notice | 11 / 16 | 400 | UI slot |
| Mark menu | 13 / 20 | 400 | UI slot |
| Settings body | 13 / 20 | 400 | UI slot |
| Settings helper | 12 / 18 | 400 | UI slot |
| Settings section title | 15 / 22 | 600 | UI slot |
| Settings sidebar | 13 / 20 | 400, active 600 | UI slot |
| Readouts (timer, step, counters, masked key) | tabular | — | LTR, centred in their slot |

`line_height(active_script)`: 22 px for Latin/Persian/Arabic at 15 px, 24 px for CJK at 15 px. This is the basis of every composer height calculation. Text never has a fixed pixel width; budgets allow +40% string length. Status lines clamp to 2 lines and the peek grows 64 → 82 px. Paths, URLs and keys use middle truncation; names use tail truncation. No progress is shown with a percentage unless a real API reports one (none do).

## Geometry

### Floating host

| Element | Value |
|---|---|
| Default dock | 420 × 56 idle; horizontal padding 12 px; vertical padding 10 px; radius 20 px |
| Dock position | top-centre of the monitor under the cursor, 12 px below the work-area top |
| Dock permanent children | mark 24 px, composer, circular action button 36 × 36 with 18 px icon; LTR order mark/text/button, RTL mirrored |
| Spacing | 10 px between mark and text, 10 px between text and button |
| Typing width | 420 ↔ 560, once per empty/non-empty transition, 180 ms; no further width tween |
| Multiline (N ≥ 2) | mark top at 11 px; text per script line height; button bottom-end; bottom row 36 px with `↵ Send · ⇧↵ New line` hint 11/16 at 40% bone on the opposite side |
| Multiline height | `12 + line_height(script) × N + 8 + 36 + 12 + 30 × R` |
| Single-line height | `56 + 30 × R` |
| Optional rows `R` | chip then notice; each 24 px row plus 6 px top gap = 30 px when present; aligned to the text column; only with real data |
| Context chip | `Screen · N` 11/16, fill `bone @ 10%`, radius 6 px, horizontal padding 8 px, × 16 px |
| Notice | 6 px dot (bone success / dim neutral / signal error) + 11/16 bone text + × 16 px |
| Line cap | 7 lines, then internal scroll with 12 px top/bottom edge fades, no scrollbar |
| Prompt rotation | every 4200 ms, instant swap, only when focused + empty + not running/recording; Auto cycles only the resolved system language (English if unsupported), a locked language cycles only its own pool |
| Mark menu | same 420 px width and horizontal origin as the dock/composer; opens 6 px below it; radius 16 px; `surface-2` background (`#182527` on ink) with 1 px border and 6 px padding; two 44 px rows at 13.5/20 with 16 px icons and 10 px radius; 1 px separator; 34 px helper/footer text at 11.5/16; rows `Capture text from screen…` (crop icon, tooltip: selects a screen area and adds its text to the prompt) and `Settings`; Up/Down/Enter/Esc keyboard navigation; disabled item at 40% |
| Action button | 36 px circle; empty = mic, text = send, recording = stop/cancel square; fill signal for send, bone tint otherwise; ink icon |
| Recording | same dock 420 × 56; mark 28 px with VU needle around 90° ± 50°; five bars 2 px wide, 4 px apart, signal, heights `4 + 14 × level` from five consecutive 60 ms samples; tabular timer `0:07` 13/18; action button shows stop square and cancels; Esc cancels |
| Transcribing | dock 420 × 56; mark 24 px with 1.4 s orbit; status text 15/22 bone; timer/bars removed; action button hidden with 36 px reserved; transcript only fills the composer |
| Puck | tile 48 × 48, radius 11 px, 16 px from work-area edges or saved position; scaled master mark; 18 ticks |
| Peek | 280 px wide, radius 16 px, ink, padding 13 px vertical / 12 px horizontal, 8 px from puck toward screen centre, centre-aligned vertically with puck; height 64 px (one line) or 82 px (two lines); status text 13/18 max 2 lines; meta 11/16 dim; Stop 24 × 24 radius 6 px with 9 px square; closes 200 ms after pointer leaves |
| Live panel | 420 px wide, radius 20 px, ink, padding 16 px, height 132 px one line / 150 px two lines; header with mark 24 px, title 16/24 600, close button at end (28 × 28; icon 12 px); status 13/18 max 2 lines; meta 11/16 at 16 px; footer Stop button 32 px radius 8 px signal fill, ink text 13/20 600, at end |
| Report card | 420 px wide, max height 420 px, radius 20 px, ink, padding 16 px; follows report dominant language/direction (fallback UI); header `Report` 16/24 600 in that language + one 32 × 32 X at end edge (right LTR, left RTL) with 15 px icon and localized aria-label; body 14/22 final text only, internal scroll with 12 px fades; footer empty except pending confirmation shows only `Confirm & run` / `Cancel` 32 px buttons; Esc closes |
| Brain/host mark in Settings | About mark 64 px |

All sizes are logical pixels multiplied by the monitor scale factor. Window bounds are clamped to the work area (menu bar / taskbar / panel excluded).

### Settings

Window 880 × 620, minimum 760 × 540. Sidebar 216 px with mark 24 px, `AlterC`, version and a `Settings` caption. Eight items numbered `01`–`08` in order General, Models, Voice, Recipes, Permissions, Agents & MCP, History & logs, About, with 1 px separators after 01, 04 and 06. About is always last. Voice uses the TinyASR kit/language-pack table plus a separate Speech output section (Read final report aloud, off by default) and legacy cleanup; Models lists providers; Recipes lists Workflow IR entries (built-in / user / learned / docs pack). Active item: bold text plus an 8 × 2 px signal tick at the start edge (right in RTL), no pill background; hover adds only a tint. Row height 52 px with 1 px hairlines; controls/actions at the row end; helper 12/18 muted. Content column max-width 640 px, padding 32 px. Controls: 32 px tall radius 8 px; primary = signal fill with ink text in dark or white text in light; secondary = transparent with 1 px border; focus = 2 px signal border, no glow; switch 34 × 20 with 16 px knob and 140 ms travel; input 32 px radius 8 px; segmented = 32 px buttons with 1 px border, selected uses signal border+text, others use border/muted. Hover/focus 140 ms. Content below 560 px available width turns each row two-line (title + meta/URL, then action). Destructive actions arm on first click and run on second; label becomes `Sure? ` + label; outside click, Esc or 3 s idle disarms. No confirm dialogs. Add key stays a separate regular window 560 × 560 (min 500 × 520).

## Progress and onboarding

- TinyASR download progress is a 4 px capsule bar, radius 2 px, signal fill on the Settings border track. It reports real bytes and percentage (`12.4 / 42.3 MB`); it is indeterminate (static 35% fill) only until content-length arrives. No gradients; no extra animation, so Reduce Motion needs no separate path. Cancel removes staging `.part` files.
- Onboarding is a separate 560 × 600 window (min 520 × 540) using the same Settings tokens and type scale, four steps (Welcome, Voice, Shortcut, Done), keyboard navigation and full RTL. It never runs in bench/test mode. Header brand and step dots mirror together: brand and active dots anchor to the start edge (left LTR, right RTL), and step dots read in direction order. Step dots use 6 px dots with the active step 18 × 6 px signal. Language chips show native name + pack MB, mirrored row by row in RTL; the download summary is `Kit X MB + packs Y MB = Z MB` with no internal pack ids. The global shortcut is stored as keycode + modifiers and displayed with macOS symbols (⌃⌥C, ⌥C) as tactile keycaps that stay LTR inside RTL layouts; the custom capture field toggles recording with click or Esc.

## Motion

| Token | Value | Use |
|---|---:|---|
| `D_MICRO` | 120 ms | initial dock content fade/scale, reduced-motion flight fade, menu/peek fade |
| `D_STATE` | 160 ms | needle move to a step tick; wait before report opens |
| `D_LINE` | 180 ms | composer width once, multiline growth/collapse |
| `D_COLLAPSE` | 180 ms | dock content gathers into the mark |
| `D_FLIGHT` | 320 ms | mark flies to puck; spring stiffness 320, damping 26, mass 1 |
| `D_BLOOM` | 260 ms | report/live open from anchor |
| `D_SNAP` | 240 ms | completion needle snap, error needle move, success gap fill + pulse |
| `PEEK_CLOSE` | 200 ms | peek closes after pointer leaves |
| `PEEK_HOVER` | 120 ms | hover dwell before peek |
| `PEEK_HOLD` | 250 ms | press-and-hold before peek |
| Standard easing | `cubic-bezier(0.2, 0.8, 0.2, 1)` | all tweened state changes |
| Spring | `k = 320, c = 26, m = 1` | collapse → flight; overshoot clamped to ≤ 4 px in code |
| Needle snap | damped overshoot 7% (within 6–8%) | done snap to 45° |
| Orbit (puck, k = 0) | 2400 ms / turn, linear | working before first Step |
| Orbit (transcribing) | 1400 ms / turn, linear | transcription |
| VU smoothing | 60 ms moving average | level samples |
| VU rate | 30 Hz | Swift `--levels` -> stderr -> Rust |
| Prompt rotation | 4200 ms sleep | one timer only, instant swap |

Rules: animate only transform, opacity, size, angle and position. One animation controller with one ticker, active only during animations (and 30 Hz while recording). Idle has no frame ticker; the only idle timer is the 4200 ms prompt sleep. A closed host stops its ticker. Full-window open/close takes 260 ms, close 120 ms. The animation controller is `motion.rs`; no new dependency is required.

Reduce Motion: flight becomes a 120 ms fade at the destination; no permanent needle orbit (arc/ticks/text carry state); no overshoot or pulse; height/angle changes step without tweening; peek appears with a 120 ms fade. Information is identical.

## Copy (four languages)

| Role | فارسی | English | العربية | 中文 |
|---|---|---|---|---|
| Working | در حال اجرا… | Working… | قيد التنفيذ… | 正在执行… |
| Transcribing | در حال تبدیل گفتار… | Transcribing… | جارٍ تحويل الكلام… | 正在转写… |
| Done | انجام شد | Done | تم | 完成 |
| Stopped | متوقف شد | Stopped | تم الإيقاف | 已停止 |
| Stopped — error | متوقف شد — خطا | Stopped — error | تم الإيقاف — خطأ | 已停止 — 出错 |
| Step and time | گام 3 از 18 · 0:24 | Step 3 of 18 · 0:24 | الخطوة 3 من 18 · 0:24 | 第 3 步，共 18 步 · 0:24 |
| Report title | گزارش | Report | التقرير | 报告 |
| Stop | توقف | Stop | إيقاف | 停止 |
| Close | بستن | Close | إغلاق | 关闭 |
| Menu: Settings | تنظیمات | Settings | الإعدادات | 设置 |
| Menu: Capture text | گرفتن متن از صفحه… | Capture text from screen… | التقاط نص من الشاشة… | 从屏幕截取文字… |
| Menu tooltip | ناحیه‌ای از صفحه را انتخاب کن؛ متنش به پرامپت اضافه می‌شود. | Select a screen area; its text is added to your prompt. | اختر منطقة من الشاشة؛ يُضاف نصها إلى طلبك. | 选择屏幕上的一个区域，其中的文字会添加到你的提示中。 |
| Context chip | صفحه · N | Screen · N | الشاشة · N | 屏幕 · N |
| Multiline hint | ↵ ارسال · ⇧↵ خط جدید | ↵ Send · ⇧↵ New line | ↵ إرسال · ⇧↵ سطر جديد | ↵ 发送 · ⇧↵ 换行 |

Existing Settings copy, notices, tool errors and "Transcript added" strings are kept. Plurals are formatted as whole templates with a count placeholder (for example `Screen · {n}`), never by concatenating translated fragments. Latin technical tokens inside a Persian/Arabic sentence are isolated LTR in the bidi layer. Names of languages appear in their own script (`English`, `فارسی`, `العربية`, `中文`), centred in the picker; System falls back to English when the OS language is unsupported. Spoken language stays independent from UI language.

## Direction, alignment and bidi

`ui_dir` is RTL when the interface language is Persian or Arabic, otherwise LTR. Dock, menu, Settings sidebar/rows, row order and directional icons mirror from `ui_dir` only. The report card follows the report's dominant language (`report_card_lang`) for title, buttons, X position and paragraph fallback; if the report has no strong characters it falls back to UI direction. Content direction never moves the mark, needle, arc, ticks or layout outside these rules.

| Content | Direction | Alignment |
|---|---|---|
| UI chrome (titles, labels, helper, buttons, menu, placeholder, notice, empty state, peek/live titles, Settings/About) | `ui_dir` | `start(ui_dir)` |
| Report card title, footer buttons, X position | report dominant language direction | `start(report dir)` |
| Typed input | `content_dir(input, ui_dir)` (first strong char per UBA; digits/punctuation/emoji fall back to `ui_dir`) | `start(content dir)`; placeholder always `ui_dir` |
| Report body | each paragraph/list item independently `content_dir(paragraph, ui_dir)` | `start(paragraph dir)` |
| Live status line | `content_dir(status, ui_dir)` inside its text column | `start(status dir)`; meta is UI (`ui_dir`, LTR digits isolated) |
| Pure readouts (recording timer, counters, percentages) | LTR | centred in slot, tabular |
| Raw technical values (URL, path, model id, masked key, JSON, tool log, code) | LTR | left/start in their own cell with middle ellipsis, even in an RTL row |
| Language names | own script | centred |
| Empty / no strong character | `ui_dir` | `start(ui_dir)` |

Bidi isolation: every Latin token inside a Persian/Arabic sentence (URL, path, model name, key, `Esc`, `↵`, `0:24`, `3/18`) is wrapped in an LTR isolate (`LRI…PDI` or `FSI…PDI`) at the text layer, with trailing punctuation outside the isolate. Skia/Freya always receives an explicit base direction per block; alignment is logical (`start`/`end`), never hard-coded left/right for content. IME composition keeps the direction and alignment of the language being typed. The caret, question mark, period, parentheses and quotes must not jump at RTL/LTR boundaries.

Required direction checks (also in `STATES.md` acceptance):

1. UI and text in the same language: right/left correct.
2. Persian UI + typed English: dock layout RTL (mark right, button left), typed text LTR and left-aligned, Persian placeholder right-aligned.
3. English UI + typed Persian: dock layout LTR, typed text RTL and right-aligned.
4. Persian UI + input `123` or empty: right-aligned; timer `0:07` LTR and centred.
5. Mixed report: Persian paragraph right-aligned, English paragraph left-aligned; title/buttons follow `ui_dir`.
6. Persian Settings: rows/labels right-aligned; URL/key/JSON LTR left-aligned in their own cell.
7. English live status in Persian UI: left-aligned inside the text column; Persian meta right-aligned with isolated digits.
8. In RTL text editing, caret and punctuation stay in place when typing or deleting mid-string.

RTL layout mirrors mark position, button position, text column alignment, paddings and directional icons (send/back). It never mirrors the mark, needle, arc or 18 ticks. Puck, peek, live panel and report anchor to physical screen edges and are never mirrored as cards; their content follows `ui_dir`.

## 2026-12-30 UI/UX remediation (post-1.0.0 code)

- Settings content uses 14 px vertical blocks with 1 px hairlines, 32 px side padding and a 1 px sidebar/content divider; sidebar rows are 52 px with the 8 × 2 px signal tick on the start edge.
- Models provider rows keep the provider header and `Add` button on one line; key rows are bordered 10 px surfaces with icon at start, key metadata in a flexible middle column and a fixed action group (Use, Test, trash) at the row end. In RTL the row mirrors and the `ACTIVE` badge sits beside the key title, never above the actions.
- History & logs cards are flat bordered surfaces with a real date, content-direction prompt/summary, localized meta line and a bordered log block. Log lines are content-aware (Persian/Arabic lines use Vazirmatn and right alignment; technical lines use Menlo and left alignment); long unbroken tokens get zero-width break opportunities and each line clips with an ellipsis at two visual lines so nothing overflows the card.
- Recipes rows have a flexible text column (`width: fill`) and either a single end-side action or a separate action row underneath when more than one action exists. This fixes the collapsed one-character-per-line ids that used to appear when the action row stole the width. Import uses the same split layout with the input flexing and the Import button fixed.
- About mirrors in RTL: the 64 px mark aligns to the start edge (right in RTL), and link rows reverse order so Website/Release/Changelog read right-to-left while keeping the same end alignment.
- Voice language chips mirror row by row, pack rows isolate Latin pack ids, and suggested-pack copy shows covered native language names instead of `pack.id (languages)`.
- The mark menu is a popover, not a detached context menu: same width as the composer (420 px), same horizontal origin, 16 px radius, 6 px padding, 44 px rows and 16 px icons. Icons sit on the start edge (right in RTL) inside a wrapping text column so they cannot be squeezed to zero width. The first row uses a subtle 18/255 bone tint instead of a heavy grey selection block.
