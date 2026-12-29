# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** 是 [AlterMode](https://altermode.xyz) 的第一款产品：本地优先的桌面命令层，支持键盘、语音和自然语言规划，并可通过可选 MCP 服务器服务 agent harness。网站源码在私有仓库 [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz)。

AlterC 目前是 private preview。先支持 macOS，之后支持 Windows 和 Linux。

## 当前仓库内容（v0.2.6）

| 部分 | 状态 |
|---|---|
| `apps/alterc-desktop` | 基于 Freya 0.5.4 的 macOS 应用：无边框墨色 dock 面板（Vazirmatn + Instrument Sans）、自动增高的输入框与轮换提示、迷你模式、EN/FA/AR/ZH 界面、修复后的 RTL Settings、可选 Ollama、本地语音模型、流式自主 agent、MCP 开关 |
| `apps/alterc-desktop/swift/alterc_system.swift` | Swift 助手：权限状态、Apple Speech、录制 16 kHz WAV |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | stdio MCP 服务器，在 Settings 开启前拒绝请求 |
| `crates/core` | 配置、模式、命令解析、recipe、文本方向、摘要工具；16 个测试 |
| `crates/llm` | 流式与非流式 OpenAI 兼容 Chat Completions / Anthropic Messages、工具调用、云端转录、Ollama 模型列表；9 个测试 |
| `scripts/` — `ui-scan`、`ui-act`、`ui-ax`、`ui-app` | macOS sidecar v1.2.0：Apple Vision OCR、5.2 MB Core ML 检测器、脚本输入、AX、应用生命周期 |
| `apps/alterc-desktop/assets/fonts`、`vendor/freya-*` | 内置 Vazirmatn 与 Instrument Sans（SIL OFL 1.1）；修补过的 Freya 0.5.4（RTL bidi 基础方向、物理键 Cmd/Ctrl 快捷键、编辑修复） |
| `scripts/voice_worker.py` | 可选语音目录的内嵌 worker：Shenava Koochik、Whisper Large v3 Turbo、Whisper Small、Nemotron Farsi、آوا/tiny-ava；不内置权重 |
| `docs/CHECKLIST-v0.2.md`、`docs/ROADMAP.md`、`docs/MODELS.md`、`docs/LICENSING.md` | 清单、路线图、模型说明、许可证建议 |

## 构建 macOS 应用

```bash
./scripts/install.sh

cargo test --workspace
cargo run -p alterc-desktop --bin alterc-desktop

# 生成 dist/AlterC.app、zip 和 dmg
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app

# 将 DMG + ZIP 发布为 GitHub Release
apps/alterc-desktop/scripts/release_github.sh
```

`bundle_macos.sh` 会编译 Rust/Swift 二进制、复制 sidecar 与检测器、生成图标和 `Info.plist`，并生成 `dist/AlterC-<version>-macos-arm64.zip` 与 `.dmg`。签名优先级：`ALTERC_SIGN_IDENTITY` → Developer ID Application → Apple Development → ad-hoc。设置 `ALTERC_NOTARY_PROFILE`（`xcrun notarytool store-credentials` 配置的 profile）后会提交 notarize、staple 并校验。当前构建机没有 Developer ID identity，所以发布产物仍是 ad-hoc 签名；每次 ad-hoc 重建都会改变 CDHash，需要重新授予 Screen Recording / Accessibility。

## 使用 v0.2.6

### 面板

- 无边框、无外边距、无阴影的墨色圆角 dock 浮在屏幕上方中间；按住标志可拖动。
- 空闲时只显示 logo、紧凑输入框、麦克风/发送、选区和设置。输入框随输入逐行增高（最多显示 7 行）。
- 空输入框提示每几秒轮换（只有窗口聚焦且空闲时），不做淡入动画；System 模式混播波斯语、英语、阿拉伯语、中文，选定语言后固定。
- 波斯语/阿拉伯语自动 RTL 对齐；修补的 Freya 修正了 bidi 方向、RTL 左右方向键、点击后第一次 Backspace，以及 RTL 文本内的光标位置。
- **浮动面板只显示最终、可读的答案。** 中间说明、planner 步骤和工具输出不再出现在面板下方；它们随请求保存在本地历史中，只有在 Settings → 历史与日志 打开 **显示请求日志** 后才显示（默认关闭）。
- 发送后进入迷你可拖动胶囊；点击可展开查看实时流式状态行。完成后自动展开显示最终报告；失败时报告显示真实错误与权限修复提示。
- 界面 RTL 布局已重做：侧边栏、标题、内容、按钮按 RTL 镜像排列，文本全宽换行且内容区域可收缩，不再重叠；切换 Settings 分页会回到顶部。

### 本地命令与模型

`help`、`about`、`scan <app>`、`open <url>`、`recipe list`、`recipe <name>`、`mode <...>` 不需要模型。配置 planner 后所有文本都交给 planner。

Settings → 模型 的第一张卡片是 **Ollama (local)**，**默认关闭**：关闭时不会探测本机 Ollama，也不显示地址和端口。点击“启用”后才显示服务器地址（默认 `http://127.0.0.1:11434/v1`，可编辑）和 `/api/tags` 里的模型，用“使用”选定，无需 API key。关闭时也会清除活跃的 Ollama planner。

