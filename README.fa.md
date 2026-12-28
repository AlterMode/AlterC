# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** اولین محصول [AlterMode](https://altermode.xyz) است: یک لایهٔ فرمان local-first برای دسکتاپ که با کیبورد، صدا و recipe کار می‌کند و در صورت نیاز، یک سرور MCP اختیاری هم برای agent harnessها دارد. سایت استودیو [altermode.xyz](https://altermode.xyz) است و سورسش در ریپوی خصوصی [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) نگه‌داری می‌شود؛ این ریپو منبع اصلی اپ و ابزارهای مک است.

AlterC فعلاً در private preview است. مک اول است؛ ویندوز و لینوکس هم با همین رویکرد native-first بعد از آن می‌آیند.

## الان توی ریپو چی هست

| بخش | وضعیت |
|---|---|
| `apps/alterc-desktop` | اپ اولیهٔ مک (v0.1.0، Freya 0.5.4): کنسول چهار mode، command bar، recipeهای از پیش تعریف‌شده، اکشن‌های `scan` و `open`، و اسکریپت bundle مک |
| `crates/core` | پارس دستورها، modeها و recipeها مستقل از پلتفرم، همراه با تست |
| `scripts/` — `ui-scan`، `ui-act`، `ui-ax`، `ui-app` | ابزارهای مک (نسخهٔ 1.2.0): OCR با Apple Vision، دیتکتور 5.2 مگابایتی Core ML، ورودی اسکریپتی، دسترسی‌پذیری native و مدیریت launch/quit |
| `docs/MODELS.md`، `docs/ROADMAP.md` | لیست مدل‌ها و بررسی TinyASR؛ رودمپ شامل تصمیم باز TinyASR |
| `SKILL.md` | مهارت agent برای استفاده از ابزارهای مک |
| `bench/` | بنچمارک‌های scan و flow |
| سورس سایت | ریپوی خصوصی [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) |

ابزارهای مک همان لایهٔ دیدن و ورودی AlterC هستند که اپ Rust روی آن ساخته می‌شود. voice capture، اجرای واقعی recipeها و سرور MCP هنوز جلوتر در رودمپ‌اند (`docs/ROADMAP.md`).

## ساخت اپ مک

این بیلد اولیه یک پوستهٔ native با Freya 0.5 برای Apple silicon است: کنسول چهار mode، command bar، recipeهای از پیش تعریف‌شده، `open <url>` محلی، و `scan <app>` که `ui-scan` را صدا می‌زند.

```bash
# یک‌بار نصب ابزارهای مک
./scripts/install.sh

cargo test -p alterc-core
cargo run -p alterc-desktop

# ساخت .app و zip در dist/
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

اسکریپت bundle، فایل `dist/AlterC.app` و `dist/AlterC-0.1.0-macos-arm64.zip` را می‌سازد، چهار sidecar و دیتکتور را داخل بسته می‌گذارد، `AppIcon.icns` را از `apps/alterc-desktop/assets/icon.svg` می‌سازد، `Info.plist` با bundle id `xyz.altermode.alterc` می‌نویسد و بسته را ad-hoc sign می‌کند. هنوز Developer ID sign/notarize نشده. اگر `ui-scan` داخل bundle خطای Screen Recording داد، دسترسی Screen Recording را به AlterC بده؛ بقیهٔ اپ بدون آن کار می‌کند. بیلد release روی M1 با رم 8 گیگ حدود 1m41s طول کشید و خروجی 27 MB `.app` و zip 14 MB است.

## نصب ابزارهای مک

پیش‌نیازها: Apple silicon، Xcode Command Line Tools (`xcode-select --install`)، `curl`، دسترسی Screen Recording برای ترمینال یا agent، و دسترسی Accessibility برای ورودی‌های `ui-act` و `ui-ax`.

```bash
git clone https://github.com/AlterMode/alterc.git alterc
cd alterc
./scripts/install.sh
```

اسکریپت چهار باینری را در `~/.local/bin` می‌سازد، دیتکتور Apache-2.0 [Rocuronium](https://huggingface.co/kageroumado/rocuronium-ui-detector) را از کامیت `ea555c18` دانلود و checksum آن را چک می‌کند، برای Core ML کامپایل می‌کند و در `~/.local/share/local-eyes/model.mlmodelc` (حدود 5.2 مگابایت) نگه می‌دارد. هیچ daemon یا launch agent نصب نمی‌شود.

مسیر `~/.local/share/local-eyes` و متغیرهای `LOCAL_EYES_*` عمداً با نام قدیمی مانده‌اند تا نصب‌های قبلی در جای خود آپدیت شوند. این‌ها فقط نام‌های داخلی‌اند، نه اسم محصول.

## استفاده

```bash
# یک پنجره، خروجی متنی فشرده
ui-scan --app "Server Box"
ui-scan --window-id 251 --json

