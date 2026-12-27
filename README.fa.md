# local-eyes

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

ابزار محلی خواندن متن، پیدا کردن کنترل‌ها و دسترسی‌پذیری بومی برای ایجنت‌های GUI روی macOS. `ui-scan` با Apple Vision OCR و یک دتکتور Core ML حدوداً ۵.۲ مگابایتی، پنجره را می‌خواند و یک لیست فشرده از المان‌ها با مرکز، باکس و متن می‌دهد. `ui-act` یک لیست JSON از کلیک، تایپ، کلید، wait و اسکن‌های داخلی (`clickText`, `waitText`, `waitTitle`) را روی همان پنجره اجرا می‌کند. `ui-ax` روی دسترسی‌پذیری بومی کار می‌کند (حتی برای پنجره‌های off-screen اپ‌های menu-bar) و `ui-app` باز و بسته کردن و فعال‌سازی اپ را با انتظار واقعی برای آماده‌شدن انجام می‌دهد. فلوی روتین در یک فراخوانی شل تمام می‌شود؛ بدون فرستادن اسکرین‌شات به مدل یا اجرای سرویس دائمی.

روی Apple M1 با ۸ گیگابایت رم و macOS 27.3 ساخته و تست شده. فقط روی macOS با پردازندهٔ Apple silicon اجرا می‌شود.

## نصب

پیش‌نیازها: Xcode Command Line Tools (`xcode-select --install`)، `curl`، و اجازهٔ Screen Recording برای ترمینال یا ایجنت. برای `ui-act` اجازهٔ Accessibility هم لازم است.

```bash
git clone https://github.com/mortezabahmani/local-eyes.git
cd local-eyes
./scripts/install.sh
```

