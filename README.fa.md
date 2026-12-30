# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** اولین محصول [AlterMode](https://altermode.xyz) است: یک لایهٔ فرمان local-first برای دسکتاپ که با کیبورد، صدا و planner متنی کار می‌کند و در صورت نیاز از طریق MCP به agent harnessها هم سرویس می‌دهد. سایت استودیو [altermode.xyz](https://altermode.xyz) است و سورسش در ریپوی خصوصی [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) نگه‌داری می‌شود.

AlterC در private preview است. مک اول است؛ ویندوز و لینوکس بعد از آن می‌آیند.

## الان توی ریپو چی هست (نسخهٔ 0.2.8)

| بخش | وضعیت |
|---|---|
| `apps/alterc-desktop` | اپ مک روی Freya 0.5.4: یک میزبان جوهری (dock ← ضبط ← puck پرنده ← peek / live panel / report)، صفحه‌گردان با ۱۸ tick، رابط EN/FA/AR/ZH، Settings با توکن‌های روشن/تیره، Ollama اختیاری و پیش‌فرض خاموش، مدل‌های صوتی، حلقهٔ streaming agent و سوییچ MCP |
| `apps/alterc-desktop/swift/alterc_system.swift` | هلپر Swift برای وضعیت دسترسی‌ها، Apple Speech، ضبط WAV و متر `--levels` روی stderr |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | سرور stdio MCP؛ تا وقتی در Settings روشن نشود درخواست‌ها را رد می‌کند |
| `crates/core` | config، modeها، پارس دستور، recipe، تشخیص جهت متن و helperها؛ ۱۶ تست |
| `crates/llm` | کلاینت streaming و معمولی OpenAI-compatible Chat Completions و Anthropic Messages، tool calling، رونویسی ابری و لیست مدل‌های Ollama؛ ۹ تست |
| `scripts/` — `ui-scan`، `ui-act`، `ui-ax`، `ui-app` | ابزارهای مک v1.2.0: Apple Vision OCR، دیتکتور 5.2MB Core ML، ورودی اسکریپتی، AX و launch/quit |
| `apps/alterc-desktop/assets/fonts`، `vendor/freya-*` | فونت‌های Vazirmatn و Instrument Sans (SIL OFL 1.1)؛ نسخهٔ patched Freya برای جهت bidi راست‌به‌چپ، شورتکات‌های Cmd/Ctrl مستقل از کیبورد و اصلاح ویرایش متن |
| `scripts/voice_worker.py` | ورکر داخلی کاتالوگ مدل‌های صوتی (Shenava Koochik، Whisper Large v3 Turbo، Whisper Small، Nemotron Farsi، آوا/tiny-ava)؛ دانلود فقط از تنظیمات → صدا و بدون وزن داخل بسته |
| `docs/CHECKLIST-v0.2.md`، `docs/ROADMAP.md`، `docs/MODELS.md`، `docs/LICENSING.md`، `docs/design/` | چک‌لیست، رودمپ، یادداشت مدل‌ها و لایسنس، brief هویت صفحه‌گردان (`IDENTITY`، `TOKENS`، `STATES`) و تصاویر وضعیت‌ها در `docs/design/screenshots/` |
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

اسکریپت bundle باینری‌های `alterc-desktop` و `alterc-mcp` را می‌سازد، `alterc-system` را با `swiftc` کامپایل می‌کند، چهار sidecar و دیتکتور را داخل بسته می‌گذارد، آیکون را از SVG می‌سازد، `Info.plist` را می‌نویسد و سپس zip و DMG را در `dist/` می‌سازد. اگر `ALTERC_SIGN_IDENTITY` یا یک identity از نوع Developer ID/Apple Development روی مک باشد با آن امضا می‌کند؛ در نبودش ad-hoc sign می‌کند و در این حالت TCC بعد از هر rebuild ریست می‌شود. با ست‌کردن `ALTERC_NOTARY_PROFILE` (پروفایل `xcrun notarytool store-credentials`) اپ را notarize و staple هم می‌کند. برای مک بدون identity اپل، `apps/alterc-desktop/scripts/local_signing.sh` یک گواهی self-signed با نام `AlterC Local Signing` در login keychain می‌سازد و `bundle_macos.sh` با آن امضا می‌کند (`--timestamp=none`، بدون notarization) تا requirement بین rebuildها ثابت بماند. این گواهی فقط روی همان مک معتبر است؛ توزیع عمومی هنوز Developer ID و notarization می‌خواهد. راهنما: `docs/RELEASING.md`.
با `apps/alterc-desktop/scripts/release_github.sh` فایل‌های DMG و ZIP در بخش Releases گیت‌هاب منتشر می‌شوند.

