# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** 是 [AlterMode](https://altermode.xyz) 的第一款产品：本地优先（local-first）的桌面命令层，支持键盘、语音和自然语言规划，并可通过可选 MCP 服务器为 agent harness 提供能力。工作室网站是 [altermode.xyz](https://altermode.xyz)，其源码位于私有仓库 [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz)。

AlterC 目前处于 private preview。先支持 macOS，之后支持 Windows 和 Linux。

## 当前仓库内容（v0.2.4）

| 部分 | 状态 |
|---|---|
| `apps/alterc-desktop` | 基于 Freya 0.5.4 的 macOS 应用：纸张与墨水风格的浮动面板（Vazirmatn 与 Instrument Sans）、智能多行输入框与轮换提示、迷你模式、多语言界面（EN/FA/AR/ZH）、多密钥管理、自主 agent 循环、语音与 MCP |
| `apps/alterc-desktop/swift/alterc_system.swift` | 权限状态、Apple Speech 转录、云转录用 WAV 录音 |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | stdio MCP 服务器；在 Settings 中开启前拒绝请求 |
| `crates/core` | 配置、模式、命令解析、recipe、文本方向；14 个测试 |
| `crates/llm` | OpenAI 兼容 Chat Completions 与 Anthropic Messages 客户端、工具调用和音频转录；5 个测试 |
| `scripts/` — `ui-scan`、`ui-act`、`ui-ax`、`ui-app` | macOS 工具 v1.2.0：Apple Vision OCR、5.2 MB Core ML 检测器、脚本输入、AX、生命周期 |
| `apps/alterc-desktop/assets/fonts`、`vendor/freya-core`、`vendor/freya-edit` | 内置 Vazirmatn 与 Instrument Sans（SIL OFL 1.1）；修补过的 Freya 0.5.4（RTL bidi 基础方向与输入修复） |
| `scripts/voice_worker.py`、`docs/LICENSING.md` | 语音模型目录（Shenava Koochik、Whisper Small、Nemotron Farsi）的后台安装/转录程序，不内置权重；许可证方案 |
| `docs/CHECKLIST-v0.2.md`、`docs/ROADMAP.md`、`docs/MODELS.md` | 任务清单、路线图、模型与许可证说明 |
| 网站源码 | 私有仓库 [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) |

## 构建 macOS 应用

需要 Apple silicon、Xcode Command Line Tools、Rust stable、ImageMagick（`magick`），并先运行一次 sidecar 安装。

