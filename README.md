<img align="right" width="90" src="docs/icon.png" alt="基米奈的紫色猫咪图标">

# 基米奈桌面版

一个用来学数学和编程的 macOS 应用。遇到不懂的地方，可以直接点回答里的数字、公式或那一行代码，带着当前步骤继续问。

[离线体验](#离线体验) · [编译桌面版](#编译桌面版) · [服务与配对](Core/README.md) · [安卓版](https://github.com/wangyuzhao0118-sketch/kiminai-phone)

## 右上角的 7 是怎么算出来的？

点一下结果里的 **7**，就能看到 A 的第 1 行和 B 的第 2 列。按「上一步」回到第一次累加，再切到「代码联动」，看看 `i`、`j` 和 `k` 分别在什么时候变化。

<img src="docs/matrix.png" width="546" alt="矩阵乘法卡片，选中结果 7 后，高亮了 1、2 和 1、3 两组数。1 × 1 + 2 × 3 = 7。">

## 离线体验

在 Mac 的终端里运行下面几行。有 Python 3.9 或更新版本就能生成示例，无需安装 Rust 或登录模型账号。

```sh
git clone https://github.com/wangyuzhao0118-sketch/kiminai-desktop.git
cd kiminai-desktop
python3 scripts/study.py --demo
open target/matrix.html
```

- **矩阵**　点开 7，改一个数，或拖动向量观察特征方向。点「局部追问」会在页面下方生成草稿。
- **梯度下降**　打开 `target/gradient.html`，把学习率从 0.25 改成 1.1，看迭代为什么会发散，再逐行运行同一段示例。
- **其他练习**　打开 `target/playground.html`，试试导数、积分、概率和傅里叶级数。

生成的 HTML 可以单独保存。示例在浏览器本地运行，不会发送追问。Python 回放只支持教学用的语法子集，详见 [trace.js](study/trace.js)。

## 编译桌面版

需要 Apple 芯片 Mac、macOS 13 或更新版本、Xcode 命令行工具，以及支持 2024 edition 的新版稳定版 [Rust](https://www.rust-lang.org/tools/install)。在仓库根目录执行以下命令。首次构建需要联网下载 Cargo 依赖。

```sh
./bundle.sh
open target/基米奈.app
```

构建脚本会生成学习页面、编译客户端和辅助程序，最后做本地临时签名和校验。生成的 App 可以拖到「应用程序」中。**构建本身不会安装后台服务。**

### 第一次聊天

1. 在准备运行服务的 Mac 上安装并登录自己的 [AGY 命令行工具](https://antigravity.google/docs/getting-started/?tab=cli)。想使用 Claude 时，再安装并登录 Claude Code。请保持该 Mac 的图形桌面会话已登录，并确认有 `/usr/bin/screen` 和 `/usr/bin/python3`。
2. 打开「服务与配对」，选择本机，点「安装或更新」，完成后点「连接这台 Mac」。服务通过用户登录项运行，默认仅接受本机连接。首次使用建议先采用这个设置。
3. 试着问「用交互矩阵讲一下 [[1,2],[3,4]] 乘 [[2,1],[1,3]]，右上角为什么是 7？」实际回答由所用模型决定。卡片格式见 [回答规则](Core/guide.md)。

桌面版自带独立服务，无需 Herdr Core。远程 Mac 和手机配对见[服务说明](Core/README.md)。已有客户端或服务的用户请先备份数据，通用版和自用版使用相同的应用标识与默认数据目录。

## 桌面版还能做什么

- **分开聊**　基米奈和 Claude 各有自己的对话、草稿和阅读位置。可以在一个窗口里切换，也能分开并排，按需查阅另一段对话。
- **边读边问**　展开公式推导、单步看变量、选一段文字或 PDF 内容追问。回到原文时可以接着读。
- **安排下一步**　日程建议可以直接在对话里修改和确认，随后在首页查看。后台任务和共用记忆有单独的处理流程。
- **按习惯调整**　可配置阅读方式、交互音效和音量，朗读使用系统语音。

## 账号、数据与视频中的区别

这是个人免费开源项目。实际聊天、后台任务和自动整理会使用你自己的模型服务，可能消耗额度。内容可能经相应的 CLI 发给模型提供方。使用前请阅读[数据与权限说明](SECURITY.md)。

视频展示的是作者的自用环境。公开版使用本仓库绘制的图标和状态图，不附带视频里的同人立绘、贴纸、私人语音、Teams 或浏览器控制插件。视频中的这类后台操作需要另行配置。

## 开发与测试

| 目录 | 内容 |
| --- | --- |
| [src](src) | Rust 与 GPUI 编写的窗口、对话、文档阅读和交互卡片 |
| [study](study) | WebKit 中的矩阵运算、数学实验和代码回放 |
| [Core](Core) | Python 本机服务、配对、任务、会话与记忆 |
| [mac](mac) | 用 Swift 绘制图标与通用状态图的源码 |
| [tests](tests) | 独立服务、数学、代码回放和 WebKit 交互测试 |

以下测试无需模型登录。JavaScript 单元测试需要 Node.js，WebKit 测试需要 Mac 图形桌面。

```sh
cargo test --locked
python3 -B tests/core.py
python3 -B tests/service.py
node tests/matrix.js
node tests/study.js
python3 scripts/study.py --demo
swiftc tests/study-web.swift -o target/study-web
target/study-web
target/study-web --matrix
target/study-web --answer
```

修改 `Core` 中的发布文件后，请先复核改动，再用 `python3 scripts/resources.py --update` 刷新清单。新增文件需显式加入 [打包脚本](scripts/resources.py) 的文件列表。运行 `python3 scripts/resources.py` 可单独检查清单。

## 许可与致谢

原创代码采用 [Apache-2.0](LICENSE)。数学排版使用 [KaTeX](https://github.com/KaTeX/KaTeX/tree/v0.16.22)，相关许可见 [MIT](study/vendor/LICENSE) 和 [SIL Open Font License 1.1](study/vendor/OFL.txt)。更多说明见 [NOTICE](NOTICE)。本项目与 Google、Anthropic 均无官方关联。
