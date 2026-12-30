# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

[![CI](https://github.com/AlterMode/alterc/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AlterMode/alterc/actions/workflows/ci.yml)

**AlterC** 是 [AlterMode](https://altermode.xyz) 的第一款产品：一个本地优先的 macOS 指令层，支持键盘快捷键、语音和自然语言规划。按下快捷键、输入或说话，AlterC 会把它变成 Mac 上经过验证的操作。

- **最新版本：** [AlterC v1.0.1](https://github.com/AlterMode/alterc/releases/tag/v1.0.1)（macOS Apple silicon，`.dmg` 和 `.zip`）；首个公开版本为 [v1.0.0](https://github.com/AlterMode/alterc/releases/tag/v1.0.0)。
- **许可证：** 基于 [AGPL-3.0-or-later](LICENSE) 的自由软件。仓库已公开，第一方代码与文档均采用 `AGPL-3.0-or-later`；详见 [`NOTICE`](NOTICE)、[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) 和 [`docs/LICENSING.md`](docs/LICENSING.md)。
- **本版本源码：** 标签 [`v1.0.1`](https://github.com/AlterMode/alterc/tree/v1.0.1) 以及发布资源 `AlterC-1.0.1-source.tar.gz`（包含构建脚本、vendor 补丁和许可证文本）。

网站 [altermode.xyz](https://altermode.xyz) 的源码、Docs & Wiki 和站点设计在本仓库之外单独维护。

## 仓库内容（1.0.1）

- **macOS 桌面应用**（Freya 0.5.4）：常驻墨色“活表盘”宿主（dock → 录音 → puck → peek / live / report），四语言界面 EN/FA/AR/ZH 与完整 RTL，明暗主题 Settings，四步首次引导，全局快捷键，仅 TinyASR 的本地语音识别，可选 TTS 朗读，可选的 Ollama（默认关闭），BYOK/流式 agent 循环，确定性 T0 工作流运行时，243 个 Docs Pack 工作流，可选 MCP 服务器。
- **`scripts/`**：macOS sidecar（`ui-scan`、`ui-act`、`ui-ax`、`ui-app`）、`install.sh` 以及仅负责可选 TTS（آوا/tiny-ava）的 `voice_worker.py`，固定所有下载和 `uv` 依赖版本。
- **`crates/core`**：配置与 onboarding 状态、Workflow IR、确定性 runner、策略、学习到的配方、Docs Pack、TinyASR 目录清单与解析器。
- **`crates/llm`**：OpenAI 兼容和 Anthropic 客户端、工具调用、流式响应与 token/TTFT 计量。
- **`vendor/tinyasr`**：Apache-2.0 的 TinyASR 0.1.0，固定在上游提交 `c2e03f26`。
- **`docs/design/`**：身份、token、状态和截图的唯一事实来源。
- **`.github/workflows/`**：macOS arm64 CI 与标签发布工作流（生成源码包、许可证包、SBOM 和构建证明）。

## 构建与发布

需要 Apple silicon、Xcode Command Line Tools、Rust、ImageMagick（`magick`）和 sidecar。

```bash
./scripts/install.sh
cargo test --workspace
cargo run -p alterc-desktop --bin alterc-desktop
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

`bundle_macos.sh` 在 `dist/` 生成 `AlterC-<version>-macos-arm64.zip` 和 `.dmg`。CI 构建为 **ad-hoc 签名、未 notarize**；Developer ID 与 Apple notarization 暂时推迟。首次在另一台 Mac 上打开时，Gatekeeper 可能拦截：在系统设置 → 隐私与安全性点击 **Open Anyway**，或右键 `AlterC.app` 选择 **Open**。之后配置 `ALTERC_SIGN_IDENTITY` 和 `ALTERC_NOTARY_PROFILE` 即可启用正式签名/公证，无需改构建流程。本机的 `AlterC Local Signing` 证书只用于构建机，不进入 CI，也不随发布分发。

- `.github/workflows/ci.yml` 在 push 到 `main`、PR 和手动 dispatch 时运行：版本/toolchain 检查、`cargo test --workspace --locked`、`cargo fmt --check`、`cargo audit`、`cargo deny`、重新生成许可证包、ad-hoc 构建、检查 `Contents/Resources` 不含 `.tzf.gz`/`.bin.gz`/`.onnx.gz`，并上传 smoke artifact。
- `.github/workflows/release.yml` 在 `v*` 标签（首个为 `v1.0.0`）或手动输入标签时运行：校验标签与 `Cargo.toml`/`Cargo.lock` 一致，发布 ZIP、DMG、`SHA256SUMS-1.0.0.txt`、`AlterC-1.0.1-source.tar.gz`、第三方许可证包、CycloneDX SBOM 和构建证明（runner 可用时）。所有 action 固定到 commit SHA，权限最小化，PR 不接触 secrets。

AlterC 采用 AGPL-3.0-or-later：每个二进制版本都附带同一标签的对应源码包（`AlterC-1.0.1-source.tar.gz`）和源码链接。分发修改版时必须保持相同许可证、保留声明并提供源码。

## 首次运行：四步引导

首次启动时，AlterC 会用与 Settings 相同的设计 token 打开四步引导窗口（四语言、完整 RTL、Reduce Motion、键盘导航）。在 `ALTERC_DATA_DIR` 或 `--bench*` 模式下不会运行；完成后不再自动打开。可在 Settings → General → **Run welcome again** 重新运行。选择与完成版本会原子保存，中途关闭会从保存的步骤继续。

1. **Welcome** — 简短产品介绍与四项能力：基于 TinyASR 的本机语音、Recipes/Workflow、OCR/AX 操作、可选 BYOK/MCP。
2. **Voice** — 选择你会说的语言，默认界面语言 + 英语。本地语言名芯片显示每个选项大小和 kit + 语言包实时总大小；当共享包（如 `en-fa`）覆盖所选语言时会推荐它。kit（`tinylid`、`silero_vad`、`tinypar`）和语言包只在点击 **Download** 后下载：4 px 进度条显示真实字节/百分比（仅在未收到 content-length 时 indeterminate），安装前校验 SHA-256，原子安装，失败可 Retry，Cancel/关闭会清理 `.part` 暂存文件。也提供 **Skip for now**；之后点击麦克风会提示并提供从 Settings → Voice 安装。
3. **Shortcut** — 录制全局快捷键。两个建议芯片是 ⌥C 和 ⌃⌥C，⌃⌥C 标为低风险，因为某些键盘布局下 ⌥C 会产生 `ç`/dead key。保留组合（⌘Space、⌃Space、⌥⌘Space、⌘Tab）会被拒绝或警告。快捷键按 keycode + modifiers 保存而非字符，因此在波斯语/阿拉伯语键盘下也能用。之后可在 Settings → General 修改或清除。
4. **Done** — 展示选择摘要；点击 **Open AlterC** 保存 onboarding 版本、关闭窗口、显示主窗口并提示 `Welcome to AlterC — press ⌃⌥C or type a command.`。

## 使用

- **宿主与快捷键：** dock 宽 420 px（输入时 560 px）、高 56 px；标志菜单包含带裁剪图标的 **Capture text from screen…**（运行 `screencapture -i`、用 `ui-scan --image` OCR 并把最多 36 行作为 context chip 附到下一个提示）和 **Settings**。菜单使用 surface-2 背景、1 px 边框、36 px 行高、细分隔线，并支持 Up/Down/Enter/Esc。全局快捷键会唤起/聚焦宿主并发送 `source=hotkey` 的 `InputEnvelope`。
- **听写：** 麦克风录制 16 kHz 单声道 WAV 并显示 `--levels` 音量；Rust worker 先运行 Silero VAD，再用 `tinylid` 从已安装语言包中识别语言，最后用 TinyASR 转录。文字只填入输入框，不自动发送。缺少 kit 或检测到的语言包时显示明确提示和 **Install TinyASR from Settings → Voice** 按钮，不自动下载，也不报原始 Keychain 错误。
- **任务与报告：** 报告卡片的标题、按钮和唯一 X 跟随报告的主导语言与方向（波斯语 → RTL，X 在左；英语 → LTR，X 在右），而 dock、菜单、Settings 和方向性图标跟随 `ui_dir`。标志、指针、弧线和刻度永不镜像。URL、路径、掩码密钥、JSON 和日志始终 LTR 并做双向隔离。报告头部只有一个 32 × 32 的本地化 X，Esc 也可关闭；待确认状态底部只显示 **Confirm & run / Cancel**。
- **Read final report aloud：** 位于 Settings → Voice → Speech output，默认关闭。开启且已安装 آوا/tiny-ava 时，仅成功的最终报告（`Finished`）通过本地 `afplay` 朗读；Stop/Failed 不出声。
- **T0 优先：** 本地工作流和命令（`open appearance settings`、`dark mode`、`light mode`、`open privacy settings`、面板深链、打开/聚焦应用）在任何 provider 或 Keychain 读取之前执行，并用真实状态验证；验证失败显示真实错误，绝不显示成功模板。其他输入交给已配置的 BYOK planner（或启用的 Ollama）。

## Settings

从标志菜单打开（单实例；先创建/显示 Settings 再隐藏 dock，启动失败会释放标记，已打开则聚焦）。窗口 880 × 620（最小 760 × 540），216 px 侧栏，内容列最大 640 px、内边距 32 px。八个分区按以下顺序：

`01 General`、`02 Models`、`03 Voice`、`04 Recipes`、`05 Permissions`、`06 Agents & MCP`、`07 History & logs`、`08 About`

分隔线在 01、04、06 之后。文案和确认信息使用真实分区名（**Models/模型** 指 provider 列表，**Recipes/配方** 指工作流列表）。About 始终在最后，只链接真实存在的目标：Website、Release、Changelog、Licenses、Third-party notices、Source。

- **Models：** Ollama 默认关闭、关闭时不探测；云 provider 的密钥只存于 macOS Keychain（`xyz.altermode.alterc`），Add key 使用独立 560 × 560 窗口。
- **Voice：** TinyASR kit 与语言包表，逐项 Install/Update/Remove 和 **Install missing language**；基于已安装语言的自动语言检测；独立的 **Speech output** 分区（**Read final report aloud** 默认关闭、选择 voice/model、Install/Remove）；可选的 **Remove legacy speech models** 仅在用户点击时清理旧模型目录。Whisper/Shenava/Nemotron 及 Apple/Cloud 转录已从代码、UI 和配置中移除。
- **Recipes：** Workflow IR 列表（内置/用户/学习/文档包），Test 验证、确认学习项、删除用户文件、导出/导入脱敏本地 JSON；可选 T1 Blink 路由器仅在安装后加载。
- **Permissions：** 圆点 + 文字状态 + Grant/Relaunch 按钮，应用回到前台时刷新。
- **Agents & MCP：** 默认关闭，可复制的 `mcpServers` 片段，仅 stdio，无监听端口。
- **History & logs：** `Save local history` 和 `Show request logs`（默认关闭）；日期和计数使用本地化格式与 ICU 复数，计时器和步骤读数保持拉丁数字和等宽；空状态给出下一步操作。
- **About：** 版本 1.0.1、AGPL-3.0-or-later、无 preview 标签、上述链接。

## 无障碍与语言

覆盖 EN/FA/AR/ZH、RTL/LTR、明/暗/系统主题、Reduce Motion、键盘操作、图标按钮本地化 aria-label、至少 32 px 点击区域（peek 的 Stop 按规范为 24 px）、不仅靠颜色区分状态，以及 100/125/150/200% 缩放，详见 `docs/design/STATES.md`。四语言字符串目录和术语表位于 `apps/alterc-desktop/src/catalog.rs`，统一 Models、Recipes、Agent、Planner、Provider 的译法，并测试任何语言缺少 key 时失败。

## 隐私与限制

- 本地优先：无遥测、不上传、无自动更新端点。T0 无需 provider、Keychain 或网络即可工作。
- API 密钥只保存在 macOS Keychain；配置文件只存标题、URL、模型和 4 字符提示。
- 仓库和应用内不含任何模型权重。Rocuronium（5.2 MB）是 sidecar 附带的唯一权重；TinyASR、tiny-ava、可选路由器和未来 voice 只在用户明确点击 Install 后按固定 revision 与 SHA-256 下载。
- v1.0.1 仅支持 macOS arm64。CI 与公开发布构建为 ad-hoc 且未 notarize，首次启动需通过 Open Anyway 或右键 Open 放行。
- 自动任务会真实点击和输入，请随时准备按 Stop。需要给 AlterC 授予屏幕录制和辅助功能权限，部分工作流还需要自动化权限。

## 许可证

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode。基于 **AGPL-3.0-or-later** 发布；1.0.0 没有双许可、open-core 版本或商业使用限制。第三方组件保留各自的宽松许可证，详见 `THIRD_PARTY_NOTICES.md` 与 `docs/LICENSING.md`。贡献采用 inbound = outbound 的 `AGPL-3.0-or-later` 与 DCO 签署（`CONTRIBUTING.md`）。安全问题见 `SECURITY.md`。
