# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** 是 AlterMode 为 macOS 打造的本地优先指令层。按下快捷键、输入文字或说话，AlterC 会把它变成 Mac 上经过验证的操作——从打开系统设置面板、切换浅色/深色外观，到用你自己的 AI 提供商规划日常任务。

由 [AlterMode](https://altermode.xyz) 打造，基于 AGPL-3.0-or-later 的自由软件。

![AlterC dock 中的命令 “set volume to 25%” 与经过验证的报告卡片](docs/assets/screenshots/hero-zh.png)

## 它做什么

Mac 自动化通常要么靠记住一堆快捷键，要么靠一个盲目点击的助手。AlterC 站在两者之间：一个悬浮的墨色 dock 接收来自键盘、语音或屏幕截图的指令；能本地完成的工作流会执行并验证真实结果，其余交给由你控制的规划模型。没有经过验证的操作不会显示为“已完成”。

- **随处唤出。** 全局快捷键在当前屏幕打开墨色 dock；直接输入、粘贴或使用麦克风。
- **本机语音。** TinyASR 语言包在本机运行，每次录音自动检测语言，新的语音指令会自动执行；只有当输入框已有草稿时，转写才会追加到草稿并等待你编辑和发送。可选使用 آوا/tiny-ava 朗读最终报告。
- **经过验证的本地工作流。** 浅色/深色外观、系统设置面板、打开或聚焦应用、音量调整以及内置 Docs Pack 都在本机执行，早于任何模型或网络调用；检查失败会显示真实错误。
- **带上你自己的模型。** 添加 OpenAI 兼容或 Anthropic 密钥（保存在 macOS 钥匙串），或启用本地 Ollama。追问会保留最近六轮已接受的对话作为上下文，任务运行期间发送的消息会作为下一步的引导指令排队。成功的任务可以变成需要你确认后才会执行的学习配方。
- **从屏幕取字。** 框选一块区域，OCR 文本会附加到下一条提示里。
- **可选的 agent 桥接。** stdio MCP 服务器让 agent 框架调用 AlterC 的本地工作流和工具；在设置中启用前保持关闭。
- **本地优先。** 无遥测、不上传、无自动更新端点。界面支持英语、波斯语、阿拉伯语、中文及 RTL/LTR、明暗主题、键盘导航和 Reduce Motion。

## 下载与安装

需要 Apple silicon Mac（arm64）并运行 macOS 13 Ventura 或更高版本。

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
3. 首次启动：公开构建尚未公证，macOS Gatekeeper 可能拦截。进入 **System Settings → Privacy & Security → Open Anyway**，或右键 `AlterC.app` 选择 **Open**。Homebrew 安装通常不带浏览器的隔离标记；如果 Homebrew 安装仍被拦截，点一次 Open Anyway，或用 `brew install --cask --no-quarantine alterc` 重新安装。从 1.0.3 起，各版本共用同一稳定签名身份，后续更新会保留权限；从 1.0.0–1.0.2 升级可能需要最后再授权一次，或输入一次钥匙串 **Allow**。
4. 按四步引导操作：选择要下载的语音语言（可跳过）、录制全局快捷键（建议 ⌃⌥C），然后打开 AlterC。之后可在 `Settings → General → Run welcome again` 重新运行。
5. 在 **Settings → Permissions** 中按需授予屏幕录制、辅助功能和麦克风权限。屏幕录制权限需要点击 **Relaunch AlterC** 后才生效；部分工作流还会请求自动化权限。

开始使用不需要账号或 API 密钥。本地命令和工作流可以离线运行——试试 `help`、`dark mode` 或 `recipe list`。语音包和可选模型只在你点击 Install 后才会下载。

## 文档

完整指南、参考和故障排查在 **[AlterC Wiki](https://github.com/AlterMode/alterc/wiki)**（目前为英文，后续添加翻译）：

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — 安装、首次引导、权限
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock、语音输入、任务与报告
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — 八个设置分区
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR 语言包、语言检测、朗读
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama、云端密钥、模型要求
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — 本地命令、Docs Pack、学习配方
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — 可选的 stdio MCP 服务器
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — 保存了什么、存在哪里、如何卸载
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — 命令、快捷键、限制
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) 与 [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## 面向开发者

构建、测试、UI 审计、打包、签名和发布流程见 [DEVELOPMENT.md](DEVELOPMENT.md)；贡献规则见 [CONTRIBUTING.md](CONTRIBUTING.md)，安全问题见 [SECURITY.md](SECURITY.md)，macOS sidecar 的 agent skill 见 [SKILL.md](SKILL.md)。

## 许可证

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode。基于 **AGPL-3.0-or-later** 发布，见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。第三方组件保留各自许可证（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）。每个二进制版本都附带同一标签的对应源码包。
