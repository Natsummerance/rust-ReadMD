<p align="center">
 <b>Languages</b>:
 <b>简体中文</b> |
 <a href="README.zh-TW.md">繁體中文</a> |
 <a href="README.en.md">English</a> |
 <a href="README.ja.md">日本語</a>
</p>

<div align="center">
 <img src="assets/icon-256.png" width="88" alt="ReadMD logo">

 # ReadMD (Pure Rust Edition)

 **Rust 原生内核的跨平台 Markdown 阅读器与编辑器**

 长文档语义分页 · 非破坏显示修复 · Office/PDF 原版阅读与提取 · 表格编辑与出版 · AI 审阅 · VS Code / MCP

 [官网](https://rust.readmd.asia) ｜ [V0.0.8 发布说明](release/release_notes.md) ｜ [赞助支持](https://ifdian.net/a/natsummerance)

 [![platform](https://img.shields.io/badge/Windows%2010%2F11%20%7C%20macOS%2013%2B%20%7C%20Linux-blue)](#下载与安装)
 [![i18n](https://img.shields.io/badge/languages-46-orange)](docs/i18n-language-reference.md)
 [![license](https://img.shields.io/badge/license-MIT-green)](LICENSE)
 [![release](https://img.shields.io/github/v/release/Natsummerance/rust-ReadMD)](https://github.com/Natsummerance/rust-ReadMD/releases/latest)
</div>

ReadMD 把阅读、编辑、格式转换与出版放在同一个本地工作流中。Rust 内核管理正文和保存，桌面界面使用系统 WebView，运行应用无需安装 Python 或 Microsoft Office。较大的排版、OCR、字体与媒体能力按平台通过受管理能力包提供，支持离线导入。

## 30 秒判断它适不适合你

| 你的情况 | ReadMD 的做法 |
| --- | --- |
| 文件超过约 8,000 行或 500 KB | 自动启用语义分页，目录与全文搜索跨页联动 |
| 表格缺分隔线或公式未闭合 | 在内存中修复显示；只有明确编辑保存才改写源文件 |
| 需要先看 PDF、DOCX 或 PPTX | 先阅读页面，再按需提取 Markdown；办公文档原排版视图为只读 |
| 需要整理复杂表格 | 合并／拆分单元格、调整行列尺寸、复制粘贴合并区域，并撤销修改 |
| 写论文、书籍或技术资料 | 使用引用、公式、定理块和出版预设，导出 PDF、DOCX、EPUB、HTML、TeX、PPTX |
| 希望 AI 帮忙修改 | 显式选择连接和模型，逐块审阅修改，保留草稿与恢复记录 |
| 在编辑器或 AI 客户端中工作 | 使用配套 VS Code 扩展和 Rust stdio MCP 入口 |

## V0.0.8 更新

可在插件工坊的「文字识别」中安装 [PaddleOCR-VL-1.8](https://github.com/Natsummerance/tool-ReadMD/releases/tag/paddleocr-vl-1.8-r1)，支持中文、表格和公式。模型在本机运行，无需 Python。

读到陌生术语，选中文字点 **解释**，再直接追问。需要翻译时默认译成界面语言，也可以临时换一种语言。只划选不会发送内容。

- **划词阅读**　翻译、解释、提炼要点和追问都在原处完成。关闭浮窗即可继续阅读。
- **随文批注**　把原句和想法存成 Markdown 脚注。阅读时确认写入，编辑预览中先保留为草稿。
- **长文问答**　超出长度限制时，按问题查找相关段落，附上行号并标出「节选」。这类回答只能应用到副本。
- **桌面界面**　统一阅读、编辑、侧栏和工具弹窗的图标、间距与键盘焦点，改善小窗口下的布局。

## 下载与安装

[全部资产与 SHA-256](https://github.com/Natsummerance/rust-ReadMD/releases/latest)

| 平台 | 下载 | 安装说明 |
| --- | --- | --- |
| Windows 10/11 x64 | [安装版](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMDSetup-windows-x64.exe) · [便携 ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-windows-x64.zip) | 便携版须完整解压并保留 assets 和运行库，再运行 `ReadMD.exe`；需要 WebView2 |
| macOS 13+ · Apple Silicon | [DMG](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-arm64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-arm64.zip) | 把 `ReadMD.app` 移入“应用程序”；见 [Mac 安装说明](release/macos-install.md) |
| macOS 13+ · Intel | [DMG](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-x64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-x64.zip) | 选择 x64 包，使用系统 WebKit |
| Linux x86_64 | [DEB](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-linux-x86_64.deb) · [tar.gz](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-linux-x86_64.tar.gz) | 需要 GTK3、WebKitGTK 4.1 等系统运行库；DEB 声明所需依赖 |
| VS Code／兼容编辑器 | [VSIX](https://github.com/Natsummerance/rust-ReadMD/releases/latest) | 安装桌面端后，从扩展菜单选择“从 VSIX 安装”；见[扩展说明](packages/vscode-extension/README.md) |
| MCP 客户端 | [MCP ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest) | 文档与连接模板；内核使用已安装桌面程序的 `--mcp` 入口 |

下载后可用 [SHA256SUMS.txt](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/SHA256SUMS.txt) 核对文件。替换旧版前先退出应用，个人文档无需移动。

Mac 包采用**免费 ad hoc 签名，未使用 Developer ID，未作 Apple 公证**。首次打开可能被 Gatekeeper 拦截；按[安装说明](release/macos-install.md)在“系统设置 → 隐私与安全性”中仅允许 ReadMD 打开。

本版发布目标为 Windows x64、Linux x64、macOS ARM64／Intel，并提供 VSIX 和 MCP 配置包。UOS、银河麒麟、Deepin 等系统的兼容性取决于系统运行库与对应实机记录。Windows／Linux ARM64、AppImage、HarmonyOS／OpenHarmony 不在本版下载资产内。

## 原版阅读与可选能力

桌面分发包包含匹配平台的 Office 阅读运行时及离线 PDFium 包。应用按需准备这些资源，功能状态会区分安装、探测和实际操作。Office 原排版视图使用随包排版引擎，复杂文档的显示可能与 Word／PowerPoint 有差异；提取为 Markdown 会明确报告不能保留的内容。

OCR、Typst、出版字体、代码运行时和音视频转写按实际平台目录提供。扫描 PDF 需要 OCR 与 PDFium；转写需要匹配平台的 FFmpeg、Whisper 引擎和模型。**FFmpeg／Whisper 独立离线包不包含在上表的桌面和集成资产中**。本轮媒体包实测范围为 macOS ARM64，其他平台以实际可获得的包和能力状态为准。

PDF 默认以阅读模式打开；选择“编辑原 PDF”后进入支持的编辑操作，保存前保留恢复与源文件冲突保护。PDF 表单、签名、权限及复杂 Office 往返按具体格式的支持范围处理。PPTX 公式保留为图片并在备注保留源码。

## 本地工作流与 AI

- 阅读、编辑与本地转换在本机进行；网页提取、AI、邮件等联网操作需要用户主动调用并配置服务。
- AI 结果可逐块审阅；失败、取消和隐私聊天不写入部分聊天历史。保存或另存成功后，已写入正文的 AI 修改自动通过。保存失败或取消时仍可审阅。
- 分享支持局域网阅读、编辑和建议审阅；共享内容在本地明确保存后才写入文档。
- 可使用 BibTeX 卡片、学术块、公式编辑、离线 HTML 演讲与桌面伴读宠物。桌宠全局键鼠监听以 Windows 支持范围为准。
- 提供 46 种界面语言；键与占位符有自动检查，部分新增工作流提示仍使用英文。

## VS Code 与 MCP

安装 [VSIX](https://github.com/Natsummerance/rust-ReadMD/releases/latest) 后，使用命令面板中的 ReadMD 命令进行预览、修复、转换、导出、工作区检索和 OpenAPI 文档更新。需要时将 `readmd.executablePath` 设为桌面可执行文件的绝对路径。行内 AI 补全默认关闭，可在受信任工作区中选择启用。详见[扩展文档](packages/vscode-extension/README.md)。

MCP 与桌面共用 Rust 内核，不需要 Python。把以下 `command` 替换为实际可执行文件的绝对路径：

```json
{
  "mcpServers": {
    "readmd": {
      "command": "/absolute/path/to/readmd",
      "args": ["--mcp"]
    }
  }
}
```

macOS 通常为 `/Applications/ReadMD.app/Contents/MacOS/ReadMD`；Windows 使用 `ReadMD.exe` 的完整路径，JSON 中反斜杠写作 `\\`。更多模板见 [MCP 说明](packages/mcp-server/README.md)。

## 验证与源码

### V0.0.7 · 历史记录

此前排版发布的正式 Apple Silicon ZIP 已在本机完成两次原生冷启动／重开，并更新安装。Windows／Linux 由 CI 中实际发行二进制的生命周期与图像导出回归覆盖；Intel 由 Mac CI 构建、签名及封包检查覆盖。

2026-11-19 首次发布的 Mac 本机候选在 ARM64 上完成六组共 **244 项原生检查**，包括关闭与恢复、六格式导出、候选 ZIP 冷启动／重开和 V0.0.6 隔离会话升级；另从归档中的生产二进制执行 46 语言的保存编码流程，页面异常为 0。[Mac 验证记录](docs/reviews/readmd-v007-macos-rc-2026-11-19.md)保留一次 WebKit 冷启动首败及同包复测结果。这里的检查范围与跨应用兼容性、各系统实机覆盖分别记录。

2026-11-19 首次发布时，Windows x64、Linux x64、macOS ARM64／Intel 的发行构建和共享质量检查已通过。该次正式 ARM64 下载 ZIP 另完成正常系统冷启动与重开，原测试文档字节保持；本次正式包与早期 244 项候选检查分别记账。见[发布验证记录](docs/reviews/readmd-v007-published-2026-11-19.md)与[平台矩阵](release/platform-matrix.json)。

### Rust

```sh
cargo build --locked --release --manifest-path rust/Cargo.toml -p readmd-kernel
```

桌面二进制位于 `rust/target/release/`。分发包还需要前端资源和平台运行时，相关脚本在 [tools](tools) 与 [scripts](scripts)。可选代码执行需要对应语言运行时。

[产品索引](https://rust.readmd.asia/llms.txt) · [完整产品资料](https://rust.readmd.asia/llms-full.txt) · [问题反馈](https://github.com/Natsummerance/rust-ReadMD/issues) · [MIT 许可](LICENSE)