# محدود کردن به یک crop یا فقط المان‌های منطبق
ui-scan --app "Server Box" --crop 700,60,1348,1190 --json
ui-scan --window-id 251 --grep "save|add" --json --compact
```

`ui-scan` کنترل‌ها را از دیتکتور (همراه با متن OCR داخل هر جعبه) و خط‌های مستقل `text` را با مرکز قابل کلیک در مختصات پنجره چاپ می‌کند. `--json --compact` فیلدهای box و confidence را حذف می‌کند و برای حلقه‌های agent ارزان‌تر است. بقیهٔ flagها با `ui-scan --help` می‌آیند.

`ui-act` یک فلوی چندمرحله‌ای را در یک تماس shell اجرا می‌کند:

```bash
ui-act --window-id 251 --steps '[
  {"click":[2026,52]},
  {"type":"home"},
  {"waitTitle":"Documents"},
  {"clickText":"Save"},
  {"waitText":"Saved","timeout":2}
]'
```

stepها شامل `click`، `type` (پیش‌فرض paste از clipboard؛ برای key eventهای یونیکد `"mode":"unicode"` یا `"paste":false`)، `fill`، `key`، `wait` (ثانیه)، `waitTitle`، `clickText` و `waitText` هستند. `clickText` و `waitText` خودشان scan می‌کنند و برای هر match یک خط کوتاه برمی‌گردانند. برای منوهای popup که پنجرهٔ جدا هستند `"screen":true` بده. `ui-act` پنجرهٔ هدف را جلو می‌آورد و pointer را جابه‌جا می‌کند؛ وقتی کاربر با ماوس کار می‌کند اجرایش نکن.

اگر اپ AX tree خوبی دارد، `ui-ax` ارزان‌تر است: لیست پنجره‌ها (حتی off-screen)، dump/click بر اساس role، نام، value یا regex، wait روی وضعیت، و کار با menu-bar appها. `ui-app` هم `launch --wait-ax`، `activate`، `status` و `quit` را با انتظار واقعی برای آماده‌شدن اپ انجام می‌دهد. جزئیات و قاعده‌های routing در `SKILL.md` است.

روی M1 با رم 8 گیگ و پنجرهٔ 2048×1250، یک `ui-scan` گرم بعد از capture حدود 0.25–0.37 ثانیه طول می‌کشد؛ یک query با `--grep --compact` برای 2 match از 252 بایت در 0.51–0.83 ثانیه برگشت. اولین scan بعد از بوت سرد ممکن است حدود 27 ثانیه طول بکشد تا macOS فایل‌های زبان Vision را لود کند. `bench/scan-bench.py` و `bench/flow-bench.py` همین اعداد را قابل تکرار می‌کنند.

## سایت

سورس [altermode.xyz](https://altermode.xyz) از ۲۸ دسامبر ۲۰۲۶ به ریپوی خصوصی و جداگانهٔ [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) منتقل شده است. سایت HTML/CSS ساده به‌همراه یک اسکریپت کوچک برای mode selector است، بدون فونت خارجی، analytics یا cookie. راهنمای deploy، DNS کلادفلر و nginx ارجین در README همان ریپو است.

## مدل‌ها

AlterC بدون دانلود مدل صدا یا زبان شروع می‌به کار می‌کند؛ تنها weight همراه ابزارهای مک همان دیتکتور 5.2 مگابایتی است. لیست کاندیداهای صدای فارسی، بررسی TinyASR و شرط‌های لایسنس برای packهای بعدی در [`docs/MODELS.md`](docs/MODELS.md) آمده است. تصمیم باز دربارهٔ نصب اختیاری TinyASR از داخل UI در [`docs/ROADMAP.md`](docs/ROADMAP.md) ثبت شده است.

## لایسنس

کد و مستندات این ریپو فعلاً تحت **AlterC Restricted Commercial License 1.0 (ACRCL-1.0، فایل `LICENSE`)** منتشر می‌شوند؛ همان LERCL-1.0 قبلی با نام و آدرس جدید. این یک لایسنس source-available است، نه OSI-approved: استفادهٔ غیرتجاری، تغییر و بازنشر با ذکر منبع آزاد است، اما استفادهٔ تجاری برای Morteza Bahmani (@mortezabahmani) رزرو شده. تصمیم نهایی لایسنس برای انتشار عمومی (مثلاً FSL-1.1-MIT یا MIT) هنوز باز است.

- فایل `LICENSE` را نگه دار، به **Morteza Bahmani (@mortezabahmani)** اعتبار بده و در README یا مستندات و فایل‌های کپی/تغییریافته به **https://github.com/AlterMode/alterc** لینک بده. اگر فایل‌ها را تغییر دادی بنویس.
- استفادهٔ تجاری از کل یا بخشی از Software در هر محصول، اپ یا سرویس، بدون اجازهٔ کتبی و قرارداد جداگانه با Morteza Bahmani مجاز نیست.
- نمونهٔ notice: `Based on AlterC by Morteza Bahmani (@mortezabahmani) — https://github.com/AlterMode/alterc — used under ACRCL-1.0; commercial use requires permission.`
- weightهای دیتکتور Rocuronium تحت Apache-2.0 هستند و نصاب آن‌ها را از Hugging Face دانلود می‌کند؛ در ریپو commit نشده‌اند. جزئیات در `THIRD_PARTY_NOTICES.md`.