```bash
./scripts/install.sh

cargo test -p alterc-core -p alterc-llm
cargo run -p alterc-desktop --bin alterc-desktop

apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

打包脚本编译 `alterc-desktop` 和 `alterc-mcp`、用 `swiftc` 编译 `alterc-system`、复制四个 sidecar 和检测器、生成图标、写入 `Info.plist`（`xyz.altermode.alterc`，包含麦克风和语音权限说明），并做 ad-hoc 签名。尚未 Developer ID 签名或 notarize。M1 8 GB 热缓存下 release 编译约 1m03s，产物约 34 MB `.app` 和 16 MB zip（`dist/AlterC-0.2.4-macos-arm64.zip`）。

## 使用 v0.2.4

v0.2.4 更新：
- 主窗口改为无边框、无外边距、无投影的单一实色墨色 dock（圆角胶囊）；Settings 改为无边框、无阴影的色调分区；移除散落的旧阴影和卡片描边。
- 新增 آوا / tiny-ava v2 文字转语音模型（约 49MB，Persian + English，3 个声音），在 Voice 页的 SPEECH OUTPUT 列表安装/启用/移除；用 Use 开启后，完成的报告会本地朗读（波斯语 Parisa、英语 Maya）。
- 修复 RTL 光标绘制位置（输入、删除、移动光标时字符不再错位跳动）；继续保留非拉丁键盘布局下 Cmd/Ctrl 快捷键的物理键映射修复。

v0.2.3 更新：
- UI 改为单张纸面板 + 柔和阴影，去掉零散硬阴影和 Voice/Model 选择胶囊；选择器改为墨色分段控件；Permissions 页加入 Grant Screen Recording / Grant Accessibility（应用进程内请求 TCC、打开正确设置页、回到前台自动刷新，屏幕录制需重启）。
- Models 页支持本地 Ollama（自动列出已安装模型，免密钥，仅本地模型显示服务地址）和云端 API 密钥管理。
- Voice 页改为语音模型列表：Automatic、Apple Speech、Cloud、Shenava Koochik (~460 MB)、Whisper Small (~481 MB)、Nemotron Farsi (~2.5 GB)，可在设置内安装 / 使用 / 移除，无需端口或地址。
- 修复非拉丁键盘布局下 Cmd/Ctrl 快捷键被当作字符插入的问题（Cmd+A/C/V/X/Z 现在按物理键工作）。

v0.2.2 更新：
- 新视觉：暖纸、墨水、单一朱红信号色，2px 硬阴影与 squircle；深色使用独立的暖墨色板。
- 字体：波斯语/阿拉伯语 Vazirmatn，拉丁文 Instrument Sans；修补 Freya 为 RTL 文本设置 Skia bidi 基础方向、交换 RTL 左右方向键，并修复 macOS 点击后第一次 Backspace 失效的问题。
- 输入框默认只占几个词，输入时逐行长成多行文本域；占位提示每几秒淡入轮换（System 模式混播波斯语、英语、阿拉伯语、中文，选定语言后固定）。界面支持 EN/FA/AR/ZH，波斯语界面镜像布局。
- 任务开始后自动缩到可拖动的迷你胶囊（角落可选，拖动位置会保存）；任务结束自动展开显示 Report，Activity 日志默认收起。
- Providers 改为按名称列出 + Add 对话框；每个 provider 可保存多个带标题的密钥，列表提供 Use / Test / Remove。
- 语音新增 Nemotron Farsi 与本地模型目录思路；v0.2.3 起改为设置内的语音模型列表（Shenava / Whisper / Nemotron Farsi）并支持安装与移除，详见 `docs/LICENSING.md`。

### 面板
- 屏幕上方居中的小型无边框浮动面板；拖动左侧独立 logo 块移动位置。
- 空闲时只显示 logo、单行输入框、麦克风/发送、屏幕选取和设置。开始输入后宽度扩展到 800px，输入框最多到六行。
- Enter 发送，Shift+Enter 换行。波斯语/阿拉伯语根据首个强字符自动右对齐（RTL），拉丁文本保持左对齐。
- 输入框尾部按钮：空 = 麦克风，有文字 = 发送，运行中 = Stop。
- 激活时显示第二行：Voice 与 Model 下拉菜单，以及选取屏幕区域后的 context 标签。

### 本地命令（无需模型）
`help`、`about`、`scan <app>`（默认 Finder）、`open <url>`、`recipe list`、`recipe <name>`、`mode <...>` 在本地执行。配置了带密钥的 planner 后，所有文本（包括以 `open` 或 `scan` 开头的自然语言）都会交给模型；本地解析仅作为无密钥时的回退。

### 自主 planner 与 Provider
Settings → Models & Providers 提供六个可编辑预设：OpenAI、OpenRouter、OpenCode（`https://opencode.ai/inference/openai/v1`）、CommandCode（`https://api.commandcode.ai/provider/v1`，带 `CommandCode-Session-Id`）、Anthropic（`https://api.anthropic.com`）和 Custom（OpenAI 兼容）。每个 provider 的 base URL 和 model 都可改，其中一个设为活跃 planner。API 密钥只存 macOS Keychain（service `xyz.altermode.alterc`，account 为 provider id）；配置文件在 `~/Library/Application Support/AlterC/config.json`，不含密钥。Test connection 会发一次真实请求。

