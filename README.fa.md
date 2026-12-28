# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** اولین محصول [AlterMode](https://altermode.xyz) است: یک لایهٔ فرمان local-first برای دسکتاپ که با کیبورد، صدا و planner متنی کار می‌کند و در صورت نیاز از طریق MCP به agent harnessها هم سرویس می‌دهد. سایت استودیو [altermode.xyz](https://altermode.xyz) است و سورسش در ریپوی خصوصی [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) نگه‌داری می‌شود.

AlterC در private preview است. مک اول است؛ ویندوز و لینوکس بعد از آن می‌آیند.

## الان توی ریپو چی هست (نسخهٔ 0.2.1)

| بخش | وضعیت |
|---|---|
| `apps/alterc-desktop` | اپ مک روی Freya 0.5.4: پنل شناور بدون titlebar، composer بزرگ‌شونده با RTL/LTR، پنجرهٔ Settings، providerها، حلقهٔ autonomous agent، ورودی صدا و سوییچ MCP |
| `apps/alterc-desktop/swift/alterc_system.swift` | هلپر Swift برای وضعیت دسترسی‌ها، Apple Speech و ضبط WAV برای رونویسی ابری |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | سرور stdio MCP؛ تا وقتی در Settings روشن نشود درخواست‌ها را رد می‌کند |
| `crates/core` | config، modeها، پارس دستور، recipe، تشخیص جهت متن و helperها؛ ۱۳ تست |
| `crates/llm` | کلاینت OpenAI-compatible Chat Completions و Anthropic Messages، tool calling و رونویسی صدا؛ ۵ تست |
| `scripts/` — `ui-scan`، `ui-act`، `ui-ax`، `ui-app` | ابزارهای مک v1.2.0: Apple Vision OCR، دیتکتور 5.2MB Core ML، ورودی اسکریپتی، AX و launch/quit |
| `docs/CHECKLIST-v0.2.md`، `docs/ROADMAP.md`، `docs/MODELS.md` | چک‌لیست ساخت، رودمپ (تصمیم TinyASR باز است)، یادداشت مدل/لایسنس |
| سورس سایت | ریپوی خصوصی [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) |

## ساخت اپ مک

نیازها: Apple silicon، Xcode Command Line Tools، Rust stable، ImageMagick (`magick`) برای آیکون و نصب یک‌بارهٔ sidecarها.

```bash
./scripts/install.sh

cargo test -p alterc-core -p alterc-llm
cargo run -p alterc-desktop --bin alterc-desktop

apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

اسکریپت bundle باینری‌های `alterc-desktop` و `alterc-mcp` را می‌سازد، `alterc-system` را با `swiftc` کامپایل می‌کند، چهار sidecar و دیتکتور را داخل بسته می‌گذارد، آیکون را از SVG می‌سازد، `Info.plist` را با bundle id `xyz.altermode.alterc` و متن‌های مجوز میکروفون/Speech می‌نویسد و همه را ad-hoc sign می‌کند. هنوز Developer ID sign یا notarize نشده است.
روی M1 با رم 8GB و کش گرم: کامپایل release حدود 1m03s، خروجی 33MB `.app` و zip 16MB (`dist/AlterC-0.2.1-macos-arm64.zip`).

## استفاده از نسخهٔ 0.2

### پنل
- پنل کوچک شناور نزدیک بالای وسط صفحه باز می‌شود؛ با بلوک لوگو می‌شود جابه‌جایش کرد.
- حالت idle فقط لوگو، composer تک‌خطی، میکروفون/ارسال، انتخابگر صفحه و تنظیمات را دارد. با تایپ، عرض به 800px و ارتفاع composer تا ۶ خط رشد می‌کند.
- Enter ارسال می‌کند و Shift+Enter خط جدید می‌زند. متن فارسی/عربی راست‌چین و RTL می‌شود؛ لاتین چپ‌چین می‌ماند.
- دکمهٔ انتهای composer خالی = میکروفون، دارای متن = ارسال (آبی)، در حال اجرا = Stop.
- ردیف دوم فقط وقتی فعال است ظاهر می‌شود: انتخاب Voice و Model، و چیپ context صفحه بعد از انتخاب ناحیه.

### دستورهای محلی (بدون مدل)
`help`، `about`، `scan <app>` (پیش‌فرض Finder)، `open <url>`، `recipe list`، `recipe <name>` و `mode <keys|voice|recipe|agents>` محلی اجرا می‌شوند. اگر planner فعال کلید ذخیره‌شده داشته باشد، هر prompt (حتی جمله‌هایی که با `open` یا `scan` شروع می‌شوند) به مدل می‌رود و پارس محلی فقط fallback بدون کلید است.

### Planner خودگردان و Providerها
در Settings → Models & Providers شش کارت قابل ویرایش هست: OpenAI، OpenRouter، OpenCode (`https://opencode.ai/inference/openai/v1`)، CommandCode (`https://api.commandcode.ai/provider/v1` با هدر `CommandCode-Session-Id`)، Anthropic (`https://api.anthropic.com`) و Custom (OpenAI-compatible). Base URL و model هر کدام قابل تغییر است و یکی planner فعال است.
کلیدها فقط در macOS Keychain با service `xyz.altermode.alterc` و account برابر provider id ذخیره می‌شوند؛ config در `~/Library/Application Support/AlterC/config.json` است و هیچ secretی ندارد. دکمهٔ Test connection یک درخواست واقعی chat می‌فرستد.