نصاب چهار باینری `ui-scan`، `ui-act`، `ui-ax` و `ui-app` را در `~/.local/bin` می‌سازد، مدل Apache-2.0 مربوط به [`kageroumado/rocuronium-ui-detector`](https://huggingface.co/kageroumado/rocuronium-ui-detector) را روی commit ثابت `ea555c18` از Hugging Face دانلود می‌کند، SHA-256 فایل‌ها را چک می‌کند، برای Core ML کامپایل می‌کند و فقط `~/.local/share/local-eyes/model.mlmodelc` (۵.۲ مگابایت) را نگه می‌دارد. هیچ launch agent، daemon یا پروسهٔ پس‌زمینه‌ای نصب نمی‌شود.

## استفاده

```bash
# یک پنجره، خروجی متنی
ui-scan --app "Server Box"

# خروجی ماشین‌خوان برای یک window id مشخص
ui-scan --window-id 251 --json

# یک اسکرین‌شات موجود، فقط OCR (بدون مدل)
ui-scan --image shot.png --no-detect

# محدود کردن به یک برش؛ مختصات همچنان در تصویر برش‌خورده‌اند
ui-scan --app "Server Box" --crop 700,60,1348,1190 --json

# فقط المان‌های لازم، با JSON فشرده یا خطوط کوتاه
ui-scan --window-id 251 --grep "save|add" --json --compact
ui-scan --grep "Ardia" --compact

# دسترسی‌پذیری بومی و چرخهٔ عمر اپ (برای پنجره‌های off-screen هم کار می‌کند)
ui-ax windows --app Utterfinch
ui-ax dump --app Utterfinch --role switch
ui-ax click --app Utterfinch --role button --name Settings
ui-ax wait --app Utterfinch --role switch --name "Help improve Persian speech" --value 1 --timeout 2
ui-app launch "/Applications/Utterfinch.app" --wait-ax
ui-app quit "/Applications/Utterfinch.app"
```

نمونهٔ خروجی از پنجرهٔ ۲۰۴۸×۱۲۵۰ در ServerBox:

```text
# window Server Box id=251 bounds=2048x1250 2048x1250 55 elements scan=0.25s (ocr=224ms detect=23ms detect=on)
1 control "ServerBox"       | c=1022,17 | box=967,4,110,27  | conf=0.57
2 control "Save"            | c=2009,55 | box=1975,40,68,30 | conf=0.73
6 control "1/8 / Status"    | c=88,61   | box=3,45,170,33   | conf=0.73
9 control "Name / testab"   | c=780,118 | box=501,95,559,46 | conf=0.58
```

- `control` یک باکس تشخیص‌داده‌شده است. فیلد `text` شامل خطوط OCR داخل همان باکس است که با ` / ` به هم وصل شده‌اند؛ اگر `text` خالی باشد یعنی کنترل آیکون‌محور است یا متنی ندارد. مرکز `c` روی متنِ داخل باکس می‌نشیند، نه وسط هندسی یک ردیف پهن؛ برای همین کلیک روی مقدار یک dropdown دقیقاً روی خود مقدار می‌افتد نه بین لیبل و مقدار.
- `text` یک خط OCR است که داخل هیچ باکس کنترلی قرار نگرفته. اگر یک باکس دتکتور چند آیتم با فاصلهٔ افقی زیاد داشته باشد (لیبل سمت چپ، مقدار سمت راست)، هر آیتم به‌صورت یک `text` جداگانه با مرکز قابل‌کلیک خودش هم خارج می‌شود.
- `c=cx,cy` مرکز المان در پیکسل‌های پنجره است (مبدأ بالا-چپ). همان نقطه‌ای است که باید کلیک شود.
- `box=x,y,w,h` مستطیل المان در همان دستگاه مختصات است.
- `--json` خروجی `{width, height, ms, count, total, elements:[{i, kind, text, center, box, conf}]}` می‌دهد؛ با `--json --compact` فیلدهای `box` و `conf` از هر المان حذف می‌شوند. `total` تعداد المان‌ها قبل از فیلتر `--grep` است.

برای دیدن همهٔ گزینه‌ها `ui-scan --help` را بزن (`--min-conf`, `--limit`, `--max-text`, `--lang`, `--no-ocr`, `--no-detect`, `--grep`, `--compact`, `--model`, `--compile-only`). `--grep` یک regex بدون حساسیت به بزرگی/کوچکی حروف روی متن المان‌هاست و `--compact` خروجی متنی و JSON را کوتاه‌تر می‌کند. روی صفحهٔ ۱۰۵ المانی System Settings، دستور `ui-scan --grep "web browser|Ardia" --json --compact` فقط ۲۵۲ بایت برای ۲ نتیجه برگرداند، در برابر ~۱۰.۹ کیلوبایت برای کل پنجره؛ چیزی حدود ۶۳ توکن تخمینی در ۰.۵۱–۰.۸۳ ثانیه (میانگین ۰.۶۲ ثانیه در ۳ اجرا).

### ورودی اسکریپتی

```bash
ui-act --window-id 251 --steps '[
  {"clickText":"Add"},
  {"clickText":"Example"},
  {"type":"home"},
  {"clickText":"Host"},
  {"type":"localhost"},
  {"clickText":"Save"}
]'
```

مرحله‌ها: `click` (اختیاری با `"count":3` برای سه‌کلیک)، `type` (پیش‌فرض paste با کلیپ‌بورد موقت و بازگرداندن متن قبلی کلیپ‌بورد؛ برای رویدادهای Unicode از `"mode":"unicode"` یا `"paste":false` استفاده کن — این پیش‌فرض مهم است چون فیلد rename فایندر رویدادهای Unicode مصنوعی را نمی‌پذیرفت)، `fill` (alias صریح برای paste)، `key` (`cmd+v`, `escape`, `BackSpace`, `return`, جهت‌ها، حروف و اعداد)، `wait` بر حسب ثانیه، و `waitTitle` (poll روی عنوان پنجره تا ظاهر شدن متن؛ بعد از ناوبری در Finder مفید است). دو مرحله خودشان اسکن می‌کنند تا لازم نباشد مدل بین نوبت‌ها مختصات را parse کند:

- `{"clickText":"Ardia.app"}` با `ui-scan` کنار خودش پنجره را اسکن می‌کند، تا ظاهر شدن متن با polling صبر می‌کند (timeout پیش‌فرض ۱.۵ ثانیه) و روی مرکز نتیجهٔ پیدا‌شده کلیک می‌کند. با `"screen":true` کل صفحه اسکن می‌شود؛ این حالت برای منوهای popup بومی لازم است چون جزو پنجرهٔ اپ نیستند. `"regex":true` الگو را regex بدون حساسیت به حروف می‌گیرد و `"exact":true` تطبیق کامل متن می‌خواهد.
- `{"waitText":"Saved"}` همان polling را بدون کلیک انجام می‌دهد.

```bash
# انتخاب مرورگر بعدی از منوی باز Desktop & Dock
ui-act --window-id 2004 --steps '[
  {"clickText":"Google Chrome.app"},
  {"clickText":"Ardia.app","screen":true,"timeout":2}
]'
```

`clickText` و `waitText` برای هر نتیجه یک خط کوتاه چاپ می‌کنند (مثلاً `clickText "Ardia.app" -> ... scans=1 wall=828ms`)، پس مدل خلاصه را می‌بیند نه کل خروجی اسکن را. در یک تست واقعی روی M1، جابه‌جایی Chrome به Ardia از همین منو **۲.۰s داخل `ui-act` (۲.۴۸s کل)** طول کشید و **۲۱۳ بایت** خروجی داشت.

`ui-act` اپ هدف را جلو می‌آورد و اشاره‌گر را حرکت می‌دهد. به Accessibility نیاز دارد و موقع استفادهٔ کاربر از ماوس نباید اجرا شود. در این محیط، رویدادهای ماوس `CGEventPostToPid` که پنجره‌محور بودند به ویجت‌های Flutter نمی‌رسیدند، ولی رویدادهای global tap می‌رسیدند؛ به همین دلیل `ui-act` از global event استفاده می‌کند. دیالوگ‌های تأیید سیستمی (مثل `CoreServicesUIAgent` هنگام تغییر مرورگر پیش‌فرض) پنجرهٔ عادی با window id خودشان هستند؛ منوهای popup باید full-screen اسکن شوند.

### دسترسی‌پذیری بومی (AX) و پنجره‌های مخفی

اول بر اساس لایهٔ دسترسی‌پذیری مسیر را انتخاب کن: اگر اپ درخت AX بومی و غنی دارد (Finder، System Settings و Utterfinch در تست‌ها)، `ui-ax`/`ui-app` بهتر است؛ بدون OCR کار می‌کند، روی مقدار دقیق صبر می‌کند و وقتی پنجرهٔ یک menu-bar app خارج از صفحه است هم عمل می‌کند. دستورهای `ui-ax`:

- `windows --app NAME` همهٔ پنجره‌ها را با id، مختصات، عنوان و `onscreen=0/1` لیست می‌کند؛
- `dump --app NAME [--role R] [--name S] [--value V] [--json]` نودهای AX منطبق را چاپ می‌کند؛ نقش `switch` با تیک‌های `AXCheckBox` خام هم تطبیق داده می‌شود؛
- `click --app NAME [--role R] --name S [--exact] [--index N]` روی نتیجه AXPress می‌زند؛
- `set --app NAME ... --value V` تلاش می‌کند مقدار AXValue را ست کند؛
- `wait --app NAME ... [--value V] [--timeout 2]` هر ۵۰ms poll می‌کند تا نود وجود داشته باشد و مقدارش بخواند (روی سوییچ Utterfinch بعد از launch حدود ۶۹–۸۹ms اندازه‌گیری شد)؛
- `ui-app launch PATH --wait-ax` منتظر آماده‌شدن process و AX می‌ماند، `ui-app quit PATH` اگر `terminate()` تمام نشود از Apple Event استاندارد استفاده می‌کند، و `ui-app status NAME` pid، bundle، وضعیت AX و on-screen بودن پنجره را می‌دهد.

اگر پنجره off-screen است، کلیک‌های pointer به آن نمی‌رسند. برای کنترل‌های native از `ui-ax` و برای خواندن متن فقط از `ui-scan --window-id` استفاده کن (`screencapture -l` پنجرهٔ مخفی را می‌گیرد). `ui-scan --app` الان اگر پنجرهٔ on-screen پیدا نکند با یک warning به بزرگ‌ترین پنجرهٔ layer-0 خارج از صفحه fallback می‌کند.

### استفاده به‌عنوان Agent Skill

ریشهٔ ریپو خودش یک Agent Skill است (`SKILL.md`). کافی است پوشه را کنار اسکیل‌های ایجنت بگذارید یا لینک کنید؛ برای OpenCode مسیر `~/.config/opencode/skills/local-eyes` است. داخل skill قواعد مسیریابی آمده: اول DOM یا accessibility، بعد برای apps با accessibility ضعیف local-eyes، و بعد فلوی روتین را در یک فراخوانی بچینید و بعدش verify کنید.

## مصرف و سرعت

اندازه‌گیری‌ها روی دستگاه تست (M1، ۸GB، macOS 27.3):

| مرحله/حالت | زمان گرم |
|---|---|
| گرفتن پنجره | ~۰.۲–۰.۴s (`screencapture`) |
| بارگذاری مدل Core ML | ۳۰–۶۰ms |
| Apple Vision OCR (accurate، en-US/fa-IR) | ۲۰۰–۵۰۰ms بسته به تعداد خطوط |
| استنتاج دتکتور | ۲۰–۴۵ms |
| `ui-scan` کل بعد از گرفتن تصویر | ~۰.۲۵–۰.۴s؛ کل فراخوانی با کپچر ~۰.۸–۱.۰s |
| `--grep ... --json --compact` روی System Settings | ۰.۵۱–۰.۸۳s (میانگین ۰.۶۲s در ۳ اجرا)، ۲۵۲B، ۲ از ۱۰۹ المان (~۶۳ توکن) |
| منوی popup تمام‌صفحه در System Settings | ۱.۰۳s کل، ۱۳KB خام (اگر مستقیم به مدل برود ~۳.۲K توکن) |

خروجی حدود ۵۰ المان در ServerBox، ۴.۰KB متن یا ۵.۷KB JSON است؛ چیزی آپلود نمی‌شود. حجم روی دیسک بعد از نصب: ۵.۲MB مدل و چهار باینری کوچک Swift (هرکدام حدود ۸۴–۱۶۹KB). هر اجرا یک پروسهٔ کوتاه‌عمر است، پس RAM بیکاری صفر است. `bench/scan-bench.py` زمان اسکن و `bench/flow-bench.py` فلوی چندمرحله‌ای را از فایل JSON می‌سنجد و wall، elapsed، بایت و تخمین توکن را چاپ می‌کند.

اولین OCR بعد از بوت یا به‌روزرسانی زبان‌های Vision روی دستگاه تست حدود ۲۷ ثانیه طول کشید چون macOS منابع زبانی را لود می‌کرد؛ فراخوانی‌های بعدی سریع بودند. قبل از کار زمان‌حساس یک اسکن گرم انجام بده.

در فلوی افزودن سرور ServerBox، حدود ۱۶۰ ثانیه از ۱۸۴ ثانیه صرف رفت‌وبرگشت بین نوبت‌های مدل شد، نه اجرای ابزار. اجرای اسکریپتی با helperها بیشتر آن نوبت‌ها را حذف می‌کند؛ اندازه‌گیری بعد از تغییرات 1.2.0: فلوی launch/Settings/toggle/quit/relaunch/تأیید ماندگاری Utterfinch **۴.۸۱ ثانیه wall** و **۵۱۱ بایت (~۱۲۸ توکن تخمینی)** خروجی فازها داشت؛ و فلوی Finder برای ساخت سه پوشهٔ تو در تو و حذف یکی‌یکی از **۱۰.۶ ثانیه به ۸.۹۵ ثانیه wall** رسید (ساخت ۵.۶۴s، حذف ۳.۳۱s، مجموعاً ۲۸۲ بایت) با پیش‌فرض paste و `waitTitle`.

## محدودیت‌ها

- دتکتور فقط جعبه‌های یک کلاس (`UIElement`) پیشنهاد می‌دهد. دکمه، فیلد، تب یا وضعیت را از هم جدا نمی‌کند. `ui-scan` متن OCR را فقط بر اساس هندسه به باکس‌ها می‌چسباند.
- کنترل‌های خیلی کوچک یا فشرده ممکن است ادغام شوند یا از قلم بیفتند. `--min-conf` را بالا ببر تا تعداد باکس‌ها کمتر شود، یا پایین بیاور تا بیشتر پیدا شوند؛ ورودی مدل در آموزش ۶۴۰px بوده.
- دتکتور روی اسکرین‌شات‌های دسکتاپ از ۸۷ اپ در GroundCUA آموزش دیده. وب‌صفحه‌ها و لایه‌های موبایل بیرون توزیع اصلی‌اش هستند؛ قبل از اتکا باید تست شوند.
- مختصات، پیکسل‌های پنجره از `screencapture -l` هستند. اگر روش گرفتن تصویر دیگری مقیاس‌بندی اعمال کند، مرکزها جابه‌جا می‌شوند.
- منوهای popup بومی (منوی dropdown، context menu) معمولاً جزو پنجرهٔ اپ نیستند و با `ui-scan --window-id` / `--app` دیده نمی‌شوند؛ باید full-screen `ui-scan` گرفت یا از `{"clickText":"...","screen":true}` استفاده کرد. دیالوگ‌های سیستمی مثل `CoreServicesUIAgent` window id جداگانه و قابل‌اسکن دارند.
- اپ‌های menu-bar (`LSUIElement=true`، مثل Utterfinch) ممکن است با پنجرهٔ اصلی off-screen اجرا شوند. `ui-scan --app` با warning به بزرگ‌ترین پنجرهٔ layer-0 خارج از صفحه fallback می‌کند؛ `ui-ax windows` وضعیت `onscreen=0/1` را نشان می‌دهد. برای کنترل‌های native از `ui-ax` و برای متن از `ui-scan --window-id` استفاده کن؛ کلیک‌های pointer به پنجرهٔ off-screen نمی‌رسند.
- `--app` بزرگ‌ترین پنجرهٔ layer-0 قابل‌مشاهده را انتخاب می‌کند که نام سازنده یا عنوانش با نام داده‌شده (بدون حساسیت به حروف بزرگ/کوچک) بخواند؛ اگر هیچ پنجرهٔ on-screen نباشد، به بزرگ‌ترین پنجرهٔ layer-0 خارج از صفحه (ارتفاع ≥ ۱۰۰) برمی‌گردد. وقتی چند پنجره هست `--window-id` بده.
- `ui-scan` با Vision OCR متن می‌خواند؛ برای PDF چندصفحه‌ای یا فرم‌های پرشده با دست‌خط، پارسر سند نیست.

## فایل‌ها

- `scripts/ui-scan.swift` — گرفتن تصویر، Vision OCR، دتکتور Core ML، ادغام هوشمند، خروجی متن/JSON.
- `scripts/ui-act.swift` — کلیک/تایپ/کلید/wait/waitTitle به‌علاوهٔ `clickText`/`waitText` با اسکن داخلی.
- `scripts/ui-ax.swift` — کنترل بومی AX (`windows`, `dump`, `click`, `set`, `wait`) شامل پنجره‌های off-screen.
- `scripts/ui-app.swift` — launch/quit/activate/status با انتظار واقعی برای آماده‌شدن.
- `scripts/install.sh` — دانلود پین‌شده، بررسی checksum، کامپایل چهار باینری.
- `bench/scan-bench.py`، `bench/flow-bench.py` و `bench/README.md` — بنچمارک زمان/حجم/تخمین توکن برای اسکن و فلوی چندمرحله‌ای.
- `SKILL.md` — دستورات مخصوص ایجنت و قواعد مسیریابی.
- `README.md`, `README.fa.md`, `README.zh-CN.md` — راهنما به انگلیسی، فارسی و چینی.
- `THIRD_PARTY_NOTICES.md` — منبع مدل و لایسنس‌ها.

## لایسنس و رفرنس

کد و مستندات خود این پروژه زیر **Local-Eyes Restricted Commercial License 1.0 (LERCL-1.0)** است (فایل `LICENSE`). این یک لایسنس source-available است، نه لایسنس تأییدشده توسط OSI؛ چون استفادهٔ تجاری برای صاحب اثر محفوظ مانده.

- استفادهٔ غیرتجاری، کپی، تغییر و انتشار کد آزاد است، به شرط رعایت رفرنس و لینک.
- استفاده از کل یا بخشی از کد در هر محصول، اپ، سرویس یا ابزار تجاری — چه فروشی، چه اشتراکی، چه تبلیغات یا استفادهٔ داخلی کسب‌وکار — فقط برای **Morteza Bahmani (@mortezabahmani)** مجاز است. هر کس دیگری باید اجازهٔ کتبی و قرارداد تجاری جداگانه از او بگیرد؛ درخواست از طریق GitHub `@mortezabahmani`.
- هر کس از کد یا بخشی از آن در پروژه یا کدش استفاده می‌کند باید نام **Morteza Bahmani (@mortezabahmani)** و لینک **https://github.com/mortezabahmani/local-eyes** را در README/مستندات پروژه و در هدر فایل‌های کپی‌شده یا تغییرداده‌شده (یا فایل `NOTICE`/`CREDITS`) بیاورد، فایل `LICENSE` را نگه دارد و اگر فایلی را تغییر داد صریح بگوید.
- متن پیشنهادی برای رفرنس: `Based on local-eyes by Morteza Bahmani (@mortezabahmani) — https://github.com/mortezabahmani/local-eyes — used under LERCL-1.0; commercial use requires permission.`
- وزن‌های دتکتور Rocuronium دارای لایسنس Apache-2.0 هستند و نصاب آن‌ها را از Hugging Face می‌گیرد؛ در ریپو کامیت نشده‌اند. اجزای شخص ثالث تابع لایسنس خودشان‌اند؛ جزئیات در `THIRD_PARTY_NOTICES.md`.