自由文本会启动 **自主** 循环：planner 无需逐步确认直接调用工具，直到完成、点击 Stop 或达到 12 步上限。工具包括 `scan_window`、`ax_windows`、`app_launch`、`click_text`、`type_text`、`press_key`、`wait_text`、`open_url`、`list_recipes`。Stop 在当前 HTTP 请求或工具结束后生效；权限错误会终止运行并显示在日志。

### 语音
- Settings → Voice：引擎 Auto / Apple Speech / Cloud transcription；语言 Auto / فارسی / en-US；独立转录 provider；云端模型默认 `whisper-1`。
- 点击麦克风说话，停顿后结束；转录文本进入输入框，不会自动发送。再次点击可取消。
- 此 macOS 的 Apple Speech 支持英语 en-US（on-device），但不支持 fa-IR。Auto 仅在语言受支持时使用 Apple Speech，不会悄悄把音频发到 planner provider。明确选择 Cloud transcription 后，才用 `alterc-system record` 录制 16 kHz WAV，并调用所选转录 provider 的 `POST {base}/audio/transcriptions`（使用它自己的 Keychain 密钥和云端模型）。请在 Settings → Voice 选择支持音频的 OpenAI 兼容 provider（例如 OpenAI + `whisper-1`）；CommandCode 没有转录 endpoint。
- 首次使用会请求 Microphone 与 Speech Recognition 权限。Settings → Permissions & Safety 显示实时状态并可打开对应系统设置。

### 屏幕区域 context
准星按钮调用 `screencapture -i` 选择屏幕区域，再用 `ui-scan --image --no-detect` OCR 文本并附加到下一次 prompt。需要为 AlterC 授予 Screen Recording 权限。

### Settings 窗口
由齿轮打开（单实例），包含七个部分：General（System/Light/Dark、LaunchAgent 开机启动、输入框说明）、Models & Providers、Voice、Permissions & Safety（自主模式说明）、Agents & MCP、History & Privacy、About。没有无效开关或重复控件。

### MCP
`AlterC.app/Contents/MacOS/alterc-mcp` 通过 stdio JSON-RPC 提供服务；在 Settings → Agents & MCP 开启前拒绝所有请求。工具与 sidecar 对应：`scan_window`、`ax_windows`、`app_launch`、`click_text`、`type_text`、`press_key`、`wait_text`、`open_url`、`list_recipes`。Settings 提供可复制的 `mcpServers` JSON，不开放任何网络端口。

## 限制

- v0.2 仅支持 macOS arm64，ad-hoc 签名，未 notarize。
- 在 bundle 内使用 `scan`、`click_text` 和区域选择前，需要为 AlterC 开启 Screen Recording 和 Accessibility 权限。
- 自主模式会真实点击和输入且不逐步确认；请盯着屏幕并随时准备按 Stop。
- planner 模型必须支持 tool calling；纯文本模型可以聊天但无法控制 OS。
- 不捆绑语音/TTS 模型；Apple Speech 不支持 fa-IR，波斯语语音需要 OpenAI 兼容 provider 的云端转录。
- TinyASR（GPL-3.0-or-later）未捆绑或链接；可选下载 UI 的决定仍开放，记录在 `docs/ROADMAP.md`。

## 许可证

第一方代码和文档采用 **AlterC Restricted Commercial License 1.0（ACRCL-1.0，见 `LICENSE`）**，是 LERCL-1.0 的新名称续版。它是 source-available 许可证，不是 OSI 认可的开源许可证：允许带署名的非商业使用、修改和分享，商业用途保留给 Morteza Bahmani（@mortezabahmani）。公开发布时的最终许可证（例如 FSL-1.1-MIT 或 MIT）仍未决定。Freya（MIT）、Skia（BSD-3-Clause）、Rocuronium 权重（Apache-2.0）等第三方组件遵循各自许可证。