متن آزاد یک حلقهٔ **autonomous** شروع می‌کند: مدل بدون تأیید مرحله‌به‌مرحله ابزارها را صدا می‌زند تا کار تمام شود، کاربر Stop بزند، یا ۱۲ مرحله پر شود. ابزارها: `scan_window`، `ax_windows`، `app_launch`، `click_text`، `type_text`، `press_key`، `wait_text`، `open_url`، `list_recipes`. Stop فقط بعد از پایان درخواست HTTP یا ابزار فعلی اعمال می‌شود؛ خطای دسترسی، اجرا را متوقف و در لاگ جلسه نشان می‌دهد.

### صدا
- Settings → Voice: موتور Auto / Apple Speech / Cloud transcription؛ زبان Auto / فارسی / en-US؛ provider مخصوص رونویسی و مدل ابری (پیش‌فرض `whisper-1`).
- با کلیک روی میکروفون صحبت کن و pause بزن؛ متن داخل composer می‌آید و **خودکار ارسال نمی‌شود**. کلیک دوم ضبط را لغو می‌کند.
- Apple Speech روی این مک انگلیسی (en-US، on-device) را دارد ولی **fa-IR را پشتیبانی نمی‌کند**؛ Auto فقط وقتی زبان پشتیبانی شود از Apple Speech استفاده می‌کند و هرگز برای صدا به endpoint مدل planner درخواست نمی‌زند. اگر Cloud transcription را صریح انتخاب کنی، یک WAV 16kHz ضبط می‌شود و `POST {provider انتخابی}/audio/transcriptions` با کلید Keychain همان provider صدا زده می‌شود؛ در Settings → Voice یک provider سازگار OpenAI با قابلیت audio (مثل OpenAI با `whisper-1`) انتخاب کن، چون CommandCode endpoint رونویسی ندارد.
- اولین استفاده، اجازهٔ Microphone و Speech Recognition را از مک می‌گیرد. Settings → Permissions & Safety وضعیت زنده را نشان می‌دهد و System Settings مربوط را باز می‌کند.

### انتخاب ناحیه از صفحه
دکمهٔ crosshair ابزار `screencapture -i` را اجرا می‌کند تا روی صفحه درگ کنی؛ AlterC همان تصویر را با `ui-scan --image --no-detect` می‌خواند و متنش را به‌عنوان context به prompt بعدی وصل می‌کند. برای این کار Screen Recording برای خود AlterC لازم است.

### پنجرهٔ Settings
با gear باز می‌شود (تک‌نمونه). هفت بخش: General (System/Light/Dark، روشن‌شدن هنگام لاگین با LaunchAgent، توضیح composer)، Models & Providers، Voice، Permissions & Safety (توضیح حالت خودگردان)، Agents & MCP، History & Privacy، About. هیچ toggle بی‌عمل یا کنترل تکراری نیست.

### MCP
سرور `alterc-mcp` در `AlterC.app/Contents/MacOS/alterc-mcp` با stdin/stdout و JSON-RPC کار می‌کند و تا وقتی **Enable MCP server** در Settings روشن نشده درخواست‌ها را رد می‌کند. ابزارها همان sidecarها هستند: `scan_window`، `ax_windows`، `app_launch`، `click_text`، `type_text`، `press_key`، `wait_text`، `open_url`، `list_recipes`. Settings یک snippet آمادهٔ `mcpServers` برای copy دارد. هیچ port شبکه‌ای باز نمی‌شود.

## sidecarهای مک (local-eyes v1.2.0)

`ui-scan` پنجره را با Apple Vision و دیتکتور 5.2MB می‌خواند؛ `ui-act` کلیک/تایپ/کلید/انتظار/`clickText`/`waitText` را در یک فراخوانی اجرا می‌کند؛ `ui-ax` روی AX native و پنجره‌های off-screen کار می‌کند؛ `ui-app` launch/quit/activate/status را با انتظار واقعی انجام می‌دهد. قواعد routing در `SKILL.md` است. مسیر قدیمی `~/.local/share/local-eyes` و متغیرهای `LOCAL_EYES_*` برای upgrade حفظ شده‌اند.

## محدودیت‌ها

- v0.2 فقط macOS arm64 است، ad-hoc sign است و notarize نشده.
- داخل bundle باید Screen Recording و Accessibility را به خود AlterC بدهی تا `scan`، `click_text` و انتخاب ناحیه کار کنند.
- حالت autonomous واقعاً کلیک و تایپ می‌کند و تأیید مرحله‌ای نمی‌گیرد؛ مراقب صفحه باش و Stop را دم دست داشته باش.
- مدل planner باید tool calling داشته باشد؛ مدل فقط متنی می‌تواند جواب دهد ولی کنترل OS را نمی‌تواند اجرا کند.
- هیچ مدل صدا/TTS همراه اپ نیست؛ Apple Speech در این مک fa-IR ندارد و صدای فارسی به رونویسی ابری با یک provider OpenAI-compatible نیاز دارد. TTS و پک‌های محلی در رودمپ می‌مانند.
- TinyASR (GPL-3.0-or-later) نه bundle شده و نه link؛ تصمیم مربوط به گزینهٔ دانلود اختیاری در `docs/ROADMAP.md` باز است.

## لایسنس

کد و مستندات first-party تحت **AlterC Restricted Commercial License 1.0 (ACRCL-1.0، فایل `LICENSE`)** هستند؛ continuation تغییرنام‌یافتهٔ LERCL-1.0. این یک لایسنس source-available است نه OSI-approved: استفادهٔ غیرتجاری/تغییر/بازنشر با ذکر منبع آزاد است؛ استفادهٔ تجاری برای Morteza Bahmani (@mortezabahmani) رزرو شده. تصمیم نهایی لایسنس عمومی (مثلاً FSL-1.1-MIT یا MIT) هنوز باز است. Freya (MIT)، Skia (BSD-3-Clause) و دیتکتور Rocuronium (Apache-2.0) لایسنس خودشان را دارند؛ جزئیات در `THIRD_PARTY_NOTICES.md`.
