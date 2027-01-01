# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** طبقة أوامر محلية أولًا ومساعد سطح مكتب تفاعلي لنظام macOS. اضغط اختصارًا، أو اكتب، أو تحدّث، وسيحوّل AlterC الطلب إلى إجراء موثّق على جهازك — من سير العمل المحلي الحتمي إلى جلسات متعددة الخطوات مع مزوّد الذكاء الاصطناعي الخاص بك.

من صنع [AlterMode](https://altermode.xyz). برنامج حرّ بموجب AGPL-3.0-or-later.

![شريط AlterC مع الأمر “set volume to 60%” وبطاقة التقرير الموثّق](docs/assets/screenshots/hero-ar.png)

## ماذا يفعل

أتمتة Mac غالبًا إما اختصارات تحفظها عن ظهر قلب أو مساعد ينقر دون رؤية. يجلس AlterC بينهما: شريط عائم صغير يلتقط الأمر من لوحة المفاتيح أو الصوت أو نصٍّ مأخوذ من الشاشة، ويشغّل القواعد وسير العمل المحلية مع تحقق حقيقي إن أمكن، ويحوّل الباقي إلى جلسة تفاعلية مع مخطط تتحكم به أنت. لا يُعرض شيء كـ«منجز» قبل التحقق من نتيجته.

- **نادِه من أي مكان.** اختصار عام يفتح شريط Ink على الشاشة الحالية؛ اكتب أو الصق أو استخدم الميكروفون.
- **جلسات تفاعلية، لا مطالبات لمرة واحدة.** تحتفظ المتابعات بآخر ستة تبادلات مقبولة كسياق، والرسالة المرسلة أثناء تشغيل المهمة توجّه الخطوة التالية. تتوقف الميزانيات التكيفية عند الحدود اللينة أو الجولات التي بلا تقدّم وتنتظر **Continue** صريحًا ولا تتجاوز الحدود الصارمة أبدًا؛ ويمكن للمراقبين الانتظار محليًا على شرط نافذة أو عنصر أو تطبيق أو منطقة أو مؤقت أو اختصار دون استدعاء المخطط.
- **علّم بالعرض ثم تحقّق.** يسجّل Settings → Skills النقرات والمفاتيح وتبديل التطبيقات داخل العملية، ويثريها ببيانات إمكانية الوصول، ولا يحفظ أبدًا أحرف الحقول الآمنة أو لقطات الشاشة. يُترجم العرض إلى مهارة **Draft**؛ وتشغيل **Test & verify** المستقل بكل الأدلة الناجحة فقط هو ما يرقّيها إلى **Verified**. ويضيف السجل **Run again** و**Teach from this**.
- **تحدّث على الجهاز، مع وضع بدون يدين اختياري.** تعمل حزم لغات TinyASR محليًا، وتكتشف اللغة في كل تسجيل، وتشغّل أمرًا صوتيًا جديدًا تلقائيًا؛ أما النص المضاف إلى مسودة موجودة فينتظر تعديلك وإرسالك. تفتح **Hands-free sessions** الاختيارية الميكروفون فقط أثناء Listening وتُبقيه مغلقًا (ولا تستدعي المخطط) أثناء Waiting؛ والقراءة الصوتية بـ آوا/tiny-ava اختيارية.
- **سير عمل محلي موثّق وتذكيرات أصلية.** المظهر ولوحات Settings وفتح التطبيقات أو تركيزها وتغيير الصوت وحزمة Docs Pack المدمجة تعمل على جهازك قبل أي استدعاء لنموذج أو شبكة. تتعامل القواعد الحتمية مع نوايا الإعدادات والمظهر بلا وسائط بالإنجليزية والفارسية والعربية والصينية بلا نموذج أو تنزيل. طلبات مثل «ذكرني بعد 20 دقيقة بالاتصال بعلي» تنشئ تذكيرًا أصليًا داخل العملية عبر EventKit بلا مخطط.
- **شطرنج مكتوب وشطرنج بدون يدين.** حركة محددة مثل `e2 to e4` أو `e2 إلى e4` تفتح Chess وتنفّذ حركة واحدة معايَرة بلا ميكروفون وبلا استدعاء مخطط؛ وطلب اللعب بلا حركة يعرض حالة المعايرة بدل التخمين. تبقى الجلسات بدون يدين اختيارية. عاير اللوحة مرة واحدة بالأمر `AlterC --calibrate-chess <x> <y> <w> <h>`.
- **أحضر نموذجك الخاص أو استخدم Ollama.** أضف مفتاح OpenAI-compatible أو Anthropic (يُحفظ في Keychain على macOS)، أو فعّل Ollama المحلي. يشمل ضبط المزوّد حدود الرموز وجهد التفكير ودرجة الحرارة وحقول body الإضافية؛ ويظهر استخدام الرموز في السجلات. تبقى لقطات الشاشة مغلقة ما لم يتفعل `privacy.share_screenshots` وإعداد الرؤية لدى المزوّد وتطلبها أداة صراحة.
- **طبيب الأذونات وأتمتة داخل العملية.** تعمل إمكانية الوصول والقوائم والإدخال والميكروفون ولقطات الشاشة وTeach كلها داخل AlterC.app؛ وحزمة الإصدار لا تحمل أدوات مساعدة ولا أوزان نماذج. يعرض Settings → Permissions هوية الحزمة والتوقيع، وتحذيرات النسخ المكررة والـ ad-hoc، واختبارات حية لتسجيل الشاشة وإمكانية الوصول والميكروفون ومراقبة الإدخال والتذكيرات، وأزرار إعادة تعيين لكل خدمة خاصة بمعرّف حزمة AlterC وحده.
- **جسر وكلاء اختياري.** خادم stdio MCP يعرض أدوات سير العمل وعناوين URL والوصفات المحلية؛ وتبقى أدوات sidecar القديمة مخفية إلا مع `ALTERC_LEGACY_UI=1`. يظل متوقفًا حتى تفعّله من Settings.
- **محلي أولًا.** بلا قياسات استخدام ولا رفع ولا نقطة تحديث تلقائي داخل التطبيق. الواجهة بالإنجليزية والفارسية والعربية والصينية مع RTL/LTR، وسمات فاتحة/داكنة، وتنقل بلوحة المفاتيح، وReduce Motion.

## التنزيل والتثبيت

يتطلب Mac بمعالج Apple silicon (arm64) ونظام macOS 14 Sonoma أو أحدث.

**Homebrew:**

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # بوّابة الثقة في Homebrew 7+ للـ taps الخارجية
brew install --cask alterc
```

يوجد الـ tap في [AlterMode/homebrew-alterc](https://github.com/AlterMode/homebrew-alterc). أو ثبّت بأمر واحد: `brew install --cask AlterMode/alterc/alterc`. حدّث بـ `brew upgrade --cask alterc` وأزل بـ `brew uninstall --cask alterc` (`brew uninstall --zap --cask alterc` يحذف أيضًا الإعدادات والسجل ونماذج الصوت المنزّلة).

**DMG أو ZIP من GitHub Releases:**

1. افتح [GitHub Releases](https://github.com/AlterMode/alterc/releases/latest) ونزّل أحدث **DMG** (`AlterC-<version>-macos-arm64.dmg`) أو ملف ZIP. يتضمن كل إصدار أيضًا `SHA256SUMS-<version>.txt` وأرشيف المصدر المقابل.
2. افتح ملف DMG واسحب **AlterC** إلى مجلد Applications.
3. أول تشغيل: الإصدارات العامة غير موثّقة بـ notarization بعد، لذا قد يمنعها Gatekeeper. افتح **System Settings → Privacy & Security → Open Anyway**، أو انقر بزر الماوس الأيمن على `AlterC.app` ثم اختر **Open**. لا تحمل عمليات تثبيت Homebrew عادةً علامة الحجر الصحي من المتصفح؛ إذا مُنع تثبيت Homebrew أيضًا، استخدم Open Anyway مرة واحدة. ابتداءً من 1.0.3 تستخدم الإصدارات هوية توقيع ثابتة واحدة فتحافظ التحديثات اللاحقة على أذوناتها؛ أما الترقية من 1.0.0–1.0.2 فقد تتطلب منح إذن مرة أخيرة أو رسالة **Allow** واحدة لـ Keychain.
4. اتبع التهيئة من أربع خطوات: اختر لغات الصوت لتنزيلها (أو تخطَّها)، وسجّل اختصارًا عامًا (يُقترح ⌃⌥C)، ثم افتح AlterC. يمكنك إعادتها لاحقًا من `Settings → General → Run welcome again`.
5. في **Settings → Permissions** امنح تسجيل الشاشة وإمكانية الوصول والميكروفون ومراقبة الإدخال (لوضع Teach) والتذكيرات (للتذكيرات الأصلية) عند الحاجة. يسري تسجيل الشاشة بعد **Relaunch AlterC**؛ وبعض سير العمل يطلب Automation أيضًا. تعرض الصفحة اختبارات داخل العملية وتتيح إعادة تعيين أو منح إذن خدمة واحدة لمعرّف حزمة AlterC وحده.

لا تحتاج إلى حساب أو مفتاح API للبدء. تعمل الأوامر وسير العمل المحلية دون اتصال — جرّب `help` أو `dark mode` أو `recipe list`. لا تُنزَّل حزم الصوت أو النماذج الاختيارية إلا بعد الضغط على Install.

## التوثيق

الأدلة والمرجع وحل المشكلات في **[ويكي AlterC](https://github.com/AlterMode/alterc/wiki)** (بالإنجليزية حاليًا، وتُضاف الترجمات لاحقًا):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — تثبيت Homebrew أو DMG، التهيئة، الأذونات
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — الشريط، الإدخال الصوتي، المهام، التقارير، الإيقاف/المتابعة
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — أقسام Settings التسعة
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — حزم TinyASR، اكتشاف اللغة، القراءة الصوتية، الجلسات بدون يدين
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama، مفاتيح السحابة، أدوات المخطط، الميزانيات وبوابة الخصوصية
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — القواعد المحلية، Docs Pack، التذكيرات والوصفات
- [Skills & Teach](https://github.com/AlterMode/alterc/wiki/Skills-and-Teach) — التعليم بالعرض، مهارات Draft/Verified، Test & verify
- [Sessions & Chess](https://github.com/AlterMode/alterc/wiki/Sessions-and-Chess) — الجلسات، المراقبون، الصوت بدون يدين، معايرة الشطرنج
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — خادم stdio MCP الاختياري وأدواته الافتراضية
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — ما يُحفظ وأين وكيف تحذفه
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — الأوامر والاختصارات والأذونات والحدود
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) و[FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## للمطورين

البناء والاختبار والتغليف والتوقيع والإصدار وواجهة GUI داخل العملية وملاحظات الجلسات والمهارات في [DEVELOPMENT.md](DEVELOPMENT.md). قواعد المساهمة في [CONTRIBUTING.md](CONTRIBUTING.md)، والإبلاغ عن الثغرات في [SECURITY.md](SECURITY.md). أدوات sidecar القديمة (فقط لتصحيح `ALTERC_LEGACY_UI=1`) موصوفة في [SKILL.md](SKILL.md).

## الترخيص

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. مرخّص بموجب **AGPL-3.0-or-later**؛ راجع [LICENSE](LICENSE) و[NOTICE](NOTICE). تحتفظ المكونات الخارجية بتراخيصها ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). يرافق كل إصدار ثنائي أرشيف المصدر لنفس الوسم.