روی M1 با رم 8GB و کش گرم: کامپایل release حدود ۱ دقیقه، `.app` حدود ۳۵MB و zip حدود ۱۷MB (`dist/AlterC-0.2.7-macos-arm64.zip`). فونت‌ها قبل از فشرده‌سازی حدود 0.8MB اضافه می‌کنند.

## استفاده از نسخهٔ 0.2.8

### میزبان
- میزبان شناور همیشه جوهری است (`#0C1415`)، در تم روشن و تیره. اول یک dock ۴۲۰×۵۶ است، افقی وسط مانیتورِ زیر نشانگر ماوس و ۱۲px زیر work area. نشان، دستهٔ drag است؛ کلیک روی آن منوی کوچک **Pick Region** و **Settings** را باز می‌کند.
- dock سه عنصر ثابت دارد: نشان، composer و دکمهٔ دایره‌ای ۳۶px (خالی: میکروفون، دارای متن: ارسال، در حال ضبط: لغو). اولین کاراکتر، dock را یک‌بار در ۱۸۰ms از ۴۲۰ به ۵۶۰px باز می‌کند. composer تا هفت خط دیده‌شده رشد می‌کند و بعد از آن با fade ۱۲px در لبه‌ها و بدون scrollbar اسکرول داخلی دارد.
- پیام placeholder خالی هر ۴۲۰۰ms بدون انیمیشن عوض می‌شود (فقط وقتی dock فوکوس دارد و idle است): در System بین فارسی، انگلیسی، عربی و چینی؛ در زبان ثابت فقط همان زبان. Enter می‌فرستد و Shift+Enter خط جدید می‌زند؛ کلیدهای IME هنگام composition به خود input method می‌مانند.
- فونت‌ها: Vazirmatn برای فارسی/عربی، Instrument Sans برای لاتین و فونت سیستم برای CJK. جهت متن از اولین کاراکتر قوی متن تایپ‌شده یا هر پاراگراف گزارش می‌آید؛ جهت چیدمان از زبان رابط می‌آید و ترتیب dock و ردیف‌های Settings را آینه می‌کند. خود صفحه‌گردان هیچ‌وقت آینه نمی‌شود.
- **ضبط:** کلیک روی میکروفون dock را به recorder تبدیل می‌کند. نشان ۲۸px با needle واقعی ورودی حرکت می‌کند (`90 + (level × 2 − 1) × 50`)؛ پنج bar دوپیکسلی از نمونه‌های smoothed ۶۰ms استفاده می‌کنند و تایمر جدولی `m:ss` نشان می‌دهد. هلپر Swift با `--levels` هر ۳۳ms خط `LV <0..1>` روی stderr می‌نویسد. اگر سطحی نرسد، barها روی ۴px و needle روی ۹۰° ثابت می‌مانند. دکمهٔ مربع یا Esc لغو می‌کند؛ pause یا سکوت ضبط را تمام می‌کند و **Transcribing…** با orbit ۱٫۴ ثانیه نمایش داده می‌شود. متن فقط در composer می‌نشیند و خودکار ارسال نمی‌شود. جزئیات levels و fallback در `docs/design/STATES.md` است.
- **تسک‌ها:** ارسال به پلنر، dock را در ۱۸۰ms به نشان جمع می‌کند و نشان را با spring ۳۲۰ms به `mini.position` ذخیره‌شده یا گوشهٔ انتخابی به‌صورت puck ۴۸px می‌فرستد. puck صفحه‌گردان ۱۸ مرحله‌ای دارد: تا اولین `Step` tickها خالی‌اند و needle می‌چرخد؛ بعد `k` tick سیگنال می‌گیرند و needle روی tick `k` می‌نشیند. puck را بکش تا جابه‌جا شود؛ موقعیت ذخیره و داخل work area clamp می‌شود.
- **Peek، live panel و report:** هاور ۱۲۰ms یا نگه‌داشتن ۲۵۰ms، peek ۲۸۰px را با آخرین `Progress` و لایه‌های meta (`m:ss` و بعد `Step k of 18 · m:ss` اگر گام واقعی وجود دارد) باز می‌کند. کلیک روی puck یا متن peek در حین کار live panel ۴۲۰px را باز می‌کند؛ بستنش به puck برمی‌گردد و کار ادامه دارد، Stop کار را لغو می‌کند. موفقیت حلقه را پر می‌کند، needle را با overshoot ۷٪ روی ۴۵° می‌نشاند و report را بعد از ۱۶۰ms خودکار و بدون گرفتن focus باز می‌کند. Stopped و Failed حالت حلقه/needle و متن گزارش خودشان را دارند. گزارش فقط پاسخ نهایی را نشان می‌دهد. بستن گزارش به final puck برمی‌گردد؛ کلیک روی puck همان گزارش را باز می‌کند و هاور Done/Stopped/error را نشان می‌دهد. double-click روی final puck وقتی report باز است، یا Esc روی final puck، به dock برمی‌گردد.
- گردش‌کارهای محلی حتی وقتی کلید ابری تنظیم شده قبل از provider اجرا می‌شوند: `open appearance settings`، `dark mode`، `light mode`، deep linkهای پنل‌ها و `open <app نصب‌شده>` با Runner قطعی و verifier واقعی (running/frontmost بودن اپ، خواندن appearance) بدون collapse/flight و بدون خواندن Keychain اجرا و گزارش تأییدشده را بالای dock باز می‌کنند. اگر verify شکست بخورد متن خطای واقعی نمایش داده می‌شود، نه قالب موفقیت. متن‌های دیگر همچنان به planner می‌روند؛ فازهای باقی‌مانده در `docs/ROADMAP.md` است.
- اگر درخواست خطا بخورد، گزارش متن واقعی خطا و راهنمای رفع مشکل را نشان می‌دهد. متن‌های میانی، گام‌های پلنر و خروجی ابزار فقط در Settings → History & logs پشت **Show request logs** (پیش‌فرض خاموش) هستند.

