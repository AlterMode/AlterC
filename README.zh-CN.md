# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** 是面向 macOS 的本地优先指令层与交互式桌面助手。按下快捷键、输入或说话，AlterC 会把请求变成 Mac 上经过验证的操作——从确定性的本地工作流，到与你自己的 AI 提供商进行的多步骤会话。

由 [AlterMode](https://altermode.xyz) 打造，基于 AGPL-3.0-or-later 的自由软件。

![AlterC dock 中的命令 “set volume to 60%” 与经过验证的报告卡片](docs/assets/screenshots/hero-zh.png)

## 它做什么

Mac 自动化通常要么靠记住一堆快捷键，要么靠一个盲目点击的助手。AlterC 站在两者之间：悬浮的墨色 dock 接收来自键盘、语音或屏幕截图的指令；本地规则和工作流在可能时执行并验证真实结果，其余任务则变成由你控制的规划模型参与的交互会话。没有经过验证的操作不会显示为“已完成”。

- **随处唤出。** 全局快捷键在当前屏幕打开墨色 dock；直接输入、粘贴或使用麦克风。
- **交互式会话，而非一次性提示。** 追问保留最近六轮已接受的对话作为上下文，任务运行期间发送的消息会引导下一步。自适应预算在软限制或无进展轮次时暂停并等待明确的 **Continue**，且绝不突破硬上限；等待器可在本机等待窗口、元素、前台应用、区域、计时器或快捷键条件，不会调用规划模型。
- **演示示教，然后验证。** Settings → Skills 在应用进程内录制点击、按键和应用切换，并补充辅助功能元数据，绝不保存安全字段字符或截图。演示会编译成 **Draft** 技能；只有独立 **Test & verify** 且全部证据通过才提升为 **Verified**。历史记录提供 **Run again** 和 **Teach from this**。
- **本机语音，可选免手操作。** TinyASR 语言包在本机运行，每次录音自动检测语言，新的语音指令会自动执行；追加到已有草稿的转写会等待你编辑和发送。可选的 **Hands-free sessions** 只在 Listening 时打开麦克风，Waiting 时保持关闭且不调用规划模型；可选朗读使用 آوا/tiny-ava 声音。
- **经过验证的本地工作流与原生提醒。** 外观、设置面板、打开或聚焦应用、音量以及内置 Docs Pack 都在任何模型或网络调用之前运行。确定性规则无需模型或下载即可处理英语、波斯语、阿拉伯语和中文的无参数设置/外观意图。“20 分钟后提醒我给 Ali 打电话”之类的请求会通过 EventKit 在进程内创建原生提醒，不调用规划模型。
- **键入式与免手国际象棋。** 具体走法如 `e2 to e4` 或 `e2 到 e4` 会启动 Chess 并执行一次校准后的走法，不使用麦克风也不调用规划模型；只说下棋没有走法时会显示校准状态而不是猜测。免手会话仍为可选。运行一次 `AlterC --calibrate-chess <x> <y> <w> <h>` 校准棋盘。
- **自带模型或使用 Ollama。** 添加 OpenAI 兼容或 Anthropic 密钥（保存在 macOS 钥匙串），或启用本地 Ollama。提供商调优支持 token 上限、推理强度、温度和额外 body 字段；token 用量会写入日志。只有同时启用 `privacy.share_screenshots` 与提供商的视觉设置且工具明确请求时才会共享截图。
- **权限医生与进程内自动化。** 辅助功能、菜单操作、输入、麦克风、截图和演示示教都在 AlterC.app 内运行；发布包不携带辅助二进制或模型权重。Settings → Permissions 显示应用包/签名身份、重复副本和 ad-hoc 警告、Screen Recording、Accessibility、Microphone、Input Monitoring 和 Reminders 的实时探针，以及只针对 AlterC 自身 bundle id 的逐服务重置按钮。
- **可选 agent 桥接。** stdio MCP 服务器提供本地工作流、URL 和配方工具；旧 sidecar 工具仅在 `ALTERC_LEGACY_UI=1` 时显示。在 Settings 启用前保持关闭。
- **本地优先。** 无遥测、不上传、无应用内自动更新端点。界面支持英语、波斯语、阿拉伯语、中文及 RTL/LTR、明暗主题、键盘导航和 Reduce Motion。

## 下载与安装

需要 Apple silicon Mac（arm64）并运行 macOS 14 Sonoma 或更高版本。

**Homebrew：**

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # Homebrew 7+ 第三方 tap 信任确认
brew install --cask alterc
```

tap 仓库位于 [AlterMode/homebrew-alterc](https://github.com/AlterMode/homebrew-alterc)。也可以用一条命令安装：`brew install --cask AlterMode/alterc/alterc`。更新用 `brew upgrade --cask alterc`；卸载用 `brew uninstall --cask alterc`（`brew uninstall --zap --cask alterc` 还会删除配置、历史记录和已下载的语音模型）。

**从 GitHub Releases 下载 DMG 或 ZIP：**

1. 打开 [GitHub Releases](https://github.com/AlterMode/alterc/releases/latest)，下载最新的 **DMG**（`AlterC-<version>-macos-arm64.dmg`）或 ZIP。每个版本还附带 `SHA256SUMS-<version>.txt` 和对应源码包。
2. 打开 DMG，把 **AlterC** 拖进 Applications。
3. 首次启动：公开构建尚未公证，macOS Gatekeeper 可能拦截。进入 **System Settings → Privacy & Security → Open Anyway**，或右键 `AlterC.app` 选择 **Open**。Homebrew 安装通常不带浏览器的隔离标记；如果 Homebrew 安装仍被拦截，点一次 Open Anyway。从 1.0.3 起，各版本共用同一稳定签名身份，后续更新会保留权限；从 1.0.0–1.0.2 升级可能需要最后再授权一次，或输入一次钥匙串 **Allow**。
4. 按四步引导操作：选择要下载的语音语言（可跳过）、录制全局快捷键（建议 ⌃⌥C），然后打开 AlterC。之后可在 `Settings → General → Run welcome again` 重新运行。
5. 在 **Settings → Permissions** 中按需授予屏幕录制、辅助功能、麦克风、输入监控（Teach 模式）和提醒（原生提醒）权限。屏幕录制权限需要点击 **Relaunch AlterC** 后才生效；部分工作流还会请求自动化权限。该页面显示进程内探针，并可只针对 AlterC 自身的 bundle id 重置或重新授权单个服务。

开始使用不需要账号或 API 密钥。本地命令和工作流可以离线运行——试试 `help`、`dark mode` 或 `recipe list`。语音包和可选模型只在你点击 Install 后才会下载。

## 文档

完整指南、参考和故障排查在 **[AlterC Wiki](https://github.com/AlterMode/alterc/wiki)**（目前为英文，后续添加翻译）：

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — Homebrew 或 DMG 安装、首次引导、权限
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock、语音输入、任务、报告与暂停/继续
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — 九个设置分区
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR 语言包、语言检测、朗读与免手会话
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama、云端密钥、规划工具、预算与隐私门控
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — 本地规则、Docs Pack、提醒与配方
- [Skills & Teach](https://github.com/AlterMode/alterc/wiki/Skills-and-Teach) — 演示示教录制、Draft/Verified 技能、Test & verify
- [Sessions & Chess](https://github.com/AlterMode/alterc/wiki/Sessions-and-Chess) — 会话、等待器、免手语音、国际象棋校准
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — 可选的 stdio MCP 服务器及其默认工具
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — 保存了什么、存在哪里、如何卸载
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — 命令、快捷键、权限与限制
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) 与 [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## 面向开发者

构建、测试、打包、签名、发布流程、进程内 GUI 后端以及会话/技能说明见 [DEVELOPMENT.md](DEVELOPMENT.md)。贡献规则见 [CONTRIBUTING.md](CONTRIBUTING.md)，安全问题见 [SECURITY.md](SECURITY.md)。旧 sidecar 工具（仅用于 `ALTERC_LEGACY_UI=1` 调试）见 [SKILL.md](SKILL.md)。

## 许可证

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode。基于 **AGPL-3.0-or-later** 发布，见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。第三方组件保留各自许可证（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）。每个二进制版本都附带同一标签的对应源码包。
