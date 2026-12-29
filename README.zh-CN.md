# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** 是 [AlterMode](https://altermode.xyz) 的第一款产品：本地优先的桌面命令层，支持键盘、语音和自然语言规划，并可通过可选 MCP 服务器服务 agent harness。网站源码在私有仓库 [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz)。

AlterC 目前是 private preview。先支持 macOS，之后支持 Windows 和 Linux。

## 当前仓库内容（v0.2.7）

| 部分 | 状态 |
|---|---|
| `apps/alterc-desktop` | 基于 Freya 0.5.4 的 macOS 应用：单一墨色宿主（dock → 录音 → 飞行 puck → peek / 实时面板 / 报告）、18 tick 表盘、EN/FA/AR/ZH 界面、明暗 token Settings、可选 Ollama、本地语音模型、流式自主 agent、MCP 开关 |
| `apps/alterc-desktop/swift/alterc_system.swift` | Swift 助手：权限状态、Apple Speech、录制 16 kHz WAV，并通过 stderr 输出 `--levels` 输入电平 |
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

## 使用 v0.2.7

### 宿主

- 浮动宿主始终是墨色（`#0C1415`），明暗主题一致。初始为 420 × 56 的 dock，位于鼠标所在显示器顶部居中、工作区下方 12 px。标志是拖动把手；点击打开 **Pick Region** 与 **Settings** 菜单。
- dock 只有三个常驻元素：标志、输入框、36 px 圆形动作按钮（空为麦克风、有文字为发送、录音中为取消）。输入第一个字符后 dock 在 180 ms 内从 420 展宽到 560 px（仅一次）。输入框逐行增高至 7 行，之后内部滚动，上下 12 px 边缘渐隐，不显示滚动条。
- 空白提示每 4200 ms 无动画轮换，只在 dock 聚焦且空闲时运行；System 模式轮流显示波斯语、英语、阿拉伯语、中文，固定语言只显示该语言。Enter 发送，Shift+Enter 换行；输入法组合期间的按键归输入法处理。
- 字体：波斯语/阿拉伯语用 Vazirmatn，拉丁用 Instrument Sans，CJK 用系统字体。文本方向取首个强字符，布局方向取界面语言；布局和 Settings 行会镜像，表盘本身从不镜像。
- **录音：** 点击麦克风后 dock 变为录音器。28 px 标志的指针跟随真实输入电平（`90 + (level × 2 − 1) × 50`），五根 2 px 信号条使用 60 ms 平滑采样，计时器为表格数字 `m:ss`。Swift 助手带 `--levels` 每 33 ms 向 stderr 写一行 `LV <0..1>`；读不到电平时五根条固定 4 px、指针固定 90°。方块按钮或 Esc 取消；停顿或静音结束后显示 **Transcribing…** 与 1.4 s 指针旋转。转写只填入输入框，不会自动发送。
- **任务：** 发送后 dock 在 180 ms 内收拢为标志，再以 320 ms 弹簧飞到已保存的 `mini.position` 或所选角落，成为 48 px puck。puck 显示 18 步表盘：首个 `Step` 前刻度为空、指针旋转；之后前 `k` 个刻度变为信号色，指针停在刻度 `k`。拖动 puck 会保存并限制在工作区内。
- **Peek、实时面板与报告：** 悬停 120 ms 或按住 250 ms 打开 280 px peek，显示最新 `Progress` 与 meta（`m:ss`，有真实步骤后为 `Step k of 18 · m:ss`）。工作时点击 puck 或 peek 文本打开 420 px 实时面板；关闭回到 puck 且任务继续，Stop 走现有取消路径。成功时圆环填充、指针以 7% 过冲落到 45°，160 ms 后自动打开报告且不抢焦点。Stopped 与 Failed 各有自己的指针/圆环状态和报告正文。报告只显示最终答案；关闭后回到最终 puck，点击重新打开，悬停显示 Done/Stopped/error。报告打开时双击最终 puck，或在最终 puck 上按 Esc，会回到 dock。
- 本地工作流即使已配置云端密钥也会先于 provider 执行：`open appearance settings`、`dark mode`、`light mode`、设置面板 deep link 和 `open <已安装应用>` 由确定性 Runner 与真实 verifier（应用 running/frontmost、读取 appearance）检查，不折叠/不飞行，也不读取 Keychain，并在 dock 上方打开已验证报告；验证失败时显示真实错误而不是成功模板。其余文本仍交给 planner；未完成阶段见 `docs/ROADMAP.md`。
- 失败时报告显示真实错误与权限提示。中间说明、planner 步骤和工具输出只保存在 Settings → 历史与日志 的 **显示请求日志** 后面（默认关闭）。

### 本地命令与模型

`help`、`about`、`scan <app>`、`open <url>`、`recipe list`、`recipe <name>`、`mode <...>` 不需要模型。配置 planner 后所有文本都交给 planner。

Settings → 模型 的第一行是 **Ollama (local)**，**默认关闭**：关闭时不会探测本机 Ollama，也不显示地址和端口。点击“启用”后才显示服务器地址（默认 `http://127.0.0.1:11434/v1`，可编辑）和 `/api/tags` 里的模型，用“使用”选定，无需 API key。关闭时也会清除活跃的 Ollama planner。

