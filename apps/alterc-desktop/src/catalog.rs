// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keyed four-language string catalog and product glossary.
//!
//! New UI copy (main host, report cards, menu, Settings headers/Voice/About,
//! onboarding and shared actions) lives here with one key and four
//! translations plus a short translator note. `tests` fail when a key is
//! missing in any language or a glossary term drifts between surfaces.

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub key: &'static str,
    pub en: &'static str,
    pub fa: &'static str,
    pub ar: &'static str,
    pub zh: &'static str,
    /// Translator note: tone, placeholders, or constraints for this string.
    pub note: &'static str,
}

impl Entry {
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.en,
            Lang::Fa => self.fa,
            Lang::Ar => self.ar,
            Lang::Zh => self.zh,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GlossaryTerm {
    pub key: &'static str,
    pub en: &'static str,
    pub fa: &'static str,
    pub ar: &'static str,
    pub zh: &'static str,
}

impl GlossaryTerm {
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.en,
            Lang::Fa => self.fa,
            Lang::Ar => self.ar,
            Lang::Zh => self.zh,
        }
    }
}

/// Fixed product terms. Every surface must use these exact translations.
pub const GLOSSARY: &[GlossaryTerm] = &[
    GlossaryTerm {
        key: "models",
        en: "Models",
        fa: "مدل‌ها",
        ar: "النماذج",
        zh: "模型",
    },
    GlossaryTerm {
        key: "recipes",
        en: "Recipes",
        fa: "دستورها",
        ar: "الوصفات",
        zh: "配方",
    },
    GlossaryTerm {
        key: "agent",
        en: "Agent",
        fa: "ایجنت",
        ar: "الوكيل",
        zh: "代理",
    },
    GlossaryTerm {
        key: "planner",
        en: "Planner",
        fa: "پلنر",
        ar: "المخطّط",
        zh: "规划器",
    },
    GlossaryTerm {
        key: "provider",
        en: "Provider",
        fa: "ارائه‌دهنده",
        ar: "المزوّد",
        zh: "提供方",
    },
];

