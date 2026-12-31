# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** طبقة أوامر محلية أولًا لنظام macOS. اضغط اختصارًا، أو اكتب، أو تحدث، وسيحوّل AlterC الطلب إلى إجراء موثّق على جهازك — من فتح لوحات الإعدادات وتبديل المظهر إلى المهام اليومية المخططة بمزوّد الذكاء الاصطناعي الخاص بك.

من صنع [AlterMode](https://altermode.xyz). برنامج حرّ بموجب AGPL-3.0-or-later.

![شريط AlterC مع الأمر “set volume to 25%” وبطاقة التقرير الموثّق](docs/assets/screenshots/hero-ar.png)

## ماذا يفعل

أتمتة Mac غالبًا إما اختصارات تحفظها عن ظهر قلب أو مساعد ينقر دون رؤية. يجلس AlterC بينهما: شريط عائم صغير يلتقط الأمر من لوحة المفاتيح أو الصوت أو نصٍّ مأخوذ من الشاشة، ثم يشغّل سير عمل محليًا مع تحقق حقيقي إن أمكن، أو يسلّم المهمة إلى مخطط تتحكم به أنت. لا يُعرض شيء كـ«منجز» قبل التحقق من نتيجته.

- **نادِه من أي مكان.** اختصار عام يفتح شريط Ink على الشاشة الحالية؛ اكتب أو الصق أو استخدم الميكروفون.
- **تحدث على الجهاز.** تعمل حزم لغات TinyASR محليًا، وتكتشف لغة كل تسجيل، وتشغّل أمرًا صوتيًا جديدًا تلقائيًا؛ أما النص المضاف إلى مسودة موجودة فينتظر تعديلك وإرسالك. القراءة بصوت آوا/tiny-ava اختيارية.
- **سير عمل محلي موثّق.** المظهر الفاتح/الداكن، ولوحات Settings، وفتح التطبيقات أو تركيزها، وتغيير الصوت، وحزمة Docs Pack المدمجة تعمل على جهازك قبل أي استدعاء لنموذج أو شبكة؛ وفشل التحقق يعرض الخطأ الحقيقي.
- **أحضر نموذجك الخاص.** أضف مفتاح OpenAI-compatible أو Anthropic (يُحفظ في Keychain على macOS)، أو فعّل Ollama المحلي. تحتفظ المتابعات بآخر ستة تبادلات مقبولة كسياق، والرسالة التي ترسلها أثناء تنفيذ مهمة تُضاف كتعليم توجيه للخطوة التالية. يمكن تحويل المهام الناجحة إلى وصفات متعلَّمة تنتظر تأكيدك قبل التنفيذ.
- **التقط النص من الشاشة.** حدّد منطقة، وسيُلحق نص OCR بها بالطلب التالي.
- **جسر اختياري للوكلاء.** خادم stdio MCP يتيح لأطر الوكلاء استدعاء سير العمل والأدوات المحلية في AlterC؛ يبقى متوقفًا حتى تفعّله من Settings.
- **محلي أولًا.** بلا قياسات استخدام ولا رفع ولا نقطة تحديث تلقائي. الواجهة بالإنجليزية والفارسية والعربية والصينية مع RTL/LTR، وسمات فاتحة/داكنة، وتنقل بلوحة المفاتيح، وReduce Motion.

## التنزيل والتثبيت

يتطلب Mac بمعالج Apple silicon (arm64) ونظام macOS 13 Ventura أو أحدث.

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
3. أول تشغيل: الإصدارات العامة غير موثّقة بـ notarization بعد، لذا قد يمنعها Gatekeeper. افتح **System Settings → Privacy & Security → Open Anyway**، أو انقر بزر الماوس الأيمن على `AlterC.app` ثم اختر **Open**. لا تحمل عمليات تثبيت Homebrew عادةً علامة الحجر الصحي من المتصفح؛ إذا مُنع تثبيت Homebrew أيضًا، استخدم Open Anyway مرة واحدة أو أعد التثبيت بـ `brew install --cask --no-quarantine alterc`. ابتداءً من 1.0.3 تستخدم الإصدارات هوية توقيع ثابتة واحدة فتحافظ التحديثات اللاحقة على أذوناتها؛ أما الترقية من 1.0.0–1.0.2 فقد تتطلب منح إذن مرة أخيرة أو رسالة **Allow** واحدة لـ Keychain.
4. اتبع التهيئة من أربع خطوات: اختر لغات الصوت لتنزيلها (أو تخطَّها)، وسجّل اختصارًا عامًا (يُقترح ⌃⌥C)، ثم افتح AlterC. يمكنك إعادتها لاحقًا من `Settings → General → Run welcome again`.
5. في **Settings → Permissions** امنح تسجيل الشاشة وإمكانية الوصول والميكروفون عند الحاجة. يسري تسجيل الشاشة بعد **Relaunch AlterC**؛ وبعض سير العمل يطلب Automation أيضًا.

لا تحتاج إلى حساب أو مفتاح API للبدء. تعمل الأوامر وسير العمل المحلية دون اتصال — جرّب `help` أو `dark mode` أو `recipe list`. لا تُنزَّل حزم الصوت أو النماذج الاختيارية إلا بعد الضغط على Install.

## التوثيق

الأدلة والمرجع وحل المشكلات في **[ويكي AlterC](https://github.com/AlterMode/alterc/wiki)** (بالإنجليزية حاليًا، وتُضاف الترجمات لاحقًا):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — التثبيت والتهيئة والأذونات
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — الشريط والإدخال الصوتي والمهام والتقارير
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — أقسام Settings الثمانية
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — حزم TinyASR واكتشاف اللغة والقراءة الصوتية
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama ومفاتيح السحابة ومتطلبات النماذج
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — الأوامر المحلية وDocs Pack والوصفات المتعلَّمة
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — خادم stdio MCP الاختياري
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — ما يُحفظ وأين وكيف تحذفه
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — الأوامر والاختصارات والحدود
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) و[FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## للمطورين

البناء والاختبار وتدقيق الواجهة والتغليف والتوقيع والإصدار في [DEVELOPMENT.md](DEVELOPMENT.md). قواعد المساهمة في [CONTRIBUTING.md](CONTRIBUTING.md)، والإبلاغ عن الثغرات في [SECURITY.md](SECURITY.md)، ومهارة أدوات macOS الجانبية للوكلاء في [SKILL.md](SKILL.md).

## الترخيص

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. مرخّص بموجب **AGPL-3.0-or-later**؛ راجع [LICENSE](LICENSE) و[NOTICE](NOTICE). تحتفظ المكونات الخارجية بتراخيصها ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). يرافق كل إصدار ثنائي أرشيف المصدر لنفس الوسم.
