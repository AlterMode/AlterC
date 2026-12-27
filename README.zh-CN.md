# local-eyes

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

面向 macOS GUI agent 的本地文字与控件检测工具。`ui-scan` 用 Apple Vision OCR 和一个约 5.2 MB 的 Core ML 检测模型读取窗口，输出一份紧凑的元素列表，包含中心点、边框和文字。`ui-act` 对同一个窗口执行一段 JSON 描述的点击、输入和按键，让一套固定的界面流程在一次 shell 调用里跑完，不需要把截图发给模型，也不常驻后台服务。

在 Apple M1、8 GB 内存、macOS 27.3 上开发和测试。只支持 Apple silicon 的 macOS。

## 安装

需要 Xcode Command Line Tools（`xcode-select --install`）、`curl`，以及给终端或 agent 宿主的“屏幕录制”权限。`ui-act` 还需要“辅助功能”（Accessibility）权限。

```bash
git clone https://github.com/mortezabahmani/local-eyes.git
cd local-eyes
./scripts/install.sh
```

安装脚本会把 `ui-scan` 和 `ui-act` 编译到 `~/.local/bin`，从 Hugging Face 下载采用 Apache-2.0 许可的 [`kageroumado/rocuronium-ui-detector`](https://huggingface.co/kageroumado/rocuronium-ui-detector)，锁定在 commit `ea555c18`，校验 SHA-256，编译成 Core ML 模型，只保留 `~/.local/share/local-eyes/model.mlmodelc`（5.2 MB）。不会安装 launch agent、daemon 或任何后台进程。

## 使用

```bash
# 读取一个窗口，输出文本
ui-scan --app "Server Box"

# 指定 window id，输出 JSON
ui-scan --window-id 251 --json

# 读取已有截图，只用 OCR（不需要模型）
ui-scan --image shot.png --no-detect

# 只扫描指定裁剪区域；坐标仍然相对于裁剪后的图片
ui-scan --app "Server Box" --crop 700,60,1348,1190 --json
```

2048×1250 的 ServerBox 窗口示例输出：

```text
# window Server Box id=251 bounds=2048x1250 2048x1250 55 elements scan=0.25s (ocr=224ms detect=23ms detect=on)
1 control "ServerBox"       | c=1022,17 | box=967,4,110,27  | conf=0.57
2 control "Save"            | c=2009,55 | box=1975,40,68,30 | conf=0.73
6 control "1/8 / Status"    | c=88,61   | box=3,45,170,33   | conf=0.73
9 control "Name / testab"   | c=780,118 | box=501,95,559,46 | conf=0.58
```

- `control` 是检测模型给出的边框。`text` 是落在这个框内的 OCR 文本，多行用 ` / ` 连接；`text` 为空说明这是一个纯图标控件或没有可用文字。
- `text` 是没落进任何控件框的 OCR 文本行，框就是该 OCR 文本行自身的范围。
- `c=cx,cy` 是框中心，单位是窗口像素，原点在左上角，就是要点击的位置。
- `box=x,y,w,h` 是元素在相同坐标系下的矩形。
- `--json` 输出 `{width, height, ms, elements:[{i, kind, text, center, box, conf}]}`。

完整参数见 `ui-scan --help`（`--min-conf`、`--limit`、`--max-text`、`--lang`、`--no-ocr`、`--no-detect`、`--model`、`--compile-only`）。

### 脚本化输入

```bash
ui-act --window-id 251 --steps '[
  {"click":[2026,52]},
  {"wait":0.5},
  {"click":[1844,91]},
  {"wait":0.8},
  {"click":[780,118]},
  {"type":"home"},
  {"click":[672,405]},
  {"type":"localhost"},
  {"click":[2009,55]},
  {"wait":1.0}
]'
```

步骤类型：`click`（可加 `"count":3` 三击）、`type`（默认用 Unicode 按键事件输入；`"paste":true` 会临时借用剪贴板并在结束后恢复原来的文本剪贴板）、`key`（`cmd+v`、`escape`、`BackSpace`、`return`、方向键、字母数字），以及按秒计的 `wait`。

`ui-act` 会把目标 App 的窗口切到前面并移动鼠标指针，需要“辅助功能”权限，用户正在用鼠标时不要运行。在这台机器上，按窗口定向的 `CGEventPostToPid` 鼠标事件到不了 Flutter 控件，而 global tap 事件可以，所以 `ui-act` 走的是 global event。

### 作为 Agent Skill 使用

仓库根目录就是一份 Agent Skill（`SKILL.md`）。把它复制或链接到 agent 的 skills 目录即可；在 OpenCode 里是 `~/.config/opencode/skills/local-eyes`。skill 里写清了路由规则：优先 DOM/辅助功能树，遇到辅助功能不完整的 App 再用 local-eyes，固定流程尽量合在一次调用里，改完界面再扫描验证。

## 开销与速度

在测试机上的测量结果（M1、8 GB、2048×1250 窗口、约 50–52 个元素）：

| 阶段 | 热态耗时 |
|---|---|
| 抓取窗口 | ~0.2–0.4 s（`screencapture`） |
| 加载 Core ML 模型 | 30–60 ms |
| Apple Vision OCR（accurate，en-US/fa-IR） | 200–330 ms |
| 检测模型推理 | 20–40 ms |
| `ui-scan` 总计 | 抓图后约 0.25–0.37 s |

约 50 个元素时，文本输出 4.0 KB，JSON 输出 5.7 KB；不会上传任何数据。安装后的磁盘占用：模型 5.2 MB，`ui-scan` 166 KB，`ui-act` 约 84 KB。每次调用都是短生命周期进程，空闲时不占内存。

冷启动或 Vision 语言资源更新后的第一次 OCR 在这台机器上花了约 27 秒，因为 macOS 要加载语言资源；之后的调用很快。做对时间敏感的工作前先跑一次热扫描。

在 ServerBox 添加服务器的流程里，184 秒中有大约 160 秒是在等模型回合之间的往返，而不是工具执行。用 `ui-act` 加每次界面变化后的一次扫描把流程写成脚本，大部分回合都能省掉，真正的界面操作只要几秒。

## 限制

- 检测模型只输出一个类别（`UIElement`）的候选框，不区分按钮、输入框、标签页，也不判断控件状态。`ui-scan` 只是按几何位置把 OCR 文本贴进框里。
- 很小或很密的控件可能被合并或漏检。调高 `--min-conf` 可以减少框数量，调低可以找回更多；模型训练输入是 640 px。
- 检测模型是在 GroundCUA 里 87 个桌面 App 的截图上训练的，网页和移动端布局不在主要分布内，依赖前请先自测。
- 坐标来自 `screencapture -l` 得到的窗口像素。换用会缩放截图的抓取方式时，框中心坐标会偏。
- `--app` 选的是可见的 layer-0 窗口中面积最大的那个，匹配所有者名或标题（不区分大小写）。有多个窗口时用 `--window-id`。
- `ui-scan` 底层是 Vision OCR，不是多页 PDF 解析器，也不适合手写密集的表单。

## 文件

- `scripts/ui-scan.swift` — 抓图、Vision OCR、Core ML 检测、合并、文本/JSON 输出。
- `scripts/ui-act.swift` — 单窗口的点击/输入/按键/等待执行器。
- `scripts/install.sh` — 固定版本下载、校验、编译和安装。
- `SKILL.md` — 给 agent 的使用说明和路由规则。
- `THIRD_PARTY_NOTICES.md` — 模型来源与许可证说明。
- `README.md`、`README.fa.md`、`README.zh-CN.md` — 英文、波斯文和中文文档。

## 许可证与署名

本仓库中的自研代码和文档采用 **Local-Eyes Restricted Commercial License 1.0（LERCL-1.0）**，全文见 `LICENSE`。这是 source-available 许可证，不是 OSI 认可的开源许可证，因为商业使用权保留给版权人。

- 允许为非商业目的使用、复制、修改和分享代码，但必须保留署名和链接。
- 将代码的全部或任何部分用于商业产品、App、服务或工具（包括销售、收费授权、订阅、广告变现或企业内部业务使用）的权利只属于 **Morteza Bahmani（@mortezabahmani）**。其他人必须事先取得他的书面许可并签订单独的商用协议；可在 GitHub 联系 `@mortezabahmani`。
- 任何人在项目或代码中使用本项目的任何部分，必须在项目 README/文档以及复制或修改过的源文件头部（或随源码分发的 `NOTICE`/`CREDITS` 文件）注明 **Morteza Bahmani (@mortezabahmani)** 并附上链接 **https://github.com/mortezabahmani/local-eyes**，保留 `LICENSE` 文件，并说明是否修改过文件。
- 建议的署名文字：`Based on local-eyes by Morteza Bahmani (@mortezabahmani) — https://github.com/mortezabahmani/local-eyes — used under LERCL-1.0; commercial use requires permission.`
- Rocuronium 检测模型权重采用 Apache-2.0 许可证，由安装脚本从 Hugging Face 下载，不包含在本仓库中；第三方组件仍受各自许可证约束，详见 `THIRD_PARTY_NOTICES.md`。