pub const ENTRIES: &[Entry] = &[
    // --- Host copy ---
    Entry {
        key: "copy.working",
        en: "Working…",
        fa: "در حال اجرا…",
        ar: "قيد التنفيذ…",
        zh: "正在执行…",
        note: "Status while the planner or workflow runs.",
    },
    Entry {
        key: "copy.transcribing",
        en: "Transcribing…",
        fa: "در حال تبدیل گفتار…",
        ar: "جارٍ تحويل الكلام…",
        zh: "正在转写…",
        note: "Shown while the TinyASR worker runs; never paired with fake partial text.",
    },
    Entry {
        key: "copy.done",
        en: "Done",
        fa: "انجام شد",
        ar: "تم",
        zh: "完成",
        note: "Success state word; shape and colour also carry the state.",
    },
    Entry {
        key: "copy.stopped",
        en: "Stopped",
        fa: "متوقف شد",
        ar: "تم الإيقاف",
        zh: "已停止",
        note: "User cancelled; never shown as success.",
    },
    Entry {
        key: "copy.stopped_error",
        en: "Stopped — error",
        fa: "متوقف شد — خطا",
        ar: "تم الإيقاف — خطأ",
        zh: "已停止 — 出错",
        note: "Failure word; keep the em dash.",
    },
    Entry {
        key: "copy.report_title",
        en: "Report",
        fa: "گزارش",
        ar: "التقرير",
        zh: "报告",
        note: "Report card title in the report's dominant language.",
    },
    Entry {
        key: "copy.stop",
        en: "Stop",
        fa: "توقف",
        ar: "إيقاف",
        zh: "停止",
        note: "Cancel a running task.",
    },
    Entry {
        key: "copy.close",
        en: "Close",
        fa: "بستن",
        ar: "إغلاق",
        zh: "关闭",
        note: "Close the report card; also the X aria-label.",
    },
    Entry {
        key: "copy.settings",
        en: "Settings",
        fa: "تنظیمات",
        ar: "الإعدادات",
        zh: "设置",
        note: "Settings window / menu item.",
    },
    Entry {
        key: "copy.capture_text",
        en: "Capture text from screen…",
        fa: "گرفتن متن از صفحه…",
        ar: "التقاط نص من الشاشة…",
        zh: "从屏幕截取文字…",
        note: "Outcome-oriented mark menu action; keep the trailing ellipsis because it opens a selection.",
    },
    Entry {
        key: "copy.screen_chip",
        en: "Screen · {n}",
        fa: "صفحه · {n}",
        ar: "الشاشة · {n}",
        zh: "屏幕 · {n}",
        note: "Context chip; {n} is a count and stays LTR isolated.",
    },
    Entry {
        key: "copy.multiline_hint",
        en: "↵ Send · ⇧↵ New line",
        fa: "↵ ارسال · ⇧↵ خط جدید",
        ar: "↵ إرسال · ⇧↵ سطر جديد",
        zh: "↵ 发送 · ⇧↵ 换行",
        note: "Keyboard symbols stay LTR.",
    },
    Entry {
        key: "copy.step_meta",
        en: "Step {step} of {total} · {time}",
        fa: "گام {step} از {total} · {time}",
        ar: "الخطوة {step} من {total} · {time}",
        zh: "第 {step} 步，共 {total} 步 · {time}",
        note: "Digits and time are Latin/tabular.",
    },
    Entry {
        key: "menu.capture_tooltip",
        en: "Select a screen area; its text is added to your prompt.",
        fa: "ناحیه‌ای از صفحه را انتخاب کن؛ متنش به پرامپت اضافه می‌شود.",
        ar: "اختر منطقة من الشاشة؛ يُضاف نصها إلى طلبك.",
        zh: "选择屏幕上的一个区域，其中的文字会添加到你的提示中。",
        note: "Short menu tooltip for capture text.",
    },
    Entry {
        key: "window.settings_title",
        en: "AlterC Settings",
        fa: "تنظیمات AlterC",
        ar: "إعدادات AlterC",
        zh: "AlterC 设置",
        note: "Settings window title.",
    },
    Entry {
        key: "window.add_key_title",
        en: "AlterC — Add key",
        fa: "AlterC — افزودن کلید",
        ar: "AlterC — إضافة مفتاح",
        zh: "AlterC — 添加密钥",
        note: "Add key dialog title.",
    },
    // --- Actions / notices ---
    Entry {
        key: "action.open_settings",
        en: "Open Settings",
        fa: "باز کردن تنظیمات",
        ar: "فتح الإعدادات",
        zh: "打开设置",
        note: "Empty-state action button.",
    },
    Entry {
        key: "action.settings_voice",
        en: "Settings → Voice",
        fa: "تنظیمات → صدا",
        ar: "الإعدادات ← الصوت",
        zh: "设置 → 语音",
        note: "Action button label; section name uses the glossary.",
    },
    Entry {
        key: "action.install",
        en: "Install",
        fa: "نصب",
        ar: "تثبيت",
        zh: "安装",
        note: "Primary download action.",
    },
    Entry {
        key: "action.update",
        en: "Update",
        fa: "به‌روزرسانی",
        ar: "تحديث",
        zh: "更新",
        note: "Re-download an installed language pack.",
    },
    Entry {
        key: "action.remove",
        en: "Remove",
        fa: "حذف",
        ar: "إزالة",
        zh: "移除",
        note: "Delete one installed pack/voice.",
    },
    Entry {
        key: "action.cancel",
        en: "Cancel",
        fa: "انصراف",
        ar: "إلغاء",
        zh: "取消",
        note: "Dismiss a pending confirmation or download.",
    },
    Entry {
        key: "action.retry",
        en: "Retry",
        fa: "تلاش دوباره",
        ar: "إعادة المحاولة",
        zh: "重试",
        note: "Retry a failed download.",
    },
    Entry {
        key: "action.dismiss",
        en: "Dismiss",
        fa: "بستن",
        ar: "إخفاء",
        zh: "关闭",
        note: "Clear a finished/failed progress panel.",
    },
    Entry {
        key: "confirm.confirm_run",
        en: "Confirm & run",
        fa: "تأیید و اجرا",
        ar: "تأكيد وتشغيل",
        zh: "确认并运行",
        note: "One-shot confirmation button.",
    },
    Entry {
        key: "confirm.cancel",
        en: "Cancel",
        fa: "انصراف",
        ar: "إلغاء",
        zh: "取消",
        note: "Cancel button; same wording as the Cancel glossary entry.",
    },
    Entry {
        key: "pending.confirm",
        en: "Recipe `{workflow}` needs your confirmation before it runs. Press Confirm & run to run it once now, or Cancel. Permanent confirmation is in Settings → Recipes.",
        fa: "دستور «{workflow}» پیش از اجرا نیاز به تأیید شما دارد. برای اجرای همین یک‌بار «تأیید و اجرا» را بزنید یا «انصراف». تأیید دائمی در تنظیمات → دستورها است.",
        ar: "الوصفة «{workflow}» تحتاج إلى تأكيدك قبل التشغيل. اضغط «تأكيد وتشغيل» لتنفيذها الآن مرة واحدة أو «إلغاء». التأكيد الدائم في الإعدادات ← الوصفات.",
        zh: "配方「{workflow}」运行前需要你的确认。按“确认并运行”立即执行一次，或按“取消”。永久确认在设置 → 配方。",
        note: "{workflow} is a technical id and stays LTR; use the real section name from the glossary.",
    },
    Entry {
        key: "notice.no_planner",
        en: "No planner is selected. Open Settings → Models to choose a provider and add a key.",
        fa: "پلنری انتخاب نشده. تنظیمات → مدل‌ها را باز کن، ارائه‌دهنده را انتخاب کن و کلید اضافه کن.",
        ar: "لم يُختر مخطط. افتح الإعدادات ← النماذج لاختيار مزوّد وإضافة مفتاح.",
        zh: "还没有选择规划器。打开设置 → 模型选择提供方并添加密钥。",
        note: "Uses Models, not Providers, and offers an Open Settings action.",
    },
    Entry {
        key: "notice.no_key",
        en: "{provider}: no API key saved. Open Settings → Models → Add.",
        fa: "{provider}: کلید API ذخیره نشده. تنظیمات → مدل‌ها → افزودن را بزن.",
        ar: "{provider}: لا يوجد مفتاح API محفوظ. الإعدادات ← النماذج ← إضافة.",
        zh: "{provider}：还没有保存 API 密钥。请到设置 → 模型 → 添加。",
        note: "{provider} is a product name and stays as-is.",
    },
    Entry {
        key: "notice.voice_missing_kit",
        en: "TinyASR voice isn't installed yet. Open Settings → Voice and install the kit and a language pack.",
        fa: "صدای TinyASR هنوز نصب نشده. تنظیمات → صدا را باز کن و کیت و بستهٔ زبان را نصب کن.",
        ar: "لم يُثبَّت صوت TinyASR بعد. افتح الإعدادات ← الصوت وثبّت الحزمة وحزمة لغة.",
        zh: "TinyASR 语音尚未安装。请打开设置 → 语音安装套件和语言包。",
        note: "Shown when the mic is tapped before TinyASR is installed.",
    },
    Entry {
        key: "notice.voice_missing_pack",
        en: "No TinyASR language pack is installed. Open Settings → Voice and install the missing language.",
        fa: "هیچ بستهٔ زبان TinyASR نصب نیست. تنظیمات → صدا را باز کن و زبان لازم را نصب کن.",
        ar: "لا توجد حزمة لغة TinyASR مثبّتة. افتح الإعدادات ← الصوت وثبّت اللغة المفقودة.",
        zh: "还没有安装 TinyASR 语言包。请打开设置 → 语音安装缺少的语言。",
        note: "No auto-download; points to Settings → Voice.",
    },
    Entry {
        key: "notice.voice_unsupported",
        en: "This language isn't installed for TinyASR ({language}). Open Settings → Voice to install its pack.",
        fa: "این زبان برای TinyASR نصب نیست ({language}). تنظیمات → صدا را باز کن و بسته‌اش را نصب کن.",
        ar: "هذه اللغة غير مثبّتة لـ TinyASR ({language}). افتح الإعدادات ← الصوت لتثبيت حزمتها.",
        zh: "TinyASR 尚未安装该语言（{language}）。请打开设置 → 语音安装对应语言包。",
        note: "{language} is a native language name.",
    },
    Entry {
        key: "notice.no_speech",
        en: "No speech was recognized.",
        fa: "گفتاری تشخیص داده نشد.",
        ar: "لم يتم التعرف على كلام.",
        zh: "没有识别到语音。",
        note: "Empty recognition result.",
    },
    Entry {
        key: "notice.transcript_added",
        en: "Transcript added to the composer.",
        fa: "متن گفتار به ورودی اضافه شد.",
        ar: "أُضيف النص إلى مربع الإدخال.",
        zh: "转写已加入输入框。",
        note: "Success notice when a voice transcript is appended to existing composer text; a fresh voice command auto-sends.",
    },
    Entry {
        key: "voice.unknown_error",
        en: "TinyASR error: {detail}",
        fa: "خطای TinyASR: {detail}",
        ar: "خطأ TinyASR: {detail}",
        zh: "TinyASR 错误：{detail}",
        note: "{detail} is a technical message on the second line in UI; keep the label local.",
    },
    Entry {
        key: "notice.placement_no_speech",
        en: "Voice recording: {detail}",
        fa: "ضبط صدا: {detail}",
        ar: "تسجيل الصوت: {detail}",
        zh: "录音：{detail}",
        note: "Technical helper error follows the localized label.",
    },
    // --- Settings sections / About ---
    Entry {
        key: "section.general",
        en: "General",
        fa: "عمومی",
        ar: "عام",
        zh: "通用",
        note: "Sidebar 01.",
    },
    Entry {
        key: "section.models",
        en: "Models",
        fa: "مدل‌ها",
        ar: "النماذج",
        zh: "模型",
        note: "Sidebar 02; provider list; same wording as glossary Models.",
    },
    Entry {
        key: "section.voice",
        en: "Voice",
        fa: "صدا",
        ar: "الصوت",
        zh: "语音",
        note: "Sidebar 03.",
    },
    Entry {
        key: "section.recipes",
        en: "Recipes",
        fa: "دستورها",
        ar: "الوصفات",
        zh: "配方",
        note: "Sidebar 04; same wording as glossary Recipes.",
    },
    Entry {
        key: "section.skills",
        en: "Skills",
        fa: "مهارت‌ها",
        ar: "المهارات",
        zh: "技能",
        note: "Sidebar 05; taught/compiled skills and Teach mode.",
    },
    Entry {
        key: "section.permissions",
        en: "Permissions",
        fa: "دسترسی‌ها",
        ar: "الأذونات",
        zh: "权限",
        note: "Sidebar 05.",
    },
    Entry {
        key: "section.mcp",
        en: "Agents & MCP",
        fa: "ایجنت‌ها و MCP",
        ar: "الوكلاء و MCP",
        zh: "代理与 MCP",
        note: "Sidebar 06; Agents uses the glossary root.",
    },
    Entry {
        key: "section.privacy",
        en: "History & logs",
        fa: "تاریخچه و لاگ‌ها",
        ar: "السجل والسجلات",
        zh: "历史与日志",
        note: "Sidebar 07.",
    },
    Entry {
        key: "section.about",
        en: "About",
        fa: "درباره",
        ar: "حول",
        zh: "关于",
        note: "Sidebar 08, always last.",
    },
    Entry {
        key: "about.subtitle",
        en: "AlterC — a local-first macOS command layer by AlterMode.",
        fa: "AlterC — لایهٔ فرمان محلی‌محور macOS از AlterMode.",
        ar: "AlterC — طبقة أوامر محلية أولًا لنظام macOS من AlterMode.",
        zh: "AlterC — AlterMode 出品的本地优先 macOS 指令层。",
        note: "One-line product description.",
    },
    Entry {
        key: "about.paragraph",
        en: "A local-first macOS command layer. Press a shortcut, type, or speak; AlterC turns it into verified actions on your Mac. Free software under AGPL-3.0-or-later.",
        fa: "یک لایهٔ فرمان محلی‌محور برای macOS. شورتکات را بزن، تایپ کن یا حرف بزن؛ AlterC آن را به کارهای تأییدشده روی مک تو تبدیل می‌کند. نرم‌افزار آزاد تحت AGPL-3.0-or-later.",
        ar: "طبقة أوامر محلية أولًا لنظام macOS. اضغط اختصارًا أو اكتب أو تحدّث؛ يحوّل AlterC ذلك إلى إجراءات موثّقة على جهازك. برنامج حر تحت AGPL-3.0-or-later.",
        zh: "本地优先的 macOS 指令层。按快捷键、输入或说话，AlterC 会把它变成 Mac 上经过验证的操作。基于 AGPL-3.0-or-later 的自由软件。",
        note: "Short product paragraph; no preview wording or build-stack details.",
    },
    Entry {
        key: "about.copyright",
        en: "Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. First public release 1.0.0. No model weights are bundled; speech models download only from Settings → Voice and can be removed there. API keys stay in macOS Keychain.",
        fa: "حق نشر ۲۰۲۶ Morteza Bahmani (@mortezabahmani)، AlterMode. اولین انتشار عمومی 1.0.0. هیچ وزن مدلی همراه برنامه نیست؛ مدل‌های گفتار فقط از تنظیمات → صدا دانلود و از همان‌جا حذف می‌شوند. کلیدهای API در Keychain مک می‌مانند.",
        ar: "حقوق النشر 2026 Morteza Bahmani (@mortezabahmani)، AlterMode. أول إصدار عام 1.0.0. لا تُضمَّن أي أوزان نماذج؛ نماذج الكلام تُنزَّل فقط من الإعدادات ← الصوت ويمكن حذفها هناك. مفاتيح API تبقى في Keychain.",
        zh: "版权所有 (c) 2026 Morteza Bahmani (@mortezabahmani)，AlterMode。首个公开版本 1.0.0。不内置任何模型权重；语音模型只从设置 → 语音下载，并可在那里移除。API 密钥保存在 macOS Keychain。",
        note: "First public release stays 1.0.0; paths and technical names stay LTR.",
    },
    Entry {
        key: "about.website",
        en: "Website",
        fa: "وبگاه",
        ar: "الموقع",
        zh: "网站",
        note: "Link label.",
    },
    Entry {
        key: "about.release",
        en: "Release",
        fa: "انتشار",
        ar: "الإصدار",
        zh: "版本发布",
        note: "Link label.",
    },
    Entry {
        key: "about.changelog",
        en: "Changelog",
        fa: "تغییرات",
        ar: "سجل التغييرات",
        zh: "更新日志",
        note: "Link label.",
    },
    Entry {
        key: "about.licenses",
        en: "Licenses",
        fa: "لایسنس‌ها",
        ar: "التراخيص",
        zh: "许可证",
        note: "Link label.",
    },
    Entry {
        key: "about.third_party",
        en: "Third-party notices",
        fa: "اعلامیه‌های شخص ثالث",
        ar: "إشعارات الأطراف الثالثة",
        zh: "第三方声明",
        note: "Link label.",
    },
    Entry {
        key: "about.source",
        en: "Source",
        fa: "منبع",
        ar: "المصدر",
        zh: "源码",
        note: "Link label to the tagged source tree.",
    },
    // --- Voice settings ---
    Entry {
        key: "voice.title",
        en: "Voice",
        fa: "صدا",
        ar: "الصوت",
        zh: "语音",
        note: "Section header.",
    },
    Entry {
        key: "voice.subtitle",
        en: "On-device speech recognition with TinyASR (Apache-2.0). The app ships no model weights; the kit and language packs install only when you choose them. Text-to-speech is a separate optional section below.",
        fa: "تشخیص گفتار روی دستگاه با TinyASR (‏Apache-2.0). برنامه هیچ وزن مدلی همراه ندارد؛ کیت و بسته‌های زبان فقط با انتخاب تو نصب می‌شوند. تبدیل متن به گفتار بخش اختیاری و جدای پایین است.",
        ar: "تعرّف كلام على الجهاز بـ TinyASR (‏Apache-2.0). لا يشحن التطبيق أي أوزان؛ تُثبَّت الحزمة وحزم اللغات فقط عند اختيارك. تحويل النص إلى كلام قسم اختياري منفصل أدناه.",
        zh: "使用 TinyASR（Apache-2.0）在本机识别语音。应用不附带任何模型权重；套件与语言包只在你选择后安装。文字转语音在下方单独的可选分区。",
        note: "TinyASR-only architecture; license stays Apache-2.0.",
    },
    Entry {
        key: "voice.kit_title",
        en: "TinyASR kit · Apache-2.0",
        fa: "کیت TinyASR · Apache-2.0",
        ar: "حزمة TinyASR · Apache-2.0",
        zh: "TinyASR 套件 · Apache-2.0",
        note: "Kit card title.",
    },
    Entry {
        key: "voice.installed_languages",
        en: "Installed languages:",
        fa: "زبان‌های نصب‌شده:",
        ar: "اللغات المثبّتة:",
        zh: "已安装语言：",
        note: "Followed by native language names.",
    },
    Entry {
        key: "voice.choose_languages",
        en: "Speech recognition languages",
        fa: "زبان‌های تشخیص گفتار",
        ar: "لغات التعرّف على الكلام",
        zh: "语音识别语言",
        note: "Preferred languages card title.",
    },
    Entry {
        key: "voice.suggested_packs",
        en: "Suggested packs",
        fa: "بسته‌های پیشنهادی",
        ar: "الحزم المقترحة",
        zh: "建议语言包",
        note: "Resolver summary label.",
    },
    Entry {
        key: "voice.install_missing",
        en: "Install missing language",
        fa: "نصب زبان‌های جامانده",
        ar: "تثبيت اللغة الناقصة",
        zh: "安装缺少的语言",
        note: "Primary action for chosen languages.",
    },
    Entry {
        key: "voice.all_installed",
        en: "All selected languages are installed",
        fa: "همهٔ زبان‌های انتخاب‌شده نصب‌اند",
        ar: "كل اللغات المحددة مثبّتة",
        zh: "所选语言均已安装",
        note: "Disabled/empty-state label.",
    },
    Entry {
        key: "voice.language_packs",
        en: "LANGUAGE PACKS",
        fa: "بسته‌های زبان",
        ar: "حزم اللغات",
        zh: "语言包",
        note: "Table heading.",
    },
    Entry {
        key: "voice.speech_output",
        en: "SPEECH OUTPUT · TEXT-TO-SPEECH",
        fa: "خروجی صدا · متن به گفتار",
        ar: "إخراج الصوت · تحويل النص إلى كلام",
        zh: "语音输出 · 文字转语音",
        note: "Separate TTS heading.",
    },
    Entry {
        key: "voice.read_aloud",
        en: "Read final report aloud",
        fa: "خواندن گزارش نهایی با صدا",
        ar: "قراءة التقرير النهائي بصوت عالٍ",
        zh: "朗读最终报告",
        note: "TTS switch label; default off.",
    },
    Entry {
        key: "voice.read_aloud_note",
        en: "Optional and off by default. Only a successful final report is spoken; stopped or failed tasks stay silent.",
        fa: "اختیاری و پیش‌فرض خاموش. فقط گزارش نهایی موفق خوانده می‌شود؛ کارهای متوقف یا ناموفق بی‌صدا می‌مانند.",
        ar: "اختياري ومتوقف افتراضيًا. يُقرأ التقرير النهائي الناجح فقط؛ المهام المتوقفة أو الفاشلة تبقى صامتة.",
        zh: "可选，默认关闭。只有成功的最终报告会被朗读；已停止或失败的任务保持静音。",
        note: "Never read Stop/Failed or partial text.",
    },
    Entry {
        key: "voice.legacy",
        en: "Legacy speech models",
        fa: "مدل‌های گفتار قدیمی",
        ar: "نماذج الكلام القديمة",
        zh: "旧语音模型",
        note: "Cleanup card title.",
    },
    Entry {
        key: "voice.remove_legacy",
        en: "Remove legacy speech models",
        fa: "حذف مدل‌های گفتار قدیمی",
        ar: "إزالة نماذج الكلام القديمة",
        zh: "移除旧语音模型",
        note: "Explicit click-only cleanup action.",
    },
    Entry {
        key: "voice.installed",
        en: "Installed",
        fa: "نصب‌شده",
        ar: "مثبّت",
        zh: "已安装",
        note: "Status word.",
    },
    Entry {
        key: "voice.not_installed",
        en: "Not installed",
        fa: "نصب نشده",
        ar: "غير مثبّت",
        zh: "未安装",
        note: "Status word.",
    },
    Entry {
        key: "voice.install_kit",
        en: "Install kit",
        fa: "نصب کیت",
        ar: "تثبيت الحزمة",
        zh: "安装套件",
        note: "Kit action.",
    },
    Entry {
        key: "voice.reinstall_kit",
        en: "Reinstall kit",
        fa: "نصب مجدد کیت",
        ar: "إعادة تثبيت الحزمة",
        zh: "重新安装套件",
        note: "Kit action when installed.",
    },
    Entry {
        key: "voice.pack_installed",
        en: "TinyASR language packs installed.",
        fa: "بسته‌های زبان TinyASR نصب شدند.",
        ar: "ثُبّتت حزم لغات TinyASR.",
        zh: "TinyASR 语言包已安装。",
        note: "Success message.",
    },
    Entry {
        key: "voice.auto_detect",
        en: "Auto language detect",
        fa: "تشخیص خودکار زبان",
        ar: "كشف اللغة تلقائيًا",
        zh: "自动语言检测",
        note: "Automatic across installed packs with tinylid + Silero VAD.",
    },
    // --- Onboarding ---
    Entry {
        key: "onboarding.welcome",
        en: "Welcome",
        fa: "خوش آمدید",
        ar: "مرحبًا",
        zh: "欢迎",
        note: "Step 1 title.",
    },
    Entry {
        key: "onboarding.welcome_body",
        en: "Press a shortcut, type, or speak. AlterC turns it into verified actions on your Mac — local-first, no telemetry.",
        fa: "شورتکات را بزن، تایپ کن یا حرف بزن. AlterC آن را به کارهای تأییدشده روی مک تو تبدیل می‌کند — محلی‌محور، بدون تله‌متری.",
        ar: "اضغط اختصارًا أو اكتب أو تحدّث. يحوّل AlterC ذلك إلى إجراءات موثّقة على جهازك — محلي أولًا بلا تتبّع.",
        zh: "按快捷键、输入或说话。AlterC 会把它变成 Mac 上经过验证的操作——本地优先，无遥测。",
        note: "Use the exact product promise sentence.",
    },
    Entry {
        key: "onboarding.continue",
        en: "Continue",
        fa: "ادامه",
        ar: "متابعة",
        zh: "继续",
        note: "Step 1/2 primary button.",
    },
    Entry {
        key: "onboarding.voice",
        en: "Voice",
        fa: "صدا",
        ar: "الصوت",
        zh: "语音",
        note: "Step 2 title.",
    },
    Entry {
        key: "onboarding.voice_body",
        en: "Voice recognition runs on this Mac with TinyASR (Apache-2.0). No weights are inside the app; installing downloads the kit (tinylid, Silero VAD, tinypar) and your language packs with verified checksums. Language detection is automatic across the installed packs.",
        fa: "تشخیص صوت روی همین مک با TinyASR (‏Apache-2.0) اجرا می‌شود. هیچ وزنی داخل اپ نیست؛ نصب، کیت (tinylid، Silero VAD، tinypar) و بسته‌های زبانت را با checksum تأییدشده دانلود می‌کند. تشخیص زبان بین بسته‌های نصب‌شده خودکار است.",
        ar: "يعمل التعرّف على الصوت على هذا الـ Mac بـ TinyASR (‏Apache-2.0). لا أوزان داخل التطبيق؛ التثبيت ينزّل الحزمة (tinylid وSilero VAD وtinypar) وحزم لغاتك ببصمات متحقّقة. كشف اللغة تلقائي بين الحزم المثبّتة.",
        zh: "语音识别使用 TinyASR（Apache-2.0）在这台 Mac 上运行。应用内不含权重；安装会下载套件（tinylid、Silero VAD、tinypar）和所选语言包并校验 SHA-256。语言检测在已安装语言包间自动完成。",
        note: "Mention Apache-2.0, no bundled weights, automatic language detection.",
    },
    Entry {
        key: "onboarding.skip",
        en: "Skip for now",
        fa: "فعلاً رد کن",
        ar: "تخطَّ الآن",
        zh: "暂时跳过",
        note: "Voice download skip.",
    },
    Entry {
        key: "onboarding.download",
        en: "Download",
        fa: "دانلود",
        ar: "تنزيل",
        zh: "下载",
        note: "Start kit + packs download.",
    },
    Entry {
        key: "onboarding.shortcut",
        en: "Shortcut",
        fa: "شورتکات",
        ar: "الاختصار",
        zh: "快捷键",
        note: "Step 3 title.",
    },
    Entry {
        key: "onboarding.shortcut_body",
        en: "Press this anywhere to summon AlterC",
        fa: "برای احضار AlterC هر جا این را بزن",
        ar: "اضغط هذا في أي مكان لاستدعاء AlterC",
        zh: "在任意位置按下它来唤起 AlterC",
        note: "Shortcut recording instruction.",
    },
    Entry {
        key: "onboarding.record",
        en: "Record shortcut",
        fa: "ضبط شورتکات",
        ar: "تسجيل الاختصار",
        zh: "录制快捷键",
        note: "Capture field label.",
    },
    Entry {
        key: "onboarding.shortcut_safe",
        en: "lower-risk",
        fa: "کم‌ریسک‌تر",
        ar: "أقل خطرًا",
        zh: "风险更低",
        note: "Badge on Control+Option+C.",
    },
    Entry {
        key: "onboarding.shortcut_warning",
        en: "Option+C can type ç or a dead-key character on some keyboard layouts.",
        fa: "در بعضی چیدمان‌های کیبورد، Option+C ممکن است ç یا کاراکتر dead key بسازد.",
        ar: "قد يكتب Option+C الحرف ç أو محرف dead key في بعض تخطيطات لوحة المفاتيح.",
        zh: "在某些键盘布局下，Option+C 可能输入 ç 或死键字符。",
        note: "Warning only; never block Option+C unless it is reserved.",
    },
    Entry {
        key: "onboarding.done",
        en: "Done",
        fa: "تمام",
        ar: "تم",
        zh: "完成",
        note: "Step 4 title.",
    },
    Entry {
        key: "onboarding.done_body",
        en: "Initial setup is complete.",
        fa: "راه‌اندازی اولیه کامل شد.",
        ar: "اكتمل الإعداد الأولي.",
        zh: "初始设置已完成。",
        note: "Completion sentence.",
    },
    Entry {
        key: "onboarding.open_alterc",
        en: "Open AlterC",
        fa: "باز کردن AlterC",
        ar: "فتح AlterC",
        zh: "打开 AlterC",
        note: "Final button; saves onboarding version and opens the host.",
    },
    Entry {
        key: "onboarding.back",
        en: "Back",
        fa: "بازگشت",
        ar: "رجوع",
        zh: "上一步",
        note: "Back button.",
    },
    Entry {
        key: "onboarding.next",
        en: "Next",
        fa: "بعدی",
        ar: "التالي",
        zh: "下一步",
        note: "Next button.",
    },
    // --- Hotkey ---
    Entry {
        key: "hotkey.reserved_conflict",
        en: "This combination is reserved by macOS. Choose another.",
        fa: "این ترکیب رزرو macOS است. ترکیب دیگری انتخاب کن.",
        ar: "هذا الاختصار محجوز لنظام macOS. اختر غيره.",
        zh: "该组合已被 macOS 保留，请换一个。",
        note: "Hard reject for Cmd+Space, Ctrl+Space, Option+Cmd+Space, Cmd+Tab.",
    },
    Entry {
        key: "hotkey.duplicate_reserved",
        en: "This combination is reserved by macOS and was not saved.",
        fa: "این ترکیب رزرو macOS است و ذخیره نشد.",
        ar: "هذا الاختصار محجوز لنظام macOS ولم يُحفظ.",
        zh: "该组合已被 macOS 保留，未保存。",
        note: "Settings General conflict message.",
    },
    Entry {
        key: "general.shortcut",
        en: "Global shortcut",
        fa: "شورتکات سراسری",
        ar: "الاختصار العام",
        zh: "全局快捷键",
        note: "Settings General row title.",
    },
    Entry {
        key: "general.run_welcome",
        en: "Run welcome again",
        fa: "اجرای دوبارهٔ خوش‌آمدگویی",
        ar: "تشغيل الترحيب مجددًا",
        zh: "再次运行欢迎引导",
        note: "Settings General button.",
    },
    Entry {
        key: "general.run_welcome_note",
        en: "Reopens the four-step onboarding window (voice languages, shortcut, review).",
        fa: "پنجرهٔ چهارقدمی خوش‌آمدگویی را دوباره باز می‌کند (زبان‌های صدا، شورتکات، مرور).",
        ar: "يعيد فتح نافذة الترحيب الرباعية (لغات الصوت، الاختصار، المراجعة).",
        zh: "重新打开四步欢迎窗口（语音语言、快捷键、确认）。",
        note: "Explains the rerun action.",
    },
    Entry {
        key: "onboarding.window_title",
        en: "AlterC — Welcome",
        fa: "AlterC — خوش آمدید",
        ar: "AlterC — مرحبًا",
        zh: "AlterC — 欢迎",
        note: "Onboarding window title.",
    },
    Entry {
        key: "onboarding.cap_voice",
        en: "On-device voice with TinyASR",
        fa: "صدای روی دستگاه با TinyASR",
        ar: "صوت على الجهاز بـ TinyASR",
        zh: "使用 TinyASR 的本机语音",
        note: "Welcome capability 1.",
    },
    Entry {
        key: "onboarding.cap_recipes",
        en: "Recipes and deterministic workflows",
        fa: "دستورها و گردش‌کارهای قطعی",
        ar: "الوصفات ومسارات العمل الحتمية",
        zh: "配方与确定性工作流",
        note: "Welcome capability 2.",
    },
    Entry {
        key: "onboarding.cap_actions",
        en: "OCR and Accessibility actions",
        fa: "اکشن‌های OCR و دسترس‌پذیری",
        ar: "إجراءات OCR وإمكانية الوصول",
        zh: "OCR 与辅助功能操作",
        note: "Welcome capability 3.",
    },
    Entry {
        key: "onboarding.cap_byok",
        en: "Optional BYOK planner and MCP",
        fa: "پلنر اختیاری BYOK و MCP",
        ar: "مخطّط BYOK اختياري وMCP",
        zh: "可选 BYOK 规划器与 MCP",
        note: "Welcome capability 4.",
    },
    Entry {
        key: "onboarding.bundle_summary",
        en: "Kit {kit} + packs {packs} = {total}",
        fa: "کیت {kit} + بسته‌ها {packs} = {total}",
        ar: "الحزمة {kit} + الحزم {packs} = {total}",
        zh: "套件 {kit} + 语言包 {packs} = {total}",
        note: "Live download size summary; MB/digits stay LTR.",
    },
    Entry {
        key: "onboarding.voice_installed",
        en: "Installed ✓ · Ready languages: {languages}",
        fa: "نصب شد ✓ · زبان‌های آماده: {languages}",
        ar: "تم التثبيت ✓ · اللغات الجاهزة: {languages}",
        zh: "已安装 ✓ · 就绪语言：{languages}",
        note: "Voice step complete; shown in place of Skip/Download.",
    },
    Entry {
        key: "onboarding.voice_not_installed",
        en: "Voice not installed — you can install TinyASR later from Settings → Voice.",
        fa: "صدا نصب نیست — بعداً می‌توانی TinyASR را از بخش «صدا» در تنظیمات نصب کنی.",
        ar: "الصوت غير مثبّت — يمكنك تثبيت TinyASR لاحقًا من قسم «الصوت» في الإعدادات.",
        zh: "语音未安装——之后可以在设置 → 语音安装 TinyASR。",
        note: "Shown after Skip for now.",
    },
    Entry {
        key: "onboarding.shortcut_current",
        en: "Current shortcut: {shortcut}",
        fa: "شورتکات فعلی: {shortcut}",
        ar: "الاختصار الحالي: {shortcut}",
        zh: "当前快捷键：{shortcut}",
        note: "{shortcut} uses key symbols and stays LTR isolated.",
    },
    Entry {
        key: "onboarding.shortcut_none",
        en: "No shortcut set",
        fa: "شورتکاتی تنظیم نشده",
        ar: "لم يُضبط أي اختصار",
        zh: "尚未设置快捷键",
        note: "Empty shortcut state.",
    },
    Entry {
        key: "onboarding.shortcut_skipped",
        en: "Skipped — no global shortcut",
        fa: "رد شد — بدون شورتکات سراسری",
        ar: "تم التخطي — بلا اختصار عام",
        zh: "已跳过——未设置全局快捷键",
        note: "Shortcut skipped state.",
    },
    Entry {
        key: "onboarding.recording",
        en: "Press a key combination…",
        fa: "یک ترکیب کلید بزن…",
        ar: "اضغط تركيبة مفاتيح…",
        zh: "请按下组合键…",
        note: "Shortcut capture placeholder.",
    },
    Entry {
        key: "onboarding.voice_line_installed",
        en: "Voice: installed ({languages})",
        fa: "صدا: نصب‌شده ({languages})",
        ar: "الصوت: مثبّت ({languages})",
        zh: "语音：已安装（{languages}）",
        note: "Done summary line.",
    },
    Entry {
        key: "onboarding.voice_line_skipped",
        en: "Voice: skipped — not installed",
        fa: "صدا: رد شد — نصب نشده",
        ar: "الصوت: تم التخطي — غير مثبّت",
        zh: "语音：已跳过——未安装",
        note: "Done summary line.",
    },
    Entry {
        key: "onboarding.shortcut_line",
        en: "Shortcut: {shortcut}",
        fa: "شورتکات: {shortcut}",
        ar: "الاختصار: {shortcut}",
        zh: "快捷键：{shortcut}",
        note: "Done summary line.",
    },
    Entry {
        key: "onboarding.shortcut_line_skipped",
        en: "Shortcut: skipped",
        fa: "شورتکات: رد شد",
        ar: "الاختصار: تم التخطي",
        zh: "快捷键：已跳过",
        note: "Done summary line.",
    },
    Entry {
        key: "onboarding.permissions_hint",
        en: "You can grant Screen Recording and Accessibility later in Settings → Permissions.",
        fa: "دسترسی Screen Recording و Accessibility را بعداً در بخش «دسترسی‌ها» در تنظیمات بده.",
        ar: "يمكنك منح تسجيل الشاشة وإمكانية الوصول لاحقًا من قسم «الأذونات» في الإعدادات.",
        zh: "之后可在设置 → 权限中授予屏幕录制与辅助功能。",
        note: "Done step hint.",
    },
    Entry {
        key: "onboarding.welcome_notice",
        en: "Welcome to AlterC — press {shortcut} or type a command.",
        fa: "به AlterC خوش آمدی — {shortcut} را بزن یا یک فرمان تایپ کن.",
        ar: "مرحبًا بك في AlterC — اضغط {shortcut} أو اكتب أمرًا.",
        zh: "欢迎使用 AlterC——按 {shortcut} 或输入命令。",
        note: "Dock notice after Done; {shortcut} replaces the actual key display.",
    },
    Entry {
        key: "onboarding.welcome_notice_no_shortcut",
        en: "Welcome to AlterC — type a command.",
        fa: "به AlterC خوش آمدی — یک فرمان تایپ کن.",
        ar: "مرحبًا بك في AlterC — اكتب أمرًا.",
        zh: "欢迎使用 AlterC——输入命令。",
        note: "Dock notice after Done when the shortcut was skipped.",
    },
    Entry {
        key: "general.shortcut_not_set",
        en: "Not set",
        fa: "تنظیم نشده",
        ar: "غير مضبوط",
        zh: "未设置",
        note: "Settings General shortcut status.",
    },
    Entry {
        key: "general.record_shortcut",
        en: "Record shortcut",
        fa: "ضبط شورتکات",
        ar: "تسجيل الاختصار",
        zh: "录制快捷键",
        note: "Settings General capture button.",
    },
    Entry {
        key: "general.clear_shortcut",
        en: "Clear",
        fa: "پاک کردن",
        ar: "مسح",
        zh: "清除",
        note: "Settings General clear shortcut button.",
    },
    Entry {
        key: "general.recording_shortcut",
        en: "Press a key combination…",
        fa: "یک ترکیب کلید بزن…",
        ar: "اضغط تركيبة مفاتيح…",
        zh: "请按下组合键…",
        note: "Capture message in Settings.",
    },
    Entry {
        key: "onboarding.custom_shortcut",
        en: "Or record your own shortcut",
        fa: "یا شورتکات خودت را ضبط کن",
        ar: "أو سجّل اختصارك الخاص",
        zh: "或录制你自己的快捷键",
        note: "Shortcut step custom capture label.",
    },
    Entry {
        key: "onboarding.custom_shortcut_hint",
        en: "Click the field, then press a combination with at least one modifier key.",
        fa: "روی کادر کلیک کن، بعد ترکیبی با حداقل یک کلید مادیفایر بزن.",
        ar: "اضغط الحقل ثم اضغط تركيبة تتضمّن مفتاح تعديل واحدًا على الأقل.",
        zh: "点击输入框，然后按下至少包含一个修饰键的组合。",
        note: "Shortcut step custom capture helper.",
    },
    Entry {
        key: "onboarding.recording_hint",
        en: "Esc cancels",
        fa: "برای لغو Esc را بزن",
        ar: "اضغط Esc للإلغاء",
        zh: "按 Esc 取消",
        note: "Shown while listening for a shortcut.",
    },
    Entry {
        key: "onboarding.selected",
        en: "Selected",
        fa: "انتخاب‌شده",
        ar: "محدد",
        zh: "已选择",
        note: "Shortcut suggestion card selected badge.",
    },
    Entry {
        key: "history.meta",
        en: "{time} · {tools} tools · {steps} planner steps",
        fa: "زمان {time} · {tools} ابزار · {steps} مرحلهٔ پلنر",
        ar: "الوقت {time} · {tools} أدوات · {steps} خطوات مخطط",
        zh: "用时 {time} · {tools} 个工具 · {steps} 个规划步骤",
        note: "History entry meta line. Values stay LTR isolated.",
    },
    Entry {
        key: "history.more_lines",
        en: "… {n} more log lines are stored in history.json.",
        fa: "… {n} خط لاگ دیگر در history.json ذخیره شده است.",
        ar: "… {n} سطر سجل إضافية محفوظة في history.json.",
        zh: "… 另有 {n} 行日志保存在 history.json 中。",
        note: "History entry truncation note.",
    },
    Entry {
        key: "general.shortcut_help",
        en: "Press Record, then press a combination that includes at least one modifier. Esc cancels.",
        fa: "ضبط را بزن، بعد ترکیبی با حداقل یک مادیفایر فشار بده. برای لغو Esc را بزن.",
        ar: "اضغط تسجيل ثم اضغط تركيبة تتضمّن مفتاح تعديل واحدًا على الأقل. اضغط Esc للإلغاء.",
        zh: "点“录制”，然后按下至少包含一个修饰键的组合；按 Esc 取消。",
        note: "Settings General shortcut capture helper.",
    },
    Entry {
        key: "general.current_shortcut",
        en: "Current shortcut",
        fa: "شورتکات فعلی",
        ar: "الاختصار الحالي",
        zh: "当前快捷键",
        note: "Label above the keycap display in Settings.",
    },
];

