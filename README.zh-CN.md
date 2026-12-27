# local-eyes

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

面向 macOS GUI agent 的本地文字、控件与原生无障碍工具。`ui-scan` 用 Apple Vision OCR 和一个约 5.2 MB 的 Core ML 检测模型读取窗口，输出紧凑的元素列表，包含中心点、边框和文字。`ui-act` 对窗口执行 JSON 步骤（点击、输入、按键、等待和内部扫描 `clickText`、`waitText`、`waitTitle`）。`ui-ax` 操作原生无障碍树（包括离屏的 menu-bar 应用窗口），`ui-app` 负责带真实就绪等待的启动、退出和激活。固定流程可以在一次 shell 调用里完成，不需要把截图发给模型，也不常驻后台服务。

在 Apple M1、8 GB 内存、macOS 27.3 上开发和测试。只支持 Apple silicon 的 macOS。

## 安装

需要 Xcode Command Line Tools（`xcode-select --install`）、`curl`，以及给终端或 agent 宿主的“屏幕录制”权限。`ui-act` 还需要“辅助功能”（Accessibility）权限。

```bash
git clone https://github.com/mortezabahmani/local-eyes.git
cd local-eyes
./scripts/install.sh
```

安装脚本会把 `ui-scan`、`ui-act`、`ui-ax` 和 `ui-app` 编译到 `~/.local/bin`，从 Hugging Face 下载采用 Apache-2.0 许可的 [`kageroumado/rocuronium-ui-detector`](https://huggingface.co/kageroumado/rocuronium-ui-detector)，锁定在 commit `ea555c18`，校验 SHA-256，编译成 Core ML 模型，只保留 `~/.local/share/local-eyes/model.mlmodelc`（5.2 MB）。不会安装 launch agent、daemon 或任何后台进程。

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

# 只保留需要的元素，输出紧凑 JSON 或短行
ui-scan --window-id 251 --grep "save|add" --json --compact
ui-scan --grep "Ardia" --compact

# 原生无障碍与应用生命周期（离屏窗口也能用）
ui-ax windows --app Utterfinch
ui-ax dump --app Utterfinch --role switch
ui-ax click --app Utterfinch --role button --name Settings
ui-ax wait --app Utterfinch --role switch --name "Help improve Persian speech" --value 1 --timeout 2
ui-app launch "/Applications/Utterfinch.app" --wait-ax
ui-app quit "/Applications/Utterfinch.app"
```

2048×1250 的 ServerBox 窗口示例输出：

```text
# window Server Box id=251 bounds=2048x1250 2048x1250 55 elements scan=0.25s (ocr=224ms detect=23ms detect=on)
1 control "ServerBox"       | c=1022,17 | box=967,4,110,27  | conf=0.57
2 control "Save"            | c=2009,55 | box=1975,40,68,30 | conf=0.73
6 control "1/8 / Status"    | c=88,61   | box=3,45,170,33   | conf=0.73
9 control "Name / testab"   | c=780,118 | box=501,95,559,46 | conf=0.58
```

- `control` 是检测模型给出的边框。`text` 是落在这个框内的 OCR 文本，多行用 ` / ` 连接；`text` 为空说明这是一个纯图标控件或没有可用文字。`c` 中心跟随框内的 OCR 文本中心，而不是宽行或下拉行的几何中心，所以点击下拉框的值时会落在值上，而不是标签和值之间。
- `text` 是没落进任何控件框的 OCR 文本行。如果检测框里包含水平方向上相隔较远的多个条目（左边标签、右边值），这些条目也会分别作为独立 `text` 元素输出，各自带可点击的中心。
- `c=cx,cy` 是元素在窗口像素坐标系里的中心（原点左上角），就是应该点击的位置。
- `box=x,y,w,h` 是元素在相同坐标系下的矩形。
- `--json` 输出 `{width, height, ms, count, total, elements:[{i, kind, text, center, box, conf}]}`；`--json --compact` 会去掉每个元素的 `box` 和 `conf`。`total` 是 `--grep` 过滤前的元素总数。

完整参数见 `ui-scan --help`（`--min-conf`、`--limit`、`--max-text`、`--lang`、`--no-ocr`、`--no-detect`、`--grep`、`--compact`、`--model`、`--compile-only`）。`--grep` 是对元素文本做的不区分大小写的正则过滤，`--compact` 会缩短文本行和 JSON 元素。实际测试中，105 个元素的 System Settings 页面上运行 `ui-scan --grep "web browser|Ardia" --json --compact`，只返回 2 条结果、252 字节（约 63 个估算 token），3 次运行耗时 0.51–0.83 秒；整窗输出约 10.9 KB。

### 脚本化输入

```bash
ui-act --window-id 251 --steps '[
  {"clickText":"Add"},
  {"clickText":"Example"},
  {"type":"home"},
  {"clickText":"Host"},
  {"type":"localhost"},
  {"clickText":"Save"}
]'
```

步骤类型：`click`（可加 `"count":3` 三击）、`type`（默认通过临时剪贴板粘贴并恢复原来的文本剪贴板；需要 Unicode 按键事件时用 `"mode":"unicode"` 或 `"paste":false`。这个默认值很重要，因为 Finder 新建文件夹的 inline rename 不接受合成 Unicode 事件）、`fill`（paste 的显式别名）、`key`（`cmd+v`、`escape`、`BackSpace`、`return`、方向键、字母数字）、按秒计的 `wait`，以及 `waitTitle`（轮询窗口标题直到包含文字，Finder 导航后很有用）。还有两个内部会调用扫描的步骤，省掉模型在两次调用之间解析坐标：

- `{"clickText":"Ardia.app"}` 调用同目录下的 `ui-scan` 对窗口做过滤扫描，轮询等待文字出现（默认 timeout 1.5 秒），然后点击匹配元素的中心。加 `"screen":true` 扫描整个屏幕，这对原生弹出菜单是必需的，因为它们不属于 App 窗口；`"regex":true` 把字符串当作不区分大小写的正则；`"exact":true` 要求全文完全匹配。
- `{"waitText":"Saved"}` 做同样的轮询，但不点击。

```bash
# 在已打开的 Desktop & Dock 下拉菜单里选择下一个默认浏览器
ui-act --window-id 2004 --steps '[
  {"clickText":"Google Chrome.app"},
  {"clickText":"Ardia.app","screen":true,"timeout":2}
]'
```

`clickText` 和 `waitText` 每次匹配只打印一行简短结果（例如 `clickText "Ardia.app" -> ... scans=1 wall=828ms`），模型看到的是摘要而不是整份扫描数据。在 M1 上实测从 Chrome 切回 Ardia：`ui-act` 内部耗时 **2.0 秒**（含 shell 共 2.48 秒），输出 **213 字节**。

`ui-act` 会把目标 App 的窗口切到前面并移动鼠标指针，需要“辅助功能”权限，用户正在用鼠标时不要运行。在这台机器上，按窗口定向的 `CGEventPostToPid` 鼠标事件到不了 Flutter 控件，而 global tap 事件可以，所以 `ui-act` 走的是 global event。系统确认对话框（比如修改默认浏览器时出现的 `CoreServicesUIAgent`）是带独立 window id 的普通窗口；原生弹出菜单则要用全屏扫描。

### 原生 AX 与隐藏窗口

先按无障碍层选择路径：如果 App 有无障碍树完整的原生 AX（测试过的 Finder、System Settings、Utterfinch），优先用 `ui-ax`/`ui-app`；不依赖 OCR，可以等待精确值，而且 menu-bar App 的窗口离屏时也能操作。`ui-ax` 命令：

- `windows --app NAME` 列出所有窗口（含 `onscreen=0`）的 id、位置、标题；
- `dump --app NAME [--role R] [--name S] [--value V] [--json]` 列出匹配的 AX 节点；`--role switch` 也能匹配原始 `AXCheckBox` 开关；
- `click --app NAME [--role R] --name S [--exact] [--index N]` 对匹配节点执行 AXPress；
- `set --app NAME ... --value V` 尝试设置 AXValue；
- `wait --app NAME ... [--value V] [--timeout 2]` 每 50 ms 轮询直到节点存在且值匹配（Utterfinch 开关在启动后实测等待 69–89 ms）；
- `ui-app launch PATH --wait-ax` 等待进程和 AX 就绪，`ui-app quit PATH` 在 `terminate()` 未完成时回退到标准 Apple Event，`ui-app status NAME` 输出 pid、bundle、AX 状态和窗口 on-screen 标记。

窗口离屏时指针点击到不了，只能对原生控件用 `ui-ax`，对文字读取用 `ui-scan --window-id`（`screencapture -l` 可以抓取它）。`ui-scan --app` 找不到屏幕上的窗口时会带警告回退到最大的 layer-0 离屏窗口。

### 作为 Agent Skill 使用

仓库根目录就是一份 Agent Skill（`SKILL.md`）。把它复制或链接到 agent 的 skills 目录即可；在 OpenCode 里是 `~/.config/opencode/skills/local-eyes`。skill 里写清了路由规则：优先 DOM/辅助功能树，遇到辅助功能不完整的 App 再用 local-eyes，固定流程尽量合在一次调用里，改完界面再扫描验证。

## 开销与速度

在测试机上的测量结果（M1、8 GB、macOS 27.3）：

| 阶段/场景 | 热态耗时 |
|---|---|
| 抓取窗口 | ~0.2–0.4 s（`screencapture`） |
| 加载 Core ML 模型 | 30–60 ms |
| Apple Vision OCR（accurate，en-US/fa-IR） | 200–500 ms，随文本行数变化 |
| 检测模型推理 | 20–45 ms |
| `ui-scan` 合计（抓图后） | ~0.25–0.4 s；一整次调用含抓图约 0.8–1.0 s |
| System Settings 的 `--grep ... --json --compact` | 0.51–0.83 s（3 次平均 0.62 s），252 B，2/109 个匹配（约 63 token） |
| System Settings 全屏扫描弹出菜单 | 1.03 s 总共，原始 JSON 13 KB（直接交给模型约 3.2K token） |

约 50 个元素时，文本输出 4.0 KB，JSON 输出 5.7 KB；不会上传任何数据。安装后的磁盘占用：模型 5.2 MB，加上四个小型 Swift 二进制（每个约 84–169 KB）。每次调用都是短生命周期进程，空闲时不占内存。`bench/scan-bench.py` 重复测量扫描时间，`bench/flow-bench.py` 从 JSON 文件运行多阶段流程并统计 wall、`ui-act` elapsed、字节数和粗略 token 估算。

冷启动或 Vision 语言资源更新后的第一次 OCR 在这台机器上花了约 27 秒，因为 macOS 要加载语言资源；之后的调用很快。做对时间敏感的工作前先跑一次热扫描。

在 ServerBox 添加服务器的流程里，184 秒中有大约 160 秒是在等模型回合之间的往返，而不是工具执行。用这些 helper 写成脚本能省掉大部分回合；1.2.0 修改后的实测：Utterfinch 的 launch/Settings/toggle/quit/relaunch/持久化验证流程总 wall **4.81 秒**，阶段输出 **511 字节（约 128 token）**；Finder 新建三层嵌套文件夹并逐个删除的流程从 **10.6 秒降到 8.95 秒 wall**（创建 5.64 s，删除 3.31 s，共 282 字节），用的是默认 paste 和 `waitTitle`。

## 限制

- 检测模型只输出一个类别（`UIElement`）的候选框，不区分按钮、输入框、标签页，也不判断控件状态。`ui-scan` 只是按几何位置把 OCR 文本贴进框里。
- 很小或很密的控件可能被合并或漏检。调高 `--min-conf` 可以减少框数量，调低可以找回更多；模型训练输入是 640 px。
- 检测模型是在 GroundCUA 里 87 个桌面 App 的截图上训练的，网页和移动端布局不在主要分布内，依赖前请先自测。
- 坐标来自 `screencapture -l` 得到的窗口像素。换用会缩放截图的抓取方式时，中心坐标会偏。
- 原生弹出菜单（下拉列表、右键菜单）通常是独立窗口或覆盖层，`ui-scan --window-id` / `--app` 抓不到；需要全屏 `ui-scan` 或 `{"clickText":"...","screen":true}`。系统确认对话框如 `CoreServicesUIAgent` 有自己的 window id，可以正常扫描。
- menu-bar 应用（`LSUIElement=true`，比如 Utterfinch）启动时主窗口可能在屏幕外。`ui-scan --app` 找不到屏幕上的窗口时会带警告回退到最大的 layer-0 离屏窗口；`ui-ax windows` 会显示 `onscreen=0/1`。原生控件用 `ui-ax`，读文字用 `ui-scan --window-id`；指针点击到不了离屏窗口。
- `--app` 选的是可见的 layer-0 窗口中面积最大的那个，匹配所有者名或标题（不区分大小写）；没有 on-screen 候选时会回退到最大的离屏 layer-0 窗口（高度 ≥ 100）。有多个窗口时用 `--window-id`。
- `ui-scan` 底层是 Vision OCR，不是多页 PDF 解析器，也不适合手写密集的表单。

## 文件

- `scripts/ui-scan.swift` — 抓图、Vision OCR、Core ML 检测、合并、文本/JSON 输出。
- `scripts/ui-act.swift` — 单窗口的点击/输入/按键/等待/waitTitle 执行器，加上 `clickText`/`waitText` 内部扫描。
- `scripts/ui-ax.swift` — 原生 AX 助手（`windows`、`dump`、`click`、`set`、`wait`），支持离屏窗口。
- `scripts/ui-app.swift` — 带真实就绪等待的 launch/quit/activate/status。
- `scripts/install.sh` — 固定版本下载、校验、四个二进制的编译和安装。
- `bench/scan-bench.py`、`bench/flow-bench.py`、`bench/README.md` — 可重复的扫描/流程时间、字节和粗略 token 估算基准。
- `SKILL.md` — 给 agent 的使用说明和路由规则。
- `README.md`、`README.fa.md`、`README.zh-CN.md` — 英文、波斯文和中文文档。
- `THIRD_PARTY_NOTICES.md` — 模型来源与许可证说明。

## 许可证与署名

本仓库中的自研代码和文档采用 **Local-Eyes Restricted Commercial License 1.0（LERCL-1.0）**，全文见 `LICENSE`。这是 source-available 许可证，不是 OSI 认可的开源许可证，因为商业使用权保留给版权人。

- 允许为非商业目的使用、复制、修改和分享代码，但必须保留署名和链接。
- 将代码的全部或任何部分用于商业产品、App、服务或工具（包括销售、收费授权、订阅、广告变现或企业内部业务使用）的权利只属于 **Morteza Bahmani（@mortezabahmani）**。其他人必须事先取得他的书面许可并签订单独的商用协议；可在 GitHub 联系 `@mortezabahmani`。
- 任何人在项目或代码中使用本项目的任何部分，必须在项目 README/文档以及复制或修改过的源文件头部（或随源码分发的 `NOTICE`/`CREDITS` 文件）注明 **Morteza Bahmani (@mortezabahmani)** 并附上链接 **https://github.com/mortezabahmani/local-eyes**，保留 `LICENSE` 文件，并说明是否修改过文件。
- 建议的署名文字：`Based on local-eyes by Morteza Bahmani (@mortezabahmani) — https://github.com/mortezabahmani/local-eyes — used under LERCL-1.0; commercial use requires permission.`
- Rocuronium 检测模型权重采用 Apache-2.0 许可证，由安装脚本从 Hugging Face 下载，不包含在本仓库中；第三方组件仍受各自许可证约束，详见 `THIRD_PARTY_NOTICES.md`。