云 provider 通过 Add 添加密钥：OpenAI、OpenRouter、OpenCode、CommandCode、Anthropic、Custom。密钥只存入 macOS Keychain（`xyz.altermode.alterc`，account `<provider>::<key-id>`），配置文件只保存标题、URL、模型和末四位提示。

自主循环最多 18 步，planner 回复流式到达。工具：`scan_window`、`ax_windows`、`app_launch`、`click_text`、`type_text`、`press_key`、`wait_text`、`open_url`、`open_settings`、`set_appearance`、`list_recipes`。网络/超时/HTTP 408/429/5xx 自动重试三次并退避；不支持 streaming 的 provider 自动回退 JSON；首次 UI 工具前预检 Screen Recording / Accessibility，缺失时直接返回明确的 Grant 说明；复用 scan 得到的 window id，缓存重复 scan，并并行执行同一轮中的只读工具。`set_appearance` 通过 System Events 切换浅色/深色，缺少 Automation 权限时给出明确错误并退回到系统设置面板。

### 语音

- Settings → 语音 以列表管理模型（Install / Use / Remove），不暴露端口或 URL，安装也不会自动切换当前选择；已安装但未选中的模型会显示 **使用** 按钮。
- 语音转文字：Automatic、Apple Speech、Cloud，以及可下载的 **Whisper Large v3 Turbo**（约 464 MB，MIT，MLX 4-bit，支持波斯语、阿拉伯语、中文、英语等约 99 种语言；已用波斯语和英语音频验证）、**Shenava Koochik v1.0**（约 460 MB，Apache-2.0，波斯语）、**Whisper Small**（约 481 MB，MIT，修复了 `weights.npz` 下载 allow-list）、**Nemotron Farsi**（约 2.5 GB，Mehdi Allahyari；训练仓库 Apache-2.0，底层 NVIDIA 条款）。
- 语音输出：**آوا / tiny-ava v2**（约 49 MB，代码 Apache-2.0，权重 CC BY 4.0），用 Use/ON 开启后完成任务时通过 `afplay` 本地朗读报告。
- 口语语言选项：Auto、فارسی、English、العربية、中文。**Automatic** 优先选择最佳本地模型（多语言/自动用 Whisper Large v3 Turbo，波斯语界面用 Shenava，Whisper Small 作多语言后备），只有没有合适本地模型时才用 Apple Speech。旧版本即使装了 Shenava 也会把 auto 语音送给 Apple 的英语识别器，导致波斯语识别差。
- 转写完全本地/云端按所选模型执行：写入 16 kHz WAV，用 `uv run` 运行内嵌 `voice_worker.py`，读取 JSON 输出。模型权重下载到 `~/Library/Application Support/AlterC/models/<id>`，Remove 会删除目录。

### Settings

由齿轮打开（单实例，打开时隐藏主面板）。七个分页：通用、模型、语音、权限与安全、代理与 MCP、历史与日志、关于。**历史与日志** 保存请求、最终回复、PLAN 文本、planner 每步耗时和工具耗时；**显示请求日志** 默认关闭，打开后按请求显示完整步骤日志与计时指标。权限页的 Grant 按钮直接调用 macOS TCC API 并打开对应设置面板；状态在回到应用时刷新，Screen Recording 需要按“重启 AlterC”。

MCP 服务器 `alterc-mcp` 通过 stdio 运行；在 Settings → 代理与 MCP 打开前拒绝请求，不开放网络端口。

## 限制

- v0.2.6 仅支持 macOS arm64。当前产物是 ad-hoc 签名且未 notarize（构建机没有 Developer ID）。设置 `ALTERC_SIGN_IDENTITY` 与 `ALTERC_NOTARY_PROFILE` 即可使用稳定签名与 notarize。
- 在 bundle 内使用 `scan`、`click_text`、选区前需要给 AlterC 授予 Screen Recording 与 Accessibility。
- 自主模式会真实点击和输入且不逐步确认；请看着屏幕并随时按 Stop。
- planner 模型必须支持 tool calling。
- 不内置任何语音/TTS 权重。波斯语/阿拉伯语/中文/英语推荐下载 **Whisper Large v3 Turbo**（MIT，约 464 MB），波斯语轻量选择 **Shenava Koochik**（Apache-2.0）。Qwen3-ASR 0.6B（Apache-2.0）是强有力的候选，记录在 `docs/MODELS.md`，尚未接入目录。
- TinyASR（GPL-3.0-or-later）未捆绑或链接；详见 `docs/LICENSING.md`。

## 许可证

第一方代码和文档采用 **AlterC Restricted Commercial License 1.0（ACRCL-1.0，见 `LICENSE`）**：允许带署名的非商业使用、修改和分享，商业用途保留给 Morteza Bahmani（@mortezabahmani）。最终公开发布许可证（例如 FSL-1.1-MIT 或 MIT）仍未决定。第三方组件遵循各自许可证，详见 `THIRD_PARTY_NOTICES.md` 与 `docs/LICENSING.md`。