/// Lookup a key in the catalog.
pub fn get(key: &str) -> Option<Entry> {
    ENTRIES.iter().copied().find(|entry| entry.key == key)
}

/// Checked lookup: missing keys are a test failure and a logged runtime error.
pub fn lookup_checked(key: &str) -> Result<&'static str, String> {
    get(key)
        .map(|entry| entry.en)
        .ok_or_else(|| format!("missing string catalog key: {key}"))
}

pub fn t(key: &str, lang: Lang) -> &'static str {
    match get(key) {
        Some(entry) => entry.text(lang),
        None => {
            eprintln!("catalog: missing key `{key}`");
            "⚠ missing string"
        }
    }
}

pub fn glossary(key: &str) -> Option<GlossaryTerm> {
    GLOSSARY.iter().copied().find(|term| term.key == key)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_key_has_four_translations_and_a_translator_note() {
        let mut keys = BTreeSet::new();
        for entry in ENTRIES {
            assert!(keys.insert(entry.key), "duplicate key {}", entry.key);
            assert!(!entry.en.trim().is_empty(), "{} en", entry.key);
            assert!(!entry.fa.trim().is_empty(), "{} fa", entry.key);
            assert!(!entry.ar.trim().is_empty(), "{} ar", entry.key);
            assert!(!entry.zh.trim().is_empty(), "{} zh", entry.key);
            assert!(!entry.note.trim().is_empty(), "{} note", entry.key);
            for lang in [Lang::En, Lang::Fa, Lang::Ar, Lang::Zh] {
                assert_eq!(entry.text(lang), t(entry.key, lang));
            }
        }
    }

    #[test]
    fn missing_key_is_reported_by_the_checked_lookup() {
        assert!(get("does.not.exist").is_none());
        let err = lookup_checked("does.not.exist").unwrap_err();
        assert!(err.contains("does.not.exist"));
        assert!(lookup_checked("copy.close").is_ok());
        // Any key referenced by a test-critical surface must resolve.
        for key in [
            "copy.working",
            "copy.capture_text",
            "menu.capture_tooltip",
            "copy.report_title",
            "copy.close",
            "confirm.confirm_run",
            "confirm.cancel",
            "section.models",
            "section.recipes",
            "section.about",
            "action.open_settings",
            "notice.no_planner",
            "onboarding.open_alterc",
            "hotkey.reserved_conflict",
        ] {
            assert!(get(key).is_some(), "missing required key {key}");
        }
    }

    #[test]
    fn glossary_is_consistent_with_section_labels_and_notifications() {
        let models = glossary("models").unwrap();
        let recipes = glossary("recipes").unwrap();
        for lang in [Lang::En, Lang::Fa, Lang::Ar, Lang::Zh] {
            assert_eq!(t("section.models", lang), models.text(lang));
            assert_eq!(t("section.recipes", lang), recipes.text(lang));
        }
        // Section copy no longer uses "Providers" in English.
        assert!(
            !ENTRIES
                .iter()
                .any(|entry| entry.key.starts_with("section.") && entry.en.contains("Providers"))
        );
        // Pending confirmation uses real button labels and section name.
        let en = t("pending.confirm", Lang::En);
        assert!(en.contains("Confirm & run"));
        assert!(en.contains("Cancel"));
        assert!(en.contains("Settings → Recipes"));
        let fa = t("pending.confirm", Lang::Fa);
        assert!(fa.contains("«تأیید و اجرا»"));
        assert!(fa.contains("«انصراف»"));
        assert!(fa.contains("تنظیمات → دستورها"));
        assert!(!fa.contains("Cancel کنید"));
        assert!(!fa.contains("Settings"));
    }
}