### Workflow runtime، Docs Pack و دستورهای یادگرفته (v0.2.8)
`crates/core` دارای Workflow IR، runner قطعی، registry فایلی و predicateهای واقعی است؛ T0 قبل از هر provider/Keychain اجرا می‌شود و موفقیت فقط بعد از verify واقعی گزارش می‌شود. بخش 08 Recipes دستورها را فهرست، اعتبارسنجی و ویرایش می‌کند و export/import محلی JSON دارد. Docs Pack شامل ۲۴۳ workflow است (۱۲۰ بررسی read-only محیط + ۱۲۳ تسک UI-action) و bench روی release bundle ۲۵۳/۲۵۳ را verified کرد (`bench/docs-pack-bench.md`). trace موفق T2 می‌تواند به دستور یادگرفتهٔ pending و redacted تبدیل شود؛ dock برای دستور نیازمند تأیید Confirm & run / Cancel نشان می‌دهد. اندازه‌گیری‌ها در `bench/t2-bench.md`، `bench/preopen-bench.md` و `bench/learn-replay-bench.md` ثبت شده‌اند.

### دستورهای محلی (بدون مدل)
`help`، `about`، `scan <app>` (پیش‌فرض Finder)، `open <url>`، `recipe list`، `recipe <name>` و `mode <keys|voice|recipe|agents>` محلی اجرا می‌شوند. اگر planner فعال کلید ذخیره‌شده داشته باشد، هر prompt (حتی جمله‌هایی که با `open` یا `scan` شروع می‌شوند) به مدل می‌رود و پارس محلی فقط fallback بدون کلید است.

### مدل‌ها: Ollama و ارائه‌دهنده‌های ابری
Settings → Models اول ردیف **Ollama (local)** را دارد که **پیش‌فرض خاموش است**: تا وقتی خاموش باشد AlterC هیچ سرور محلی را probe نمی‌کند و آدرس/پورت Ollama را نشان نمی‌دهد. با زدن Enable، آدرس سرور (پیش‌فرض `http://127.0.0.1:11434/v1` و قابل ویرایش) و مدل‌های نصب‌شده از `/api/tags` نمایش داده می‌شوند و با Use انتخاب می‌شوند — بدون کلید API. خاموش‌کردن دوباره، اگر Ollama پلنر فعال بوده باشد انتخابش را هم برمی‌دارد.

