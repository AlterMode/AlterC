# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** 是 [AlterMode](https://altermode.xyz) 的第一款产品：一个本地优先（local-first）的桌面命令层，用键盘、语音和 recipe 驱动操作，并可选提供 MCP 服务器给 agent harness 使用。工作室网站是 [altermode.xyz](https://altermode.xyz)，网站源码保存在私有仓库 [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz)；本仓库保存应用和 macOS 端工具的源码。

AlterC 目前处于 private preview。先支持 macOS，随后以同样的 native-first 方式支持 Windows 和 Linux。

## 仓库里现在有什么

| 部分 | 状态 |
|---|---|
| `apps/alterc-desktop` | 初始 macOS 应用（v0.1.0，Freya 0.5.4）：四 mode 控制台、命令栏、内置 recipe、`scan`/`open` 操作和 macOS `.app` 打包脚本 |
| `crates/core` | 与平台无关的命令解析、mode 和 recipe，带测试 |
| `scripts/` — `ui-scan`、`ui-act`、`ui-ax`、`ui-app` | 可用的 macOS 工具（v1.2.0）：Apple Vision OCR、5.2 MB Core ML 控件检测器、脚本化输入、原生辅助功能和应用生命周期 |
| `docs/MODELS.md`、`docs/ROADMAP.md` | 语音/语言模型候选清单与 TinyASR 审查；路线图（包括暂缓的 TinyASR 决定） |
| `SKILL.md` | 告诉 agent 何时以及如何使用 macOS 工具的 Agent Skill |
| `bench/` | 扫描与流程基准测试 |
| 网站源码 | 私有仓库 [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) |

`scripts/` 里的工具是 AlterC 的感知与输入层，Rust 应用现在建立在其上。语音采集、真实 recipe 回放和可选 MCP 服务器仍在路线图中（见 `docs/ROADMAP.md`）。

## 构建 macOS 应用

首个版本是面向 Apple silicon 的 Freya 0.5 原生外壳：四 mode 控制台、命令栏、内置 recipe、本地 `open <url>`，以及调用 `ui-scan` 的 `scan <app>`。

```bash
./scripts/install.sh

cargo test -p alterc-core
cargo run -p alterc-desktop

# 在 dist/ 下生成 .app 和 zip
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

打包脚本生成 `dist/AlterC.app` 与 `dist/AlterC-0.1.0-macos-arm64.zip`，把四个 sidecar 和检测器放进 bundle，用 `apps/alterc-desktop/assets/icon.svg` 生成 `AppIcon.icns`，写入 `Info.plist`（bundle id `xyz.altermode.alterc`），并进行 ad-hoc 签名。目前还没有 Developer ID 签名或 notarize。如果 bundle 内的 `ui-scan` 报 Screen Recording 错误，可在系统设置中给 AlterC 开启权限；其余功能不受影响。在 M1 8 GB 上，release 编译约需 1m41s，产物为 27 MB `.app` 和 14 MB zip。

## 安装 macOS 工具

需要 Apple silicon、Xcode Command Line Tools（`xcode-select --install`）、`curl`、为终端或 agent 开启 Screen Recording 权限，以及为 `ui-act`/`ui-ax` 的输入开启 Accessibility 权限。

```bash
git clone https://github.com/AlterMode/alterc.git alterc
cd alterc
./scripts/install.sh
```

安装脚本把四个二进制编译到 `~/.local/bin`，从 Hugging Face 下载 Apache-2.0 的 [Rocuronium UI detector](https://huggingface.co/kageroumado/rocuronium-ui-detector)（固定提交 `ea555c18`）、校验 SHA-256、编译成 Core ML，并保存到 `~/.local/share/local-eyes/model.mlmodelc`（5.2 MB）。不会安装 daemon 或 launch agent。

`~/.local/share/local-eyes` 和 `LOCAL_EYES_*` 是为兼容旧安装保留的内部名称，不是产品名。

## 使用

```bash
# 扫描一个窗口
ui-scan --app "Server Box"
ui-scan --window-id 251 --json

# 只处理裁剪区域，或只筛选匹配的控件
ui-scan --window-id 251 --grep "save|add" --json --compact
```

`ui-scan` 输出带可点击中心的控件框和文本行；`--json --compact` 省略 box 和 confidence 字段，更适合 agent 循环。完整参数见 `ui-scan --help`。

`ui-act` 在一次 shell 调用里执行多步操作：

```bash
ui-act --window-id 251 --steps '[
  {"click":[2026,52]},
  {"type":"home"},
  {"waitTitle":"Documents"},
  {"clickText":"Save"},
  {"waitText":"Saved","timeout":2}
]'
```

步骤支持 `click`、`type`（默认粘贴；`"mode":"unicode"` 或 `"paste":false` 使用模拟按键）、`fill`、`key`、`wait`（秒）、`waitTitle`、`clickText`、`waitText`。弹出菜单属于独立窗口，需要加 `"screen":true`。`ui-act` 会把目标窗口置前并移动鼠标指针。完整的路由规则和 `ui-ax`/`ui-app` 命令见 `SKILL.md`。

在 M1 8 GB 测试机上，预热后的 `ui-scan` 在截屏之后约需 0.25–0.37 秒；`--grep --compact` 查询返回 252 字节约需 0.51–0.83 秒。详细数据可用 `bench/` 里的脚本复现。

## 网站与模型

- 网站源码自 2026-12-28 起移到独立私有仓库 [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz)。它是纯 HTML/CSS 加一个小的 mode 切换脚本，无外部字体、无统计、无 Cookie；部署、Cloudflare DNS 和 nginx origin 说明见该仓库 README。
- AlterC 启动时不下载任何语音或语言模型；唯一随工具提供的是 5.2 MB 的 Rocuronium 检测器。波斯语语音候选、TinyASR 评估和许可证注意点见 [`docs/MODELS.md`](docs/MODELS.md)。关于在 UI 中提供可选 TinyASR 安装的未决问题记录在 [`docs/ROADMAP.md`](docs/ROADMAP.md)。

## 许可证

本仓库的第一方代码和文档目前采用 **AlterC Restricted Commercial License 1.0（ACRCL-1.0，见 `LICENSE`）**，即原 LERCL-1.0 的新名称版本。它是 source-available 许可证，不是 OSI 认可的开源许可证：允许带署名的非商业使用、修改和分享，商业用途保留给 Morteza Bahmani（@mortezabahmani）。公开发布时最终采用哪种许可证（例如 FSL-1.1-MIT 或 MIT）仍未决定。

Rocuronium 检测器权重采用 Apache-2.0，由安装脚本从 Hugging Face 下载，不包含在此仓库中；详见 `THIRD_PARTY_NOTICES.md`。
