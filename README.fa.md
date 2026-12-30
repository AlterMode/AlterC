# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

[![CI](https://github.com/AlterMode/alterc/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AlterMode/alterc/actions/workflows/ci.yml)

**AlterC** اولین محصول [AlterMode](https://altermode.xyz) است: یک لایهٔ فرمان محلی‌محور برای macOS که با شورتکات کیبورد، صدا و برنامه‌ریزی زبان طبیعی کار می‌کند. شورتکات را بزن، تایپ کن یا حرف بزن؛ AlterC آن را به کارهای تأییدشده روی مک تو تبدیل می‌کند.

- **آخرین انتشار:** [AlterC v1.0.1](https://github.com/AlterMode/alterc/releases/tag/v1.0.1) (macOS Apple silicon، فرمت‌های `.dmg` و `.zip`)؛ اولین انتشار عمومی [v1.0.0](https://github.com/AlterMode/alterc/releases/tag/v1.0.0) بود.
- **لایسنس:** نرم‌افزار آزاد تحت [AGPL-3.0-or-later](LICENSE). ریپو عمومی است و کد و مستندات first-party با `AGPL-3.0-or-later` منتشر می‌شوند؛ جزئیات در [`NOTICE`](NOTICE)، [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) و [`docs/LICENSING.md`](docs/LICENSING.md).
- **منبع همین انتشار:** تگ [`v1.0.1`](https://github.com/AlterMode/alterc/tree/v1.0.1) و asset با نام `AlterC-1.0.1-source.tar.gz` (شامل اسکریپت‌های build، پچ‌های vendor و متن لایسنس‌ها).

سایت استودیو [altermode.xyz](https://altermode.xyz) است. کارهای Website، Docs & Wiki و طراحی سایت بیرون از این ریپو و جداگانه پیگیری می‌شوند.

## داخل این ریپو (نسخهٔ 1.0.1)

- **اپ دسکتاپ macOS** روی Freya 0.5.4 با هاست جوهری «دیال زنده» (dock → recorder → puck → peek/live/report)، رابط چهارزبانه EN/FA/AR/ZH با RTL کامل، Settings با توکن روشن/تیره، onboarding چهارقدمی، شورتکات سراسری، تشخیص صوت فقط با TinyASR، TTS اختیاری، Ollama اختیاری (خاموش پیش‌فرض)، حلقهٔ agent با streaming و BYOK، موتور قطعی Workflow/T0، Docs Pack با ۲۴۳ workflow و سرور MCP اختیاری.
- **`scripts/`** شامل sidecarهای macOS (`ui-scan`، `ui-act`، `ui-ax`، `ui-app`) با Apple Vision OCR و دیتکتور Core ML، `install.sh` و `voice_worker.py` که فقط برای TTS اختیاری آوا/tiny-ava مانده و همهٔ دانلودها/وابستگی‌های `uv` را pin می‌کند.
- **`crates/core`** شامل config و وضعیت onboarding، Workflow IR، runner قطعی، سیاست‌ها، receptor دستورهای یادگرفته، Docs Pack و manifest/resolver کاتالوگ TinyASR.
- **`crates/llm`** کلاینت‌های OpenAI-compatible و Anthropic با tool calling، streaming و مصرف توکن/TTFT.
- **`vendor/tinyasr`** نسخهٔ 0.1.0 با لایسنس Apache-2.0 در commit ثابت `c2e03f26`.
- **`docs/design/`** منبع حقیقت هویت، توکن‌ها، حالت‌ها و اسکرین‌شات‌ها.
- **`.github/workflows/`** CI روی macOS arm64 و workflow انتشار تگ‌به‌ریلیز با source archive، license bundle، SBOM و attestation.

## ساخت و انتشار

پیش‌نیازها: Apple silicon، Xcode Command Line Tools (`xcode-select --install`)، Rust، ImageMagick (`magick`) و sidecarها.

```bash
./scripts/install.sh
cargo test --workspace
cargo run -p alterc-desktop --bin alterc-desktop
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

`bundle_macos.sh` خروجی `dist/AlterC-<version>-macos-arm64.zip` و `.dmg` می‌سازد. خروجی CI **ad-hoc امضا شده و notarize نشده** است؛ Developer ID/notarization فعلاً موکول شده‌اند. در اجرای اول روی مک دیگر، Gatekeeper ممکن است جلوی برنامه را بگیرد: از System Settings → Privacy & Security گزینهٔ **Open Anyway** را بزن یا روی `AlterC.app` راست‌کلیک کن و **Open** را انتخاب کن. امضای رسمی بعداً با `ALTERC_SIGN_IDENTITY` و `ALTERC_NOTARY_PROFILE` بدون تغییر build فعال می‌شود. گواهی محلی `AlterC Local Signing` فقط برای همین مک است و در CI استفاده یا توزیع نمی‌شود.

CI در `.github/workflows/ci.yml` روی push به `main`، PRها و dispatch دستی اجرا می‌شود: بررسی نسخه/toolchain، `cargo test --workspace --locked`، `cargo fmt --check`، `cargo audit`، `cargo deny`، بازسازی license bundle، build ad-hoc، بررسی نبودن `.tzf.gz`/`.bin.gz`/`.onnx.gz` در `Contents/Resources` و smoke artifact. workflow انتشار روی تگ‌های `v*` (اولین بار `v1.0.0`) این assetها را منتشر می‌کند: ZIP، DMG، `SHA256SUMS-1.0.0.txt`، `AlterC-1.0.1-source.tar.gz`، license bundle شخص ثالث، SBOM و attestation (وقتی runner در دسترس باشد). همهٔ actionها به SHA پین شده‌اند و permissions حداقل است.

AlterC نرم‌افزار آزاد تحت `AGPL-3.0-or-later` است: هر بستهٔ باینری همراه با source archive از همان تگ (`AlterC-1.0.1-source.tar.gz`) و لینک درخت منبع منتشر می‌شود. اگر نسخهٔ تغییرداده‌شده‌ای توزیع می‌کنی، باید همان لایسنس و اعلان‌ها را نگه داری و منبعش را در دسترس بگذاری.

## اولین اجرا: onboarding چهارقدمی

در config تازه، AlterC یک پنجرهٔ چهارقدمی کوتاه با همان توکن‌های طراحی باز می‌کند (چهار زبان، RTL کامل، Reduce Motion، ناوبری کیبورد). در حالت bench/test (`ALTERC_DATA_DIR` یا `--bench*`) اجرا نمی‌شود و بعد از اتمام دوباره باز نمی‌شود. از Settings → General → **Run welcome again** می‌توانی دوباره اجرایش کنی. انتخاب‌ها و نسخهٔ تکمیل‌شده atomic ذخیره می‌شوند و بستن وسط کار از همان مرحله ادامه پیدا می‌کند.

1. **Welcome** — معرفی کوتاه محصول و چهار قابلیت: صدای روی دستگاه با TinyASR، Recipes/Workflow، اکشن‌های OCR/AX و BYOK/MCP اختیاری.
2. **Voice** — زبان‌هایی که حرف می‌زنی را انتخاب کن (پیش‌فرض زبان رابط + انگلیسی). چیپ‌ها نام بومی زبان، حجم هر گزینه و مجموع زندهٔ کیت + بسته‌ها را نشان می‌دهند؛ بستهٔ مشترک مثل `en-fa` وقتی زبان‌های انتخابی را پوشش بدهد پیشنهاد می‌شود. کیت (`tinylid`، `silero_vad`، `tinypar`) و بسته‌ها فقط با زدن **Download** دانلود می‌شوند: نوار پیشرفت ۴px با بایت/درصد واقعی (indeterminate فقط تا رسیدن content-length)، بررسی SHA-256، نصب atomic، Retry در خطا و پاک‌شدن فایل‌های `.part` با Cancel/بستن. **Skip for now** هم هست؛ بعداً کلیک میکروفون پیام و دکمهٔ نصب از Settings → Voice را نشان می‌دهد.
3. **Shortcut** — شورتکات سراسری برای باز کردن AlterC را ضبط کن. دو پیشنهاد ⌥C و ⌃⌥C هستند و ⌃⌥C به‌خاطرrisk کمتر برچسب می‌گیرد چون ⌥C در بعضی layoutها کاراکتر `ç`/dead key می‌سازد. ترکیب‌های رزرو macOS (⌘Space، ⌃Space، ⌥⌘Space، ⌘Tab) رد یا هشدار داده می‌شوند. کلید به‌صورت keycode + modifiers ذخیره می‌شود نه کاراکتر، پس با کیبورد فارسی/عربی هم کار می‌کند. بعداً در Settings → General قابل ویرایش/پاک‌کردن است.
4. **Done** — خلاصهٔ انتخاب‌ها، دکمهٔ **Open AlterC** که نسخهٔ onboarding را ذخیره می‌کند، پنجره را می‌بندد، هاست را نشان می‌دهد و پیام `Welcome to AlterC — press ⌃⌥C or type a command.` را نمایش می‌دهد.

## استفاده

- **هاست و شورتکات:** dock در مرکز بالا با عرض ۴۲۰px (هنگام تایپ ۵۶۰px) و ارتفاع ۵۶px؛ منوی نشان شامل **Capture text from screen…** با آیکون برش (اجرای `screencapture -i`، OCR با `ui-scan --image` و چسباندن تا ۳۶ خط به‌عنوان context chip) و **Settings** است. منو پس‌زمینهٔ surface-2، border یک‌px، ردیف‌های ۳۶px، جداکنندهٔ نازک و ناوبری Up/Down/Enter/Esc دارد. شورتکات سراسری هاست را summon/focus می‌کند و `InputEnvelope` با `source=hotkey` می‌فرستد.
- **دیکته:** میکروفون یک WAV 16kHz mono با `--levels` ضبط می‌کند؛ worker Rust ابتدا Silero VAD، سپس `tinylid` روی زبان‌های نصب‌شده، بعد تشخیص TinyASR را اجرا می‌کند. متن به composer می‌آید و auto-send نمی‌شود. اگر کیت یا بستهٔ زبان شناسایی‌شده نصب نباشد، پیام روشن + دکمهٔ نصب از Settings → Voice نشان داده می‌شود؛ هیچ دانلود خودکار یا Keychain error خامی نیست.
- **کارها و گزارش:** کارت گزارش زبان و جهت غالب خود گزارش را می‌گیرد (فارسی → RTL با X سمت چپ؛ انگلیسی → LTR با X سمت راست) در حالی که dock/menu/Settings و تصاویر جهت‌دار از `ui_dir` پیروی می‌کنند. نشان، سوزن، کمان و تیک‌ها هیچ‌وقت آینه نمی‌شوند. URL/مسیر/کلید ماسک‌شده/JSON/لاگ همیشه LTR و isolate هستند. هدر فقط یک X محلی ۳۲×۳۲ دارد؛ Esc هم می‌بندد؛ در حالت pending confirmation فوتر فقط **Confirm & run / Cancel** است.
- **Read final report aloud:** در Settings → Voice → Speech output، پیش‌فرض خاموش. وقتی روشن و مدل آوا/tiny-ava نصب باشد، فقط گزارش نهایی موفق (`Finished`) با `afplay`/worker محلی خوانده می‌شود؛ Stop/Failed صدایی ندارند.
- **T0 اول:** workflowهای محلی و دستورهای `open appearance settings`، `dark mode`، `light mode`، `open privacy settings`، deep link پنل‌ها و باز/فوکوس اپ‌ها قبل از هر provider یا Keychain اجرا می‌شوند و verify واقعی دارند؛ verify ناموفق هرگز موفقیت نشان نمی‌دهد. متن‌های دیگر به planner سازگار OpenAI/Anthropic با کلید Keychain (یا Ollama در صورت فعال‌سازی) می‌روند.

## Settings

از منوی نشان باز می‌شود (تک‌نمونه؛ ابتدا ساخته/نمایش داده می‌شود و بعد dock مخفی می‌شود؛ در خطا فلگ آزاد می‌شود و اگر باز باشد focus می‌گیرد). پنجره ۸۸۰×۶۲۰ (حداقل ۷۶۰×۵۴۰)، sidebar ۲۱۶px، ستون محتوا حداکثر ۶۴۰px با padding ۳۲px. هشت بخش به این ترتیب:

`01 General` · `02 Models` · `03 Voice` · `04 Recipes` · `05 Permissions` · `06 Agents & MCP` · `07 History & logs` · `08 About`

جداکننده‌ها بعد از 01، 04 و 06 هستند. در متن‌ها و خطاها از نام واقعی بخش‌ها استفاده می‌شود (**Models/مدل‌ها** برای providerها، **Recipes/دستورها** برای workflowها). About همیشه آخر است و فقط به مقصدهای واقعی لینک می‌دهد: Website، Release، Changelog، Licenses، Third-party notices و Source.

- **Models:** Ollama پیش‌فرض خاموش و بدون probe است؛ providerهای ابری کلید را فقط در Keychain نگه می‌دارند. Add key پنجرهٔ جدا ۵۶۰×۵۶۰ است.
- **Voice:** کیت TinyASR و جدول زبان‌ها/بسته‌ها با Install/Update/Remove و **Install missing language**؛ تشخیص زبان خودکار روی بسته‌های نصب‌شده؛ بخش جدا **Speech output** با سوییچ **Read final report aloud** (خاموش پیش‌فرض)، انتخاب voice/model و Install/Remove؛ دکمهٔ اختیاری **Remove legacy speech models** فقط با کلیک کاربر پوشه‌های مدل‌های قدیمی را پاک می‌کند. مدل‌های Whisper/Shenava/Nemotron و Apple/Cloud از کد، UI و config حذف شده‌اند.
- **Recipes:** فهرست Workflow IR (داخلی/کاربر/یادگرفته/Docs Pack)، اعتبارسنجی با Test، تأیید دستورهای یادگرفته، حذف فایل‌های کاربر و export/import JSON محلی redacted؛ router اختیاری Blink فقط با Install.
- **Permissions:** وضعیت با dot + کلمه + دکمه‌های Grant/Relaunch و refresh هنگام فعال‌شدن اپ.
- **Agents & MCP:** خاموش پیش‌فرض، snippet قابل کپی `mcpServers`، فقط stdio.
- **History & logs:** `Save local history` و `Show request logs` (خاموش پیش‌فرض)؛ تاریخ/شمارش‌ها با فرمت locale و ICU plural و readoutهای تایمر/گام لاتین و tabular؛ حالت‌های خالی اقدام‌محور.
- **About:** نسخه 1.0.1، AGPL-3.0-or-later، بدون برچسب preview، لینک‌های بالا.

## دسترس‌پذیری و زبان‌ها

EN/FA/AR/ZH، RTL/LTR، روشن/تیره/سیستم، Reduce Motion، ناوبری کیبورد، aria-label محلی برای دکمه‌های آیکونی، hit area حداقل ۳۲px (Stop در peek طبق spec ۲۴px)، حالت‌های غیررنگی و مقیاس ۱۰۰/۱۲۵/۱۵۰/۲۰۰٪ در ماتریس QA مستندات `docs/design/STATES.md` پوشش داده شده‌اند. کاتالوگ رشته‌ها و واژه‌نامهٔ ثابت در `apps/alterc-desktop/src/catalog.rs` واژه‌های Models، Recipes، Agent، Planner و Provider را در چهار زبان یکسان نگه می‌دارد و تست کلید جاافتاده را می‌گیرد.

## حریم خصوصی و محدودیت‌ها

- local-first؛ بدون telemetry، بدون upload و بدون endpoint آپدیت خودکار. T0 بدون provider/Keychain/network کار می‌کند.
- کلیدهای API فقط در macOS Keychain ذخیره می‌شوند؛ config فقط title، URL، model و چهار کاراکتر hint را نگه می‌دارد.
- هیچ وزن مدلی در ریپو یا `.app` نیست. Rocuronium (۵.۲MB) تنها وزن همراه sidecarهاست؛ TinyASR، tiny-ava، router اختیاری و voiceهای آینده فقط بعد از Install صریح با revision و checksum ثابت دانلود می‌شوند.
- v1.0.1 فقط macOS arm64 است. خروجی CI و انتشار عمومی ad-hoc و notarize نشده است؛ در اجرای اول Gatekeeper را با Open Anyway / راست‌کلیک Open رد کن.
- وظایف autonomous واقعاً کلیک و تایپ می‌کنند؛ Stop را دم دست داشته باش. Screen Recording و Accessibility باید به AlterC داده شوند و بعضی workflowها به Automation هم نیاز دارند.

## لایسنس

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. تحت **AGPL-3.0-or-later** منتشر می‌شود. در نسخهٔ 1.0.0 dual license، نسخهٔ open-core یا محدودیت تجاری وجود ندارد. متریال‌های شخص ثالث لایسنس permissive خودشان را دارند؛ `THIRD_PARTY_NOTICES.md` و `docs/LICENSING.md` را ببین. مشارکت‌ها با inbound = outbound و لایسنس `AGPL-3.0-or-later` همراه با DCO sign-off پذیرفته می‌شوند (`CONTRIBUTING.md`). گزارش امنیتی: `SECURITY.md`.