بعد ارائه‌دهنده‌های ابری با دکمهٔ **Add** می‌آیند: پنجرهٔ کوچک (عنوان، کلید API، Base URL، مدل)؛ Save کلید را در Keychain و بقیه را در config می‌نویسد. زیر هر ارائه‌دهنده کلیدها با hint، مدل، URL و **Use / Test / Remove** فهرست می‌شوند؛ اولین کلید وقتی planner فعالی نیست خودکار فعال می‌شود.

پیش‌فرض‌ها: OpenAI، OpenRouter، OpenCode، CommandCode (با هدر `CommandCode-Session-Id`)، Anthropic (Messages)، Custom و Ollama (local). کلیدها در macOS Keychain با account `provider::key-id` ذخیره می‌شوند؛ حساب قدیمی `provider` شناسایی و مهاجرت می‌شود. config فقط عنوان، URL، مدل و چهار کاراکتر آخر را دارد.

متن آزاد یک حلقهٔ **autonomous** (حداکثر ۱۸ مرحله) با پاسخ streaming شروع می‌کند: مدل بدون تأیید مرحله‌به‌مرحله ابزارها را صدا می‌زند تا کار تمام شود، کاربر Stop بزند، یا سقف مراحل پر شود. ابزارها: `scan_window`، `ax_windows`، `app_launch`، `click_text`، `type_text`، `press_key`، `wait_text`، `open_url`، `open_settings`، `set_appearance`، `list_recipes`. گزارش فقط پاسخ نهایی است؛ در خطا، متن خطای واقعی با راهنمای رفع مشکل نشان داده می‌شود. خطاهای موقت شبکه/429/5xx سه بار با backoff تکرار می‌شوند؛ و اگر provider از streaming پشتیبانی نکند fallback به JSON عادی انجام می‌شود. قبل از اولین ابزار UI، دسترسی‌ها چک و در صورت نبودن با راهنمای دقیق Grant سریع fail می‌شود؛ window id از scan برای کلیک/تایپ/کلیدها دوباره استفاده می‌شود، scan تکراری تا اولین تغییر UI کش می‌شود و ابزارهای read-only یک نوبت به‌صورت موازی اجرا می‌شوند.