云 provider 通过 Add 添加密钥：OpenAI、OpenRouter、OpenCode、CommandCode、Anthropic、Custom。密钥只存入 macOS Keychain（`xyz.altermode.alterc`，account `<provider>::<key-id>`），配置文件只保存标题、URL、模型和末四位提示。

自主循环最多 18 步，planner 回复流式到达。工具：`scan_window`、`ax_windows`、`app_launch`、`click_text`、`type_text`、`press_key`、`wait_text`、`open_url`、`open_settings`、`set_appearance`、`list_recipes`。网络/超时/HTTP 408/429/5xx 自动重试三次并退避；不支持 streaming 的 provider 自动回退 JSON；首次 UI 工具前预检 Screen Recording / Accessibility，缺失时直接返回明确的 Grant 说明；复用 scan 得到的 window id，缓存重复 scan，并并行执行同一轮中的只读工具。`set_appearance` 通过 System Events 切换浅色/深色，缺少 Automation 权限时给出明确错误并退回到系统设置面板。

### 语音

- Settings → 语音 以列表管理模型（Install / Use / Remove），不暴露端口或 URL，安装也不会自动切换当前选择；已安装但未选中的模型会显示 **使用** 按钮。
- 语音转文字：Automatic、Apple Speech、Cloud，以及可下载的 **Whisper Large v3 Turbo**（约 464 MB，MIT，MLX 4-bit，支持波斯语、阿拉伯语、中文、英语等约 99 种语言；已用波斯语和英语音频验证）、**Shenava Koochik v1.0**（约 460 MB，Apache-2.0，波斯语）、**Whisper Small**（约 481 MB，MIT，修复了 `weights.npz` 下载 allow-list）、**Nemotron Farsi**（约 2.5 GB，Mehdi Allahyari；训练仓库 Apache-2.0，底层 NVIDIA 条款）。
- 语音输出：**آوا / tiny-ava v2**（约 49 MB，代码 Apache-2.0，权重 CC BY 4.0），用 Use/ON 开启后完成任务时通过 `afplay` 本地朗读报告。
- 口语语言选项：Auto、فارسی、English、العربية、中文。**Automatic** 优先选择最佳本地模型（多语言/自动用 Whisper Large v3 Turbo，波斯语界面用 Shenava，Whisper Small 作多语言后备），只有没有合适本地模型时才用 Apple Speech。旧版本即使装了 Shenava 也会把 auto 语音送给 Apple 的英语识别器，导致波斯语识别差。
- 转写完全本地/云端按所选模型执行：写入 16 kHz WAV，用 `uv run` 运行内嵌 `voice_worker.py`，读取 JSON 输出。模型权重下载到 `~/Library/Application Support/AlterC/models/<id>`，Remove 会删除目录。

### Settings

从标志菜单打开（单实例，打开时隐藏宿主，关闭后恢复）。窗口 880 × 620（最小 760 × 540）：216 px 侧边栏，编号 01–08，在 01、03、05 后有线，内容列最大 640 px、内边距 32 px。八个分页：通用、模型、语音、权限、代理与 MCP、历史与日志、关于、配方。**配方（08）** 列出内置注册表和 `Application Support/AlterC/recipes` 中的 Workflow IR，可校验、确认已学习条目并移除用户文件；不上传任何内容。Settings 按 `config.theme` 使用明暗 token、32 px 控件与平面表格行，不用卡片、阴影或渐变；其余宿主保持墨色。切换分页会回到顶部。更改迷你角落会清除已保存的 puck 位置。**历史与日志** 保存请求、最终回复、PLAN、每步与工具耗时；**显示请求日志** 默认关闭。权限页的 Grant 按钮直接调用 macOS TCC API 并打开对应系统设置面板；状态在回到应用时刷新，Screen Recording 需要重启 AlterC。

MCP 服务器 `alterc-mcp` 通过 stdio 运行；在 Settings → 代理与 MCP 打开前拒绝请求，不开放网络端口。

## 限制

- v0.2.7 仅支持 macOS arm64。当前产物是 ad-hoc 签名且未 notarize（构建机没有 Developer ID）。设置 `ALTERC_SIGN_IDENTITY` 与 `ALTERC_NOTARY_PROFILE` 即可使用稳定签名与 notarize。
- 在 bundle 内使用 `scan`、`click_text`、选区前需要给 AlterC 授予 Screen Recording 与 Accessibility。
- 自主模式会真实点击和输入且不逐步确认；请看着屏幕并随时按 Stop。
- planner 模型必须支持 tool calling。
- 不内置任何语音/TTS 权重。波斯语/阿拉伯语/中文/英语推荐下载 **Whisper Large v3 Turbo**（MIT，约 464 MB），波斯语轻量选择 **Shenava Koochik**（Apache-2.0）。Qwen3-ASR 0.6B（Apache-2.0）是强有力的候选，记录在 `docs/MODELS.md`，尚未接入目录。
- TinyASR（GPL-3.0-or-later）未捆绑或链接；详见 `docs/LICENSING.md`。

## 许可证

第一方代码和文档采用 **AlterC Restricted Commercial License 1.0（ACRCL-1.0，见 `LICENSE`）**：允许带署名的非商业使用、修改和分享，商业用途保留给 Morteza Bahmani（@mortezabahmani）。最终公开发布许可证（例如 FSL-1.1-MIT 或 MIT）仍未决定。第三方组件遵循各自许可证，详见 `THIRD_PARTY_NOTICES.md` 与 `docs/LICENSING.md`。
