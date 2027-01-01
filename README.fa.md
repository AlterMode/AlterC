# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** یک لایهٔ فرمان محلی‌محور و دستیار رومیزی تعاملی برای macOS است. شورتکات را بزن، تایپ کن یا حرف بزن؛ AlterC درخواست را به یک کار تأییدشده روی مک تبدیل می‌کند — از workflowهای محلی قطعی تا جلسه‌های چندمرحله‌ای با ارائه‌دهندهٔ هوش مصنوعی خودت.

محصول [AlterMode](https://altermode.xyz). نرم‌افزار آزاد تحت AGPL-3.0-or-later.

![dock AlterC با فرمان «set volume to 60%» و کارت گزارش تأییدشده](docs/assets/screenshots/hero-fa.png)

## چه کاری انجام می‌دهد

اتوماسیون مک معمولاً یا شورتکات‌های حفظ‌کردنی است یا دستیاری که کورکورانه کلیک می‌کند. AlterC بین این دو می‌ایستد: یک dock کوچک و شناور که فرمان را از کیبورد، صدا یا متن اسکرین‌شات می‌گیرد؛ قوانین و workflowهای محلی را با بررسی واقعی اجرا می‌کند و بقیه را به یک جلسهٔ تعاملی با plannerی می‌سپارد که خودت کنترلش می‌کنی. هیچ کاری تا وقتی نتیجه بررسی نشده «انجام شد» گزارش نمی‌شود.

- **هر جا صدایش بزن.** یک شورتکات سراسری dock جوهری را روی نمایشگر فعلی باز می‌کند؛ تایپ کن، paste کن یا از میکروفون استفاده کن.
- **جلسه‌های تعاملی، نه پرامپت یک‌باره.** پیگیری‌ها شش تبادل آخر پذیرفته‌شده را به‌عنوان context نگه می‌دارند و پیامی که وسط اجرای کار بفرستی گام بعدی را هدایت می‌کند. بودجهٔ تطبیقی planner در soft limit یا دورهای بدون پیشرفت با **Continue** مکث می‌کند و هرگز از سقف سخت رد نمی‌شود؛ watcherها می‌توانند محلی روی شرط پنجره، المان، اپ، ناحیه، تایمر یا شورتکات منتظر بمانند بدون صدا زدن planner.
- **با دمو آموزش بده، بعد تأیید کن.** Settings → Skills کلیک‌ها، کلیدها و تعویض اپ را داخل خود اپ ضبط و با داده‌های Accessibility غنی می‌کند و هیچ‌وقت کاراکتر فیلد امن یا اسکرین‌شات ذخیره نمی‌کند. دمو به یک skill با وضعیت **Draft** کامپایل می‌شود؛ فقط اجرای مستقل **Test & verify** با شواهد کامل آن را **Verified** می‌کند. History دکمه‌های **Run again** و **Teach from this** را اضافه کرده است.
- **صحبت روی دستگاه، با حالت دست‌آزاد اختیاری.** بسته‌های زبان TinyASR محلی اجرا می‌شوند، زبان هر ضبط را تشخیص می‌دهند و یک فرمان صوتی تازه را خودکار اجرا می‌کنند؛ متنی که به draft موجود اضافه شود منتظر ویرایش و ارسال تو می‌ماند. **Hands-free sessions** اختیاری فقط در حالت Listening میکروفون را باز می‌کند و در Waiting آن را بسته نگه می‌دارد (و planner را صدا نمی‌زند)؛ خواندن گزارش با آوا/tiny-ava اختیاری است.
- **جلسه‌های زندهٔ رویدادمحور.** انتظارهای چندنوبته با یک runtime تعامل عمومی کار می‌کنند: یک WaitSet شرط‌های پنجره/AX/focus/ناحیه/تایمر/شورتکات/ورودی کاربر/تغییر بیرونی را با پایداری و debounce ترکیب می‌کند، پنجرهٔ هدف را در تغییر focus و popupها نگه می‌دارد و با دلیل واقعی بیدار می‌شود. زمان Waiting هیچ فراخوانی planner، توکن، میکروفون یا بودجهٔ فعال مصرف نمی‌کند؛ تغییر بیرونی snapshot قدیمی را باطل می‌کند، side effectها در ledger ثبت می‌شوند تا دوباره اجرا نشوند و پنل زنده وضعیت انتظار/توقف را با دکمه‌های Pause، Continue، Take over و Stop نشان می‌دهد. History → Settings خط زمانی فشردهٔ wait/wake و Resume برای جلسه‌های متوقف‌شده دارد.
- **workflowهای محلی تأییدشده و Reminders بومی.** ظاهر، پنل‌های Settings، باز یا فوکوس کردن اپ‌ها، تغییر صدا و Docs Pack داخلی پیش از هر تماس با مدل یا شبکه روی مک اجرا می‌شوند. قوانین قطعی، درخواست‌های بدون پارامتر تنظیمات/ظاهر را در انگلیسی، فارسی، عربی و چینی بدون مدل یا دانلود انجام می‌دهند. درخواست‌هایی مثل «یه ریمایندر برای ۱۵ دقیقه برام ایجاد کن» یا «remind me in 20 minutes to call Ali» از طریق EventKit درون اپ و بدون planner یک یادآور بومی می‌سازند.
- **شطرنج تایپی و دست‌آزاد.** یک حرکت مشخص مثل `e2 to e4` یا `e2 به e4` اپ Chess را باز می‌کند و یک حرکت کالیبره‌شده را بدون میکروفون و بدون صدا زدن planner انجام می‌دهد؛ درخواست بازی بدون حرکت، وضعیت کالیبراسیون را نشان می‌دهد نه حدس را. Hands-free هم اختیاری است. صفحه را یک بار با `AlterC --calibrate-chess <x> <y> <w> <h>` کالیبره کن.
- **مدل خودت را بیاور یا از Ollama استفاده کن.** کلید OpenAI-compatible یا Anthropic اضافه کن (در Keychain مک نگه‌داری می‌شود) یا Ollama محلی را روشن کن. تنظیمات provider سقف توکن، reasoning effort، temperature و فیلدهای اضافی body را پوشش می‌دهد؛ مصرف توکن در لاگ‌ها دیده می‌شود. اسکرین‌شات فقط وقتی رد و بدل می‌شود که هم `privacy.share_screenshots` و هم تنظیم vision ارائه‌دهنده فعال باشند و ابزار صریحاً درخواستش کند.
- **Permissions Doctor و اتوماسیون درون‌اپ.** Accessibility، منوها، ورودی، میکروفون، اسکرین‌شات و Teach همگی داخل AlterC.app اجرا می‌شوند؛ بستهٔ انتشار هیچ باینری کمکی یا وزن مدلی ندارد. Settings → Permissions هویت بسته/امضا، هشدار نسخهٔ تکراری و ad-hoc، پروب‌های زنده برای Screen Recording، Accessibility، Microphone، Input Monitoring و Reminders و دکمه‌های reset جدا برای هر سرویس و فقط روی bundle id خود AlterC را نشان می‌دهد.
- **پل اختیاری برای agentها.** سرور stdio MCP ابزارهای محلی workflow، URL و recipe را ارائه می‌دهد؛ ابزارهای قدیمی sidecar فقط با `ALTERC_LEGACY_UI=1` دیده می‌شوند. تا وقتی در Settings روشنش نکنی خاموش است.
- **اول محلی.** بدون telemetry، بدون آپلود و بدون endpoint آپدیت خودکار داخل اپ. رابط چهارزبانه EN/FA/AR/ZH با RTL/LTR، تم روشن/تیره، ناوبری کیبورد و Reduce Motion.

## دانلود و نصب

مک با Apple silicon (arm64) و macOS 14 Sonoma یا جدیدتر لازم است.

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
3. اجرای اول: buildهای عمومی هنوز notarize نشده‌اند، پس ممکن است Gatekeeper جلوی اپ را بگیرد. از **System Settings → Privacy & Security → Open Anyway** استفاده کن یا روی `AlterC.app` راست‌کلیک کن و **Open** را بزن. نصب Homebrew معمولاً quarantine مرورگر را اعمال نمی‌کند؛ اگر نصب Homebrew هم بلاک شد، یک بار Open Anyway را بزن. از نسخهٔ 1.0.3 انتشارها یک هویت امضای ثابت دارند، پس آپدیت‌های بعدی دسترسی‌ها را نگه می‌دارند؛ آپدیت از 1.0.0 تا 1.0.2 ممکن است یک بار دیگر اجازهٔ دسترسی یا یک پیام **Allow** برای Keychain بخواهد.
4. onboarding چهارقدمی را دنبال کن: زبان‌های صوتی را برای دانلود انتخاب کن (یا رد کن)، شورتکات سراسری را ضبط کن (⌃⌥C پیشنهاد می‌شود) و AlterC را باز کن. بعداً از `Settings → General → Run welcome again` می‌شود دوباره اجرایش کرد.
5. در **Settings → Permissions** دسترسی‌های Screen Recording، Accessibility، Microphone، Input Monitoring (برای Teach) و Reminders (برای یادآورهای بومی) را در صورت نیاز بده. Screen Recording بعد از **Relaunch AlterC** اثر می‌کند؛ بعضی workflowها Automation هم می‌خواهند. این صفحه پروب‌های درون‌اپ را نشان می‌دهد و می‌گذارد هر سرویس را فقط برای bundle id خود AlterC ریست یا دوباره grant کنی.

برای شروع نه حساب کاربری لازم است نه کلید API. دستورها و workflowهای محلی آفلاین کار می‌کنند — `help`، `dark mode` یا `recipe list` را امتحان کن. بسته‌های صوتی و مدل‌های اختیاری فقط بعد از زدن Install دانلود می‌شوند.

## مستندات

راهنماها، مرجع و رفع اشکال در **[ویکی AlterC](https://github.com/AlterMode/alterc/wiki)** هستند (فعلاً انگلیسی؛ ترجمهٔ صفحات بعداً اضافه می‌شود):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — نصب با Homebrew یا DMG، onboarding، دسترسی‌ها
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock، ورودی صوتی، کارها، گزارش‌ها و pause/continue
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — نه بخش Settings
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — بسته‌های TinyASR، تشخیص زبان، خواندن با صدا، hands-free
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama، کلیدهای ابری، ابزارهای planner، بودجه و privacy gate
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — قوانین محلی، Docs Pack، Reminders و recipeها
- [Skills & Teach](https://github.com/AlterMode/alterc/wiki/Skills-and-Teach) — ضبط با دمو، وضعیت Draft/Verified، Test & verify
- [Sessions & Chess](https://github.com/AlterMode/alterc/wiki/Sessions-and-Chess) — جلسه‌ها، watcherها، صدای دست‌آزاد، کالیبراسیون شطرنج
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — سرور stdio MCP اختیاری و ابزارهای پیش‌فرضش
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — چه چیزی کجا ذخیره می‌شود و چطور حذفش کنیم
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — دستورها، شورتکات‌ها، دسترسی‌ها و محدودیت‌ها
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) و [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## برای توسعه‌دهنده‌ها

ساخت، تست، بسته‌بندی، امضا، انتشار، بک‌اند GUI درون‌پردازشی و یادداشت‌های sessions/skills در [DEVELOPMENT.md](DEVELOPMENT.md) است. قواعد مشارکت در [CONTRIBUTING.md](CONTRIBUTING.md) و گزارش امنیتی در [SECURITY.md](SECURITY.md) قرار دارد. ابزارهای قدیمی sidecar (فقط برای دیباگ با `ALTERC_LEGACY_UI=1`) در [SKILL.md](SKILL.md) توضیح داده شده‌اند.

## لایسنس

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. تحت **AGPL-3.0-or-later**؛ [LICENSE](LICENSE) و [NOTICE](NOTICE) را ببین. اجزای شخص ثالث لایسنس خودشان را دارند ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). هر باینری انتشار همراه آرشیو سورس همان تگ منتشر می‌شود.