### صدا
- Settings → Voice به‌جای پورت و آدرس، **لیست مدل‌های گفتار به متن** را نشان می‌دهد: Automatic، Apple Speech، Cloud transcription و مدل‌های محلی قابل‌دانلود با Install / Use / Remove.
- مدل‌های قابل‌دانلود گفتار به متن: **Whisper Large v3 Turbo** (حدود ۴۶۴MB، MIT، MLX 4-bit، چندزبانه برای فارسی، عربی، چینی، انگلیسی و حدود ۹۹ زبان؛ با صدای فارسی و انگلیسی تست شد)، **Shenava Koochik v1.0** (حدود ۴۶۰MB، Apache-2.0، فارسی، sherpa-onnx CTC)، **Whisper Small** (حدود ۴۸۱MB، MIT، MLX؛ allow-list نصبش اصلاح شد تا `weights.npz` هم دانلود شود) و **Nemotron Farsi** (حدود ۲.۵GB، مهدی اللهیاری؛ ریپوی Apache-2.0 با شرایط مدل پایهٔ NVIDIA). برای خروجی صدا، **آوا / tiny-ava v2** (حدود ۴۹MB، مهدی اللهیاری؛ کد Apache-2.0 و وزن‌ها CC BY 4.0، سه صدا) در لیست جداگانهٔ SPEECH OUTPUT است؛ با Use/ON گزارش‌های تمام‌شده محلی خوانده می‌شوند (پریسا برای فارسی، مایا برای انگلیسی). نصب با `uv` (https://docs.astral.sh/uv) رانتایم و وزن‌ها را در `~/Library/Application Support/AlterC/models/<id>` می‌گذارد؛ Remove همان پوشه را پاک می‌کند. تا Install نزنی چیزی دانلود نمی‌شود. نصب مدل دیگر انتخاب فعلی را خودکار عوض نمی‌کند؛ ردیف نصب‌شده دکمهٔ **Use** نشان می‌دهد.
- زبان گفتار: Auto، فارسی، English، العربية، 中文. **Automatic** اول بهترین مدل محلی نصب‌شده را انتخاب می‌کند (Whisper Large v3 Turbo برای چندزبانه/خودکار، Shenava برای رابط فارسی، Whisper Small به‌عنوان جایگزین چندزبانه) و Apple Speech را فقط وقتی هیچ مدل محلی مناسبی نباشد به کار می‌برد. در نسخه‌های قبل، حالت auto با وجود Shenava نصب‌شده هم صوت را به تشخیص‌گر انگلیسی Apple می‌فرستاد و فارسی ضعیف می‌شد.
- با کلیک روی میکروفون صحبت کن و pause بزن؛ متن داخل composer می‌آید و **خودکار ارسال نمی‌شود**. کلیک دوم ضبط را لغو می‌کند. Cloud از کلید ارائه‌دهندهٔ سازگار OpenAI در Models استفاده می‌کند (پیش‌فرض `whisper-1`) و هرگز صدا را بی‌صدا به planner نمی‌فرستد.
- رونویسی بدون سرور یا پورت محلی انجام می‌شود: AlterC یک WAV 16kHz می‌نویسد، `voice_worker.py` داخلی را با `uv run` برای مدل انتخابی اجرا می‌کند و JSON خروجی را می‌خواند. اولین استفاده اجازهٔ Microphone و Speech Recognition را از مک می‌گیرد؛ Settings → Permissions & Safety وضعیت زنده را نشان می‌دهد و پنجرهٔ درست System Settings را باز می‌کند.

### انتخاب ناحیه از صفحه
**Pick Region** در منوی نشان ابزار `screencapture -i` را اجرا می‌کند تا روی صفحه درگ کنی؛ AlterC همان تصویر را با `ui-scan --image --no-detect` می‌خواند و متنش را به‌عنوان context به prompt بعدی وصل می‌کند. برای این کار Screen Recording برای خود AlterC لازم است.

### پنجرهٔ Settings
از منوی نشان باز می‌شود (تک‌نمونه؛ تا وقتی Settings باز است میزبان hide می‌شود و با بستنش برمی‌گردد). پنجره ۸۸۰×۶۲۰ است (حداقل ۷۶۰×۵۴۰): sidebar ۲۱۶px با شماره‌های ۰۱–۰۸ و جداکننده بعد از ۰۱، ۰۳ و ۰۵، و ستون محتوا با سقف ۶۴۰px و padding ۳۲px. هشت بخش: General، Models، Voice، Permissions، Agents & MCP، History & logs، About، Recipes. بخش **Recipes (08)** دستورهای Workflow IR را از رجیستری داخلی و `Application Support/AlterC/recipes` فهرست می‌کند، با Test اعتبارسنجی می‌کند، دستورهای یادگرفته را تأیید و فایل‌های کاربر را حذف می‌کند؛ چیزی آپلود نمی‌شود. Settings از `config.theme` با توکن‌های روشن/تیره، کنترل‌های ۳۲px و ردیف‌های تخت بدون کارت، سایه یا gradient پیروی می‌کند؛ بقیهٔ میزبان همیشه جوهری است. عوض‌کردن بخش، اسکرول را به بالا برمی‌گرداند. تغییر گوشهٔ mini، موقعیت ذخیره‌شدهٔ puck را پاک می‌کند. بخش **تاریخچه و لاگ‌ها** درخواست‌ها، پاسخ نهایی، متن PLAN، زمان هر مرحلهٔ پلنر و هر ابزار را محلی ذخیره می‌کند؛ گزینهٔ **نمایش لاگ درخواست‌ها** پیش‌فرض خاموش است. در Permissions دکمه‌های **Grant Screen Recording** و **Grant Accessibility** مستقیم از پردازش AlterC.app درخواست macOS را صدا می‌زنند و پنجرهٔ درست System Settings را باز می‌کنند؛ وضعیت با فعال‌شدن AlterC خودکار refresh می‌شود و Screen Recording بعد از **Relaunch AlterC** اعمال می‌شود.

### MCP
سرور `alterc-mcp` در `AlterC.app/Contents/MacOS/alterc-mcp` با stdin/stdout و JSON-RPC کار می‌کند و تا وقتی **Enable MCP server** در Settings روشن نشده درخواست‌ها را رد می‌کند. ابزارها همان sidecarها هستند: `scan_window`، `ax_windows`، `app_launch`، `click_text`، `type_text`، `press_key`، `wait_text`، `open_url`، `list_recipes`. Settings یک snippet آمادهٔ `mcpServers` برای copy دارد. هیچ port شبکه‌ای باز نمی‌شود.

## sidecarهای مک (local-eyes v1.2.0)

`ui-scan` پنجره را با Apple Vision و دیتکتور 5.2MB می‌خواند؛ `ui-act` کلیک/تایپ/کلید/انتظار/`clickText`/`waitText` را در یک فراخوانی اجرا می‌کند؛ `ui-ax` روی AX native و پنجره‌های off-screen کار می‌کند؛ `ui-app` launch/quit/activate/status را با انتظار واقعی انجام می‌دهد. قواعد routing در `SKILL.md` است. مسیر قدیمی `~/.local/share/local-eyes` و متغیرهای `LOCAL_EYES_*` برای upgrade حفظ شده‌اند.

## محدودیت‌ها

- v0.2.8 فقط macOS arm64 است؛ با گواهی محلی رایگان `AlterC Local Signing` امضا شده (روی این مک trusted است و دسترسی Keychain بین دو rebuild پایدار ماند) و Developer ID/notarization آن طبق تصمیم صریح کاربر در ۲۰۲۶-۱۲-۳۰ موکول شده، بنابراین اجرای اول روی مک دیگر ممکن است Right-click Open یا اجازه در Privacy & Security لازم داشته باشد. امضای رسمی اپل همچنان با `ALTERC_SIGN_IDENTITY`/`ALTERC_NOTARY_PROFILE` ممکن است. مدل‌های صوتی محلی به `uv` نیاز دارند و وزن‌ها هرگز همراه بسته نیستند.
- داخل bundle باید Screen Recording و Accessibility را به خود AlterC بدهی تا `scan`، `click_text` و انتخاب ناحیه کار کنند.
- حالت autonomous واقعاً کلیک و تایپ می‌کند و تأیید مرحله‌ای نمی‌گیرد؛ مراقب صفحه باش و Stop را دم دست داشته باش.
- مدل planner باید tool calling داشته باشد؛ مدل فقط متنی می‌تواند جواب دهد ولی کنترل OS را نمی‌تواند اجرا کند.
- هیچ وزن مدلی همراه اپ نیست؛ Apple Speech در این مک fa-IR ندارد، بنابراین برای فارسی یک مدل محلی از Settings → Voice نصب کن: **Whisper Large v3 Turbo** (MIT، چندزبانه، حدود ۴۶۴MB) یا **Shenava Koochik** (Apache-2.0) یا **Nemotron Farsi**، یا رونویسی ابری را با کلید سازگار OpenAI انتخاب کن. آوا/tiny-ava هم برای خواندن گزارش‌ها در دسترس است. Qwen3-ASR 0.6B (Apache-2.0) به‌عنوان جایگزین قوی چندزبانه در `docs/MODELS.md` آمده ولی هنوز به کاتالوگ وصل نشده.
- TinyASR (GPL-3.0-or-later) نه bundle شده و نه link؛ تصمیم مربوط به گزینهٔ دانلود اختیاری در `docs/ROADMAP.md` باز است.

## لایسنس

کد و مستندات first-party تحت **AlterC Restricted Commercial License 1.0 (ACRCL-1.0، فایل `LICENSE`)** هستند؛ continuation تغییرنام‌یافتهٔ LERCL-1.0. این یک لایسنس source-available است نه OSI-approved: استفادهٔ غیرتجاری/تغییر/بازنشر با ذکر منبع آزاد است؛ استفادهٔ تجاری برای Morteza Bahmani (@mortezabahmani) رزرو شده. تصمیم نهایی لایسنس عمومی (مثلاً FSL-1.1-MIT یا MIT) هنوز باز است. Freya (MIT)، Skia (BSD-3-Clause) و دیتکتور Rocuronium (Apache-2.0) لایسنس خودشان را دارند؛ جزئیات در `THIRD_PARTY_NOTICES.md`.
