# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** یک لایهٔ فرمان محلی‌محور برای macOS است. شورتکات را بزن، تایپ کن یا حرف بزن؛ AlterC درخواست را به یک کار تأییدشده روی مک تبدیل می‌کند — از باز کردن پنل‌های Settings و عوض کردن ظاهر سیستم تا کارهای روزمره که با ارائه‌دهندهٔ هوش مصنوعی خودت انجام می‌شوند.

محصول [AlterMode](https://altermode.xyz). نرم‌افزار آزاد تحت AGPL-3.0-or-later.

![dock الترC با فرمان «set volume to 25%» و کارت گزارش تأییدشده](docs/assets/screenshots/hero-fa.png)

## چه کاری انجام می‌دهد

اتوماسیون مک معمولاً یا شورتکات‌های حفظ‌کردنی است یا دستیاری که کورکورانه کلیک می‌کند. AlterC بین این دو می‌ایستد: یک dock کوچک و شناور که فرمان را از کیبورد، صدا یا متن اسکرین‌شات می‌گیرد؛ اگر workflow محلی داشته باشد با بررسی واقعی اجرا می‌کند و اگر نداشته باشد کار را به plannerی می‌سپارد که خودت کنترلش می‌کنی. هیچ کاری تا وقتی نتیجه بررسی نشده «انجام شد» گزارش نمی‌شود.

- **هر جا صدایش بزن.** یک شورتکات سراسری dock جوهری را روی نمایشگر فعلی باز می‌کند؛ تایپ کن، paste کن یا از میکروفون استفاده کن.
- **صحبت روی دستگاه.** بسته‌های زبان TinyASR محلی اجرا می‌شوند، زبان هر ضبط را تشخیص می‌دهند و فرمان صوتی تازه را خودکار اجرا می‌کنند؛ اگر از قبل متنی در composer باشد، متن به آن اضافه می‌شود تا ویرایش و ارسال کنی. خواندن گزارش با صدای آوا/tiny-ava اختیاری است.
- **workflowهای محلی تأییدشده.** ظاهر روشن/تیره، پنل‌های Settings، باز یا فوکوس کردن اپ‌ها، تغییر صدا و Docs Pack داخلی پیش از هر تماس با مدل یا شبکه روی مک اجرا می‌شوند و خطای بررسی واقعی را نشان می‌دهند.
- **مدل خودت را بیاور.** کلید OpenAI-compatible یا Anthropic را اضافه کن (در Keychain مک نگه‌داری می‌شود) یا Ollama محلی را روشن کن. پیگیری‌ها شش تبادل آخر را به‌عنوان context نگه می‌دارند و پیامی که وسط اجرای یک کار بفرستی به‌عنوان دستور هدایت (steering) برای گام بعدی در صف قرار می‌گیرد. کارهای موفق می‌توانند به recipe یادگرفته‌شده تبدیل شوند که تا تأیید تو اجرا نمی‌شوند.
- **متن را از صفحه بردار.** یک ناحیه را انتخاب کن؛ متن OCR آن به درخواست بعدی وصل می‌شود.
- **پل اختیاری برای agentها.** سرور stdio MCP به harnessهای agent اجازه می‌دهد workflowها و ابزارهای محلی AlterC را صدا بزنند؛ تا وقتی در Settings روشنش نکنی خاموش است.
- **اول محلی.** بدون telemetry، بدون آپلود و بدون endpoint آپدیت خودکار. رابط چهارزبانه EN/FA/AR/ZH با RTL/LTR، تم روشن/تیره، ناوبری کیبورد و Reduce Motion.

## دانلود و نصب

مک با Apple silicon (arm64) و macOS 13 Ventura یا جدیدتر لازم است.

**Homebrew:**

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # تأیید tap شخص ثالث در Homebrew 7+
brew install --cask alterc
```

tap در [AlterMode/homebrew-alterc](https://github.com/AlterMode/homebrew-alterc) قرار دارد. یا با یک دستور نصب کن: `brew install --cask AlterMode/alterc/alterc`. آپدیت با `brew upgrade --cask alterc` و حذف با `brew uninstall --cask alterc` انجام می‌شود (`brew uninstall --zap --cask alterc` علاوه بر اپ، config، history و مدل‌های صوتی دانلودشده را هم پاک می‌کند).

**DMG یا ZIP از GitHub Releases:**

1. [GitHub Releases](https://github.com/AlterMode/alterc/releases/latest) را باز کن و آخرین **DMG** (`AlterC-<version>-macos-arm64.dmg`) یا ZIP را دانلود کن. هر انتشار `SHA256SUMS-<version>.txt` و آرشیو سورس همان نسخه را هم دارد.
2. DMG را باز کن و **AlterC** را به Applications بکش.
3. اجرای اول: buildهای عمومی هنوز notarize نشده‌اند، پس ممکن است Gatekeeper جلوی اپ را بگیرد. از **System Settings → Privacy & Security → Open Anyway** استفاده کن یا روی `AlterC.app` راست‌کلیک کن و **Open** را بزن. نصب Homebrew معمولاً quarantine مرورگر را اعمال نمی‌کند؛ اگر نصب Homebrew هم بلاک شد، یک بار Open Anyway را بزن یا با `brew install --cask --no-quarantine alterc` دوباره نصب کن. از نسخهٔ 1.0.3 انتشارها یک هویت امضای ثابت دارند، پس آپدیت‌های بعدی دسترسی‌ها را نگه می‌دارند؛ آپدیت از 1.0.0 تا 1.0.2 ممکن است یک بار دیگر اجازهٔ دسترسی یا یک پیام **Allow** برای Keychain بخواهد.
4. onboarding چهارقدمی را دنبال کن: زبان‌های صوتی را برای دانلود انتخاب کن (یا رد کن)، شورتکات سراسری را ضبط کن (⌃⌥C پیشنهاد می‌شود) و AlterC را باز کن. بعداً از `Settings → General → Run welcome again` می‌شود دوباره اجرایش کرد.
5. در **Settings → Permissions** دسترسی‌های Screen Recording، Accessibility و Microphone را در صورت نیاز بده. Screen Recording بعد از **Relaunch AlterC** اثر می‌کند؛ بعضی workflowها Automation هم می‌خواهند.

برای شروع نه حساب کاربری لازم است نه کلید API. دستورها و workflowهای محلی آفلاین کار می‌کنند — `help`، `dark mode` یا `recipe list` را امتحان کن. بسته‌های صوتی و مدل‌های اختیاری فقط بعد از زدن Install دانلود می‌شوند.

## مستندات

راهنماها، مرجع و رفع اشکال در **[ویکی AlterC](https://github.com/AlterMode/alterc/wiki)** هستند (فعلاً انگلیسی؛ ترجمهٔ صفحات بعداً اضافه می‌شود):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — نصب، onboarding، دسترسی‌ها
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock، ورودی صوتی، کارها و گزارش‌ها
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — هشت بخش Settings
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — بسته‌های TinyASR، تشخیص زبان، خواندن با صدا
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama، کلیدهای ابری، نیازمندی مدل‌ها
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — دستورهای محلی، Docs Pack، recipeهای یادگرفته‌شده
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — سرور اختیاری stdio MCP
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — چه چیزی کجا ذخیره می‌شود و چطور حذفش کنیم
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — دستورها، شورتکات‌ها، محدودیت‌ها
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) و [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## برای توسعه‌دهنده‌ها

ساخت، تست، UI audit، بسته‌بندی، امضا و انتشار در [DEVELOPMENT.md](DEVELOPMENT.md) است. قواعد مشارکت در [CONTRIBUTING.md](CONTRIBUTING.md)، گزارش امنیتی در [SECURITY.md](SECURITY.md) و skill sidecarهای مک برای agentها در [SKILL.md](SKILL.md) قرار دارد.

## لایسنس

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. تحت **AGPL-3.0-or-later**؛ [LICENSE](LICENSE) و [NOTICE](NOTICE) را ببین. اجزای شخص ثالث لایسنس خودشان را دارند ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). هر باینری انتشار همراه آرشیو سورس همان تگ منتشر می‌شود.
