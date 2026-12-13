# ReadMD V0.0.8

2026-12-12

## 12 月 13 日桌面更新

- **保存与审阅**　保存或另存成功时，自动通过已写入正文的 AI 修改。有手动修改的地方保留当前文字。取消、写入失败、未应用的建议和之后新增的修改仍可审阅。
- **插件工坊**　在文字识别分类搜索 PaddleOCR，可按需安装 [PaddleOCR-VL-1.8 离线包](https://github.com/Natsummerance/tool-ReadMD/releases/tag/paddleocr-vl-1.8-r1)。下载约 1.45 GB，安装后约 1.94 GB。安装器会做摘要校验和图像识别测试。原有识别方式仍可使用。
- **扫描识别**　在转换中选择文本、表格或公式，支持图片和扫描 PDF。表格或公式请单独裁剪，导入前核对数字、标点和上下标。
- **桌面界面**　调整 AI 助手、连接、会话历史、提示模板、修复详情和文中审阅操作，减少重复提示和分隔线。

## 在阅读的位置用 AI

读到陌生的词，选中它，点「解释」。想知道它和上一段有什么关系，可以在浮窗里继续问。关掉浮窗，阅读位置不变。

- **翻译与提炼**　默认译成界面语言，可临时切换。提炼要点时，助手会按要求保留关键数字、条件和否定词。
- **划词批注**　把原句和自己的想法写成 Markdown 脚注，可回到标记处修改、删除。编辑预览中的批注随正文保存。
- **长文问答**　超过 12 万个 UTF-16 代码单元时，按问题选择相关段落，并保留开头、结尾和行号。助手会标明「节选」，应用回答只新建副本。连续问同一份文档时，减少重复发送的正文。
- **桌面界面**　统一侧栏、编辑栏和工具弹窗的布局、图标及焦点提示，改善窄窗口和从右向左的排版，修复桌宠预览。

选中文字不会自动发送。使用划词 AI 功能时，选文和本次追问会发送到你配置的服务。只写批注无需 AI。节选可能遗漏有关信息，引用前请核对原文。

## 下载与安装

[下载 V0.0.8](https://github.com/Natsummerance/rust-ReadMD/releases/tag/V0.0.8) · [SHA-256 清单](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.8/SHA256SUMS.txt)

桌面版支持 Windows x64、macOS 13+（Apple Silicon 与 Intel）和 Linux x86_64。VS Code 扩展和 MCP 配置包同步更新到 0.0.8。先保存文档、退出旧版，再替换应用。

macOS 包使用 ad hoc 签名，未经 Apple 公证。首次打开如遇系统拦截，请先核对来源和摘要，再参照 [Mac 安装说明](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.8/release/macos-install.md) 操作。

## English

Select text to translate, explain, summarize or ask follow-up questions in place. Selecting alone sends nothing. Save a quote and your own note as a Markdown footnote without using AI. For long documents, ReadMD sends labeled excerpts with line numbers and opens a separate copy when you apply the reply. This release also refines desktop sidebars, dialogs and keyboard focus.

The macOS builds use ad hoc signatures and are not notarized. Verify the checksum and follow the [installation guide](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.8/release/macos-install.md).

---

# ReadMD V0.0.7

2026-11-19

本版围绕“先阅读、再编辑、明确保存”更新本地文档工作流：原版页面阅读、表格与出版、共享建议合并，以及连续关闭、恢复和任务取消的保护共同升级。桌面应用、VS Code 扩展与 MCP 配置包统一为 `0.0.7`。

## 本版更新

- **PDF／Office 先阅读，再提取**：PDF 默认以原版页面阅读，编辑原 PDF 与提取 Markdown 分别进入。DOCX、PPTX 增加只读原排版阅读；提取时报告修订、公式、演示效果等格式损失，保护原件与已有同名 Markdown。
- **表格编辑与出版**：支持矩形合并、拆分、单元格属性、行列尺寸和合并区域复制粘贴，保留单元格 Markdown 与撤销历史。PDF、DOCX、PPTX 输出按各自支持范围保留布局、尺寸和样式。
- **保存、恢复与批量任务**：改进快速连续关闭标签、编码转换确认、图片资源和编辑历史的跨目录另存、待审修改撤回。批量转换和媒体任务保留持久回执与恢复状态，取消、失败、过期结果和保存成功分别处理。
- **共享审阅与绘图**：建议发生冲突时，可对照原文、当前内容与建议手动合并，保留提案和决定历史；合并草稿可离线恢复，结果通过明确保存写入文件。新增绘图入口与 SVG 保存、重开、撤销和恢复。
- **开发者与 AI**：多文件 OpenAPI 支持本地引用、源映射、生成和更新；依赖文件变化后拒绝旧预览。VS Code 增加 OpenAPI 审阅更新及默认关闭的行内 AI 补全。JSON 与流式聊天共用取消和历史提交规则，失败、取消和隐私聊天不保存部分历史。
- **界面与语言**：修复语言切换、恢复按钮和编码确认提示；改善画布、原版阅读及表格在三种主题下的样式。46 语言的键、占位符和限定保存流程经过检查，部分新增工作流提示仍使用英文。

- **发行收尾**：修复 Windows 旧进度回执读取时的新回执提交，保留重试中已完成的输出；SSE 流式聊天在接收端读取停滞时可取消所属写入与连接。Office 运行时按实际依赖闭包补齐并校验锁定版本的第三方许可通知。

## 2026-11-20 图表阅读与 AI 修复（已自动发布）

<!-- readmd-autopublish:start -->
本轮图表阅读界面与 AI 修复已自动发布。全部十份桌面／集成包来自同一完整源码 [`f6267fdf820135bcb2b2f2dd56313e0ee2160646`](https://github.com/Natsummerance/rust-ReadMD/tree/f6267fdf820135bcb2b2f2dd56313e0ee2160646)；[发行 CI](https://github.com/Natsummerance/rust-ReadMD/actions/runs/44750315786) 与 [PET 三系统检查](https://github.com/Natsummerance/rust-ReadMD/actions/runs/44750341039) 均通过。应用保持 0.0.7，随包伴读组件为 1.0.2。
<!-- readmd-autopublish:end -->

本轮源码让阅读中的图表直接融入正文，源码与复制控件默认折叠。渲染失败时提供错误定位和本地修复预览；用户可主动把当前图表及诊断发给已配置 AI，生成可编辑候选，先预览再提出待审修改，最后明确保存。

## 2026-11-20 Vega-Lite 阅读修复（包含在本轮构建中）

阅读视图恢复 Vega／Vega-Lite 图表的离线矢量显示，使用随包解释器，无需系统 Node。本机已验证无 Node PATH 下三张图表均正常显示。

## 2026-11-20 桌宠恢复源码（包含在本轮构建中）

App 保持 0.0.7，随包伴读组件升级至 1.0.2。Mac 桌宠完全离屏时自动找回可见位置并保存，已有安装可升级；启动失败说明跟随已选语言。本机同产品源码的签名候选已验证旧版升级、离屏找回、重开与原生冷启动。正式四平台包由绑定的发行 CI 生成并接受已有发布验收。

## 2026-11-20 第一轮排版发布记录

完整构建提交：[`43905601f2a0ae747f4000aad8e69a80e955ce7c`](https://github.com/Natsummerance/rust-ReadMD/tree/43905601f2a0ae747f4000aad8e69a80e955ce7c) · [同一提交的源码 ZIP](https://github.com/Natsummerance/rust-ReadMD/archive/43905601f2a0ae747f4000aad8e69a80e955ce7c.zip) · [发行 CI](https://github.com/Natsummerance/rust-ReadMD/actions/runs/44669807015)。全部十份桌面／集成包从这一轮构建提取，版本仍为 0.0.7。已安装早期 V0.0.7 的用户请重新下载本轮包，正常退出应用后更新安装。

- **五套原生 PPTX 设计**：合流（Confluence）、万象光场（Lightfield）、浮光（Pearl）、液相（Chrome）、在场（Field）。每套使用独立的原生图形、主题、母版与布局，正文和表格保持可编辑；保留适用的原生动画，静态预览不代表动画播放。液相使用重新制作的连续流体画面，并保留两种原蓝黑背景；在场使用重新选取的海岸照片。设计来源、素材记录及内嵌方式见[模板说明](rust/readmd-kernel/templates/pptx/README.md)。
- **三种 HTML 阅读版式**：出版阅读、技术文档、长文杂志。预览与独立 HTML 共用正文投影、排印、颜色、脚注及目录逻辑；布局按自身可用宽度适配，长代码与宽表格局部滚动，打印时展开为连续正文。原有离线 HTML 全屏演讲继续单独提供。
- **同版下载替换**：应用及集成版本仍为 0.0.7。实际构建源码由本次成功发行 CI 单独记录，原 V0.0.7 标签固定在 `76c7e22921fdfb926c5a0c678d65e0dc666d5e2e`。十份桌面／集成包与 SHA256SUMS.txt 全部暂存认证后再替换，旧文件保留至新下载完整校验结束。

## 下载与安装

| 平台 | 文件 |
| --- | --- |
| Windows 10/11 x64 | [安装包](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMDSetup-windows-x64.exe) · [完整便携 ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMD-windows-x64.zip) |
| macOS 13+ · Apple Silicon | [DMG](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMD-macos-arm64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMD-macos-arm64.zip) |
| macOS 13+ · Intel | [DMG](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMD-macos-x64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMD-macos-x64.zip) |
| Linux x86_64 | [DEB](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMD-linux-x86_64.deb) · [tar.gz](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/ReadMD-linux-x86_64.tar.gz) |
| VS Code 扩展 | [readmd-vscode-0.0.7.vsix](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/readmd-vscode-0.0.7.vsix) |
| MCP 文档与连接模板 | [readmd-mcp-server-0.0.7.zip](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/readmd-mcp-server-0.0.7.zip)；使用桌面主程序的 `--mcp` 入口 |
| 完整性校验 | [SHA256SUMS.txt](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.7/SHA256SUMS.txt) |

替换旧版前先退出应用。Windows 便携版须完整解压并保留目录结构；Windows 桌面需要 WebView2。Linux 桌面需要 GTK3／WebKitGTK 4.1 等系统运行库。Windows／Linux ARM64、AppImage、HarmonyOS／OpenHarmony 不在本版下载资产内。

**Mac 使用免费 ad hoc 签名，未使用 Developer ID，未作 Apple 公证。** 首次打开可能被 Gatekeeper 拦截。按 [Mac 安装说明](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.7/release/macos-install.md)在“系统设置 → 隐私与安全性”中仅允许 ReadMD 打开。

## 能力与支持范围

桌面包随平台提供 Office 阅读运行时与离线 PDFium 包，应用按需准备资源。运行应用无需安装 Python 或 Microsoft Office。Office 原排版视图使用随包排版引擎，复杂文档可能与 Word／PowerPoint 显示不同；PDF 编辑和表单、签名、权限，以及各输出格式均按具体支持范围处理。PPTX 公式保留为图片，并在备注保存源码。非 Windows 的多文件引用重命名继续保留既定安全限制。

OCR、Typst、出版字体、代码运行时及音视频转写依实际平台能力包提供。转写需要匹配平台的 FFmpeg、Whisper 引擎与模型；**这两个独立离线包未包含在本次十份桌面／集成资产中**。本轮媒体包实际操作覆盖 macOS ARM64，其他平台以可获得的包及能力状态为准。网页、AI、邮件等联网操作需要主动调用并配置服务。

## 验证记录

第一轮排版成品检查覆盖五套 PPTX 与三种 HTML 的真实导出、30 页 Office 渲染、HTML 27 种视口组合及 39 项 Rust 定向回归。正式 Apple Silicon ZIP（SHA-256 `fc957c03434ef6d7c76ebae66409a52d0950826c5b6d84f0ed256e37ec7c53fa`）已完成两次本机原生冷启动／重开并更新安装；包内执行文件 SHA-256 为 `c5c53815a6e8b3d10e489abeafaa66d2614c2024b2971fdd7c43729aacde5823`。Windows／Linux 的证据来自 CI 上实际发行二进制的生命周期与图像导出回归，Intel 来自 Mac CI 构建、签名与封包检查。

2026-11-19 首次发布的 Mac 本机候选在 ARM64 上完成六组共 **244 项原生检查**，涵盖关闭与恢复、六格式导出、候选 ZIP 冷启动／重开和 V0.0.6 隔离会话升级。归档内的生产二进制另通过 46 语言保存编码流程，页面异常为 0。[Mac 本机记录](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.7/docs/reviews/readmd-v007-macos-rc-2026-11-19.md)保留一次 WebKit 冷启动首败，以及未改包后成功的同包复测结果。

首次发布时，Windows x64、Linux x64、macOS Apple Silicon 和 Intel 的发行构建及质量门槛已通过，十份桌面／集成包与 SHA256SUMS.txt 的公开下载均已核对。该次正式 Apple Silicon ZIP 另完成正常系统冷启动与重开。[发行 CI](https://github.com/Natsummerance/rust-ReadMD/actions/runs/44559480050) · [发布验证记录](https://github.com/Natsummerance/rust-ReadMD/blob/main/docs/reviews/readmd-v007-published-2026-11-19.md)

[使用指南](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.7/README.md) · [English guide](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.7/README.en.md) · [历史更新](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.7/RELEASE_NOTES.md) · [问题反馈](https://github.com/Natsummerance/rust-ReadMD/issues)

## English

This source refresh places inline charts directly in the article and folds source/copy controls by default. Failures offer diagnostics and local repair previews. Users may explicitly send the current chart and diagnosis to their configured AI, edit and preview a candidate, submit it for review, and save explicitly.

The earlier layout refresh adds five native editable PPTX designs (Confluence, Lightfield, Pearl, Chrome and Field) and three HTML article layouts (Publication Reading, Technical Docs and Longform Magazine). All ten desktop/integration assets come from commit `43905601f2a0ae747f4000aad8e69a80e955ce7c`. The official Apple Silicon ZIP passed two local native cold launches/reopenings and was installed locally; Windows/Linux use actual release-binary CI regressions, while Intel uses Mac CI build, signing and packaging evidence.

V0.0.7 adds page-first PDF reading, read-only DOCX/PPTX layout views, merged-cell table editing, safer closing and recovery, manual resolution of shared suggestions, SVG drawing, multi-file OpenAPI updates and opt-in VS Code inline AI completion. Desktop, VSIX and MCP configuration packages share version `0.0.7`. Windows batch progress, cancellation under SSE downstream backpressure, and pinned Office dependency notices are included in the final release.

Downloads target Windows x64, Linux x64 and macOS Apple Silicon/Intel. Desktop bundles include matching Office and PDFium resources. Larger OCR, typesetting, font and media capabilities depend on platform packs; independent FFmpeg/Whisper packs are separate from these release assets. Mac packages use free ad hoc signing and are not Apple-notarized. The 2026-11-19 locally packaged macOS ARM64 candidate completed 244 native checks; build coverage and native/platform interoperability evidence are recorded separately in the links above.

---

# ReadMD V0.0.6

本版包含 V0.0.6 迁移分支的完整更新和本轮 Mac／导出收尾，延续原有简洁阅读与编辑界面。

- **正文审阅与恢复**：AI 修改进入工作正文并逐块审阅；审阅、保存和任务状态分开，保存与重启保留必要原文，保护手工修改及过期修订。
- **快照导出**：冻结正文、资源字节、参数及运行资源；成功提交产物后才确认与该快照匹配的待审修改。失败、取消和后续新修改不会被顺带同意。HTML、PDF、DOCX、EPUB、TeX、PPTX 及原有离线 HTML 演讲共用这一流程。
- **任务与第三批增量**：持久任务检查点、幂等与恢复边界；OpenAPI 本地引用、表格粘贴／对齐、转换预览和媒体时间位置等限定流程。Windows 支持范围内的引用重命名保留全组复核和恢复保护。
- **Mac 收尾**：保留中文路径、图片和文档链接修复；Mac PDF／DOCX 参考预览使用系统 Quartz 绘制真实页面，不再只显示占位文字。修复未使用的本地化提示框标题误触发字体安装的问题。
- **本地图片鉴权**：修复严格鉴权下阅读页和编辑预览的图片请求被拒绝。通过已有 API 读取实际字节，凭据不进入图片地址或复制的标记；切页和关闭后丢弃过期结果，保留原始图片及 Markdown 引用。
- **Mac 图标与原生菜单**：应用图标与右上角主页标志共用 Mac 圆角品牌图形；菜单栏使用透明单色的原版 M／箭头模板。Mac 顶栏、菜单与弹窗采用系统界面字体和轻量材质。真正的红黄绿窗口按钮、Dock 重开、隐藏／最小化、全屏／禅模式、文件与设置菜单共用既有保护；快速“新建→关闭”按顺序完成，不丢失关闭操作。
- **插件面板**：适配 Mac 窗口收缩、滚动与键盘操作，保留完整列表行，修复窄列挤压、动态文字先于语言加载和切换语言后未更新的问题；能力包详情按需展开。列出插件不再启动 OCR 或语音探测；启用配置与实际引擎验证分开。缺少当前平台适配的配置明确显示不可用，保留导入配置和卸载入口。
- **真实导出预览**：PPTX 预览与原生可编辑文件共用 16:9 分页布局；文字、列表、代码与表格可编辑，图片和备注保留，长内容自动续页。预览随窗口铺开，切回已看格式复用同一修订的受限缓存。原有离线 HTML 全屏演讲继续保留。TeX 显示实际生成源码。切换格式、取消和过期结果分别处理，保留正式 CSP 与真实鉴权。

## 安装与集成

Windows x64 提供安装包与完整便携 ZIP，Linux x64 提供 DEB／tar.gz，macOS Apple Silicon 和 Intel 分别提供 ZIP／DMG；VSIX 和 MCP 包与桌面版本同步。下载后按 SHA256SUMS.txt 核对完整性。中文出版字体等较大的能力继续通过已锁定的受管包按需安装或离线导入，不依赖宿主 Office／Python。

Mac 使用免费 ad-hoc 签名，没有 Developer ID 或 Apple 公证。首次打开按[安装说明](release/macos-install.md)在系统设置中仅对 ReadMD 允许打开；这不等于默认 Gatekeeper 放行。Linux 仍需要系统 GTK／WebKitGTK 运行库。

## 范围与后续

这是有边界的功能发布，不是完整 75 条能力合同的整项认证。非 Windows 多文件引用重命名仍在持久意图写入前明确拒绝；没有降级成有竞态的普通 rename。DOCX 预览是明确标注的共享布局参考，不是 Word 实际分页；PPTX 公式保留为图片并在备注保存源码，不冒充可编辑 Office 公式；完整 PowerPoint／WPS／Keynote 互操作矩阵仍待验。

复杂办公／PDF／媒体／数学出版长尾、真实多人长期运行、完整供应商故障矩阵及各平台完整原生认证延续到 V0.0.7。当前系统语音适配仅支持 Windows，Mac 的受管语音引擎仍在后续清单，不会因导入配置而显示成可用。原生、headless、构建和外部应用证据分别记录。具体范围见[本轮发布规格](docs/design/v006-release-closure-2026-10-30.md)和[V0.0.7 延续清单](docs/design/v007-carryover-2026-10-30.md)。

---

# ReadMD V0.0.5

本次围绕本地阅读、编辑和出版工作流升级，保留简洁界面。它交付已经实现并验收的增量，不表示完整 Office、所有科研排版组合或全部平台原生认证已经完成。

- **更顺畅的编辑与阅读**：单行自适应编辑工具栏、底部字数、统一控件、LOGO回主页；修复切入编辑后的首屏刷新与4K阅读内容宽度，完善禅模式与全屏联动。
- **公式可以直接编辑**：在渲染结果选择符号或结构槽位，使用可读 Math DSL；未完成输入集中恢复，保存正文与公式草稿分离。支持的公式可导出为 Word 可编辑 OMML、PDF 矢量公式或 EPUB MathML。
- **论文、书籍与通用输出**：共享元信息、引用和稳定编号，学术／书籍／通用预设与格式适配，科研图表与三线表，以及多个实际版式参数。文献、注释及复杂格式仍按各输出路径的支持范围处理。
- **能力按需安装**：小型核心能力直接提供，较大的排版、字体、OCR和PDF引擎通过用途、大小及许可明确的受管理包安装或离线导入。修复 Windows 长路径下的安装空间查询失败。
- **结果与限制更透明**：数学字体替换准确提示；不能保留的公式 Word 格式修订记录明确报告，源文档保持；段落底纹与边框的阅读处理不再破坏整篇出版投影。新增提示补齐46语言译文。
- **开发者集成**：文档诊断、工作区检索及受修订保护的文件操作复用 Rust 服务，VS Code 与 MCP 随桌面版本一起交付。
- **跨平台与发布安全**：修复 Unix 子进程继承导致能力租约迟迟不释放、macOS 系统临时目录别名被误拒绝的问题；SVG 渲染器使用路径映射重新离线构建，原生二进制也纳入打包前隐私检查。发布文件不包含个人 AI 配置、密钥或测试资料。

## 安装与更新

Windows x64 提供安装包和完整便携ZIP；便携版必须完整解压，不能只移动主程序。VS Code 提供 VSIX，MCP 使用同一主程序的 stdio 入口，不需要 Python。正式资产附 SHA256SUMS.txt。

macOS Intel／Apple Silicon及Linux x64由既有CI管线构建；构建结果与完整原生交互验收分别记录。Windows是本次本机主要实测平台；其他系统没有被冒称全面实测。macOS包未作Apple公证，Linux桌面仍需要其系统GTK／WebKitGTK运行库；重型离线能力包仅在实际提供并验证的平台开放。

## 已知边界与下一版本

完整数学字体换入、theme／修订、任意OMML／CSL／复杂分页、正式TeX能力包、跨应用互操作和全部平台认证仍在验收清单。第四批持久正文审阅、多轮AI Harness、协作及其他深化场景进入V0.0.6。不支持的输出明确报告并保护原文和旧目标，不能把“生成文件”当成跨应用认证。

发布说明对应本轮候选证据及 docs/design/v005-release-scope-2026-10-25.md。历史统计、模拟接口和构建成功不替代当前真实验收。

---

# ReadMD V0.0.4

本次版本整合桌宠、编辑保存、功能面板、原生窗口与完整演示网站的升级。程序、安装包和更新检查统一使用 `0.0.4`，更新源切换到 `Natsummerance/rust-ReadMD`。

- **全模块 UI/UX 精修**：表单使用单滚动主体、固定标题及操作区，低频参数折叠；完善转换与图片空状态、搜索导航和共享链接复制。修复重复插入、取消表格仍修改文档、自定义内容被覆盖、OCR 失败计数、网页取消反馈和原生焦点丢失；图片保存防止重复提交，失败可重试，异步结果不会改写已变化的文档。全部 29 个对话框经过三主题、五语言及两种窗口尺寸检查，详情见 `docs/reviews/readmd-uiux-2026-10-06.md`。

- **桌宠**：Rust 原生拖动与输入响应；BongoCat 的键盘、鼠标和敲击交互；原有精灵图与 Live2D 保留各自的互动机制。缩小窗口和尺寸范围，恢复角色预览、点击互动、文件拖入及右键菜单，支持选择是否置顶。
- **编辑与保存**：只在内容实际变化时提醒保存。编辑副本、格式转换与 AI 修改保留原件；增加草稿恢复、历史版本、撤销与替换冲突检查，避免未经确认覆盖文件。
- **AI、导出与插件**：精简设置面板，提供连接反馈，密钥不回显；完善导出预设和预览一致性；优化插件搜索、安装、卸载及开关持久化。
- **原生窗口**：统一原有 ReadMD LOGO，自定义 Windows 标题栏，将全局操作收进上方菜单；完善托盘驻留、热启动和默认打开方式入口。
- **功能验收**：按 104 条功能流程、399 个静态控件、80 组动态交互和 100 个接口建立实现及验收清单。
- **演示网站**：沿用 Apple 风格进行精修，更新 104 段简短操作演示。画面只展示软件，不包含个人文件夹窗口、录制编号或提示浮层；字幕默认关闭，提供独立宣传视频素材清单。
- **发布修复**：修正下载链接、更新仓库和 Windows 便携包匹配；桌宠运行时随安装包和便携包一同交付。锁定依赖，离线编译；附 SHA-256 校验清单。
- **本次修复**：移除桌宠上方的暗色覆盖层，恢复透明桌面；修正 Windows OCR 原图路径中的反斜杠，避免生成的 Markdown 图片链接失效。
- **AI 与桌面扩展修复**：模型发现改为使用当前保存的连接和安全凭据，支持 OpenAI 兼容、Anthropic 与本地模型服务，并准确反馈认证和网络失败；收紧 AI 输入区，统一为 14px 复选框。桌宠扩展安装到用户数据目录，避免安装目录权限导致启用失败，恢复重启后的运行方式，并保留真实失败状态。
- **生产场景复查**：修复 Windows 虚拟化安装目录下的资源拒绝、扫描 PDF 取消无效、损坏 Office 文档假成功、超宽表格的内存扩张，以及导出 HTML 重导入失败；限制启动索引工作量，避免大资料目录延迟窗口出现。真实资料副本与并发读写、冲突和批量转换压力检查见 `docs/reviews/readmd-production-audit-2026-10-06.md`。
- **编辑与语言精修**：编辑工具栏始终单行，根据窗口和当前语言收纳低频工具，字数与恢复状态移至底部；移除设置里的重复退出项。补齐 46 语言词库中的新增面板文案，修复预览标题、草稿状态和 AI 空态切换语言后遗留旧文本的问题。
- **图谱路径修复**：扫描文件在权限检查前统一规范路径，避免 Windows 临时目录别名和含 `..` 的合法工作区被错误跳过，保留原有目录边界检查。
- **桌面查找与替换**：编辑时搜索当前草稿，支持逐项替换和可撤销的全部替换；CodeMirror 加载失败时备用编辑器仍可使用。大批匹配明确提示上限，不静默替换一部分，原文件在保存前保持不变。
- **VS Code 与 MCP 升级**：工具箱分组折叠、完整中英文界面；异步识别已安装内核，修复握手、重连和取消。预览、公式及工程图表随 VSIX 离线打包，演讲主题和源目录图片生效；AI 只应用最终正文并保护期间发生的修改。MCP 提供 22 个工具，兼容当前逐请求发现及旧握手，补齐模型、真实导出预设、图表、结构化结果、参数校验、并发和消息上限。社区对照及实测边界见 `docs/reviews/readmd-community-upgrade-2026-10-07.md`。
- **演讲导出复验**：单文件导出移除外部字体请求，按需内嵌 Mermaid 渲染器，与公式、本地图片一起在断网浏览器中验证；不只检查文件是否生成。
- **后续发布**：发布流程从 `VERSION` 读取版本，核对标签与源码提交；内核、前端和 UI 的共享质量检查及全部打包任务通过后，才允许正式替换下载包。完整上传并校验全部新包后再替换旧包，最后更新校验清单与正式发布状态。

## 下载

| 平台 | 文件 |
| --- | --- |
| Windows x64 | `ReadMDSetup-windows-x64.exe` / `ReadMD-windows-x64.zip` |
| macOS Apple Silicon | `ReadMD-macos-arm64.dmg` / `ReadMD-macos-arm64.zip` |
| macOS Intel | `ReadMD-macos-x64.dmg` / `ReadMD-macos-x64.zip` |
| Linux x86_64 | `ReadMD-linux-x86_64.deb` / `ReadMD-linux-x86_64.tar.gz` |
| VS Code 扩展 | `readmd-vscode-0.0.4.vsix` |
| MCP 文档与连接模板 | `readmd-mcp-server-0.0.4.zip`（内核使用桌面主程序） |
| 完整性校验 | `SHA256SUMS.txt` |

Windows 便携版须解压整个 ZIP 后运行 `ReadMD.exe`；不要只移动其中的可执行文件。桌宠的全局键盘/鼠标监听和 BongoCat 敲击响应目前在 Windows 上可用，Linux/macOS 尚未提供全局输入监听。Linux 桌面版需要 GTK/WebKitGTK 运行库。macOS 包未做 Apple 公证。此版本不提供 Windows/Linux ARM64 或 AppImage；VS Code 扩展需要桌面内核，MCP 使用主程序的 `--mcp` 入口。

从旧版本迁移时请先下载本版本安装包或完整便携包；旧版本内部版本号与原有发布标签不一致。本版本建立统一的后续更新基线。

验证与功能证据见仓库 `docs/reviews/`。四个发布目标由 GitHub Actions 构建；Windows 原生交互已在本机验收。AI、邮件、联网转换等功能仍需要可用的服务配置，发布文件不包含用户密钥或私人资料。

---

This release upgrades native desktop pets, safe editing and recovery, AI/export/plugin panels, Windows chrome and tray behavior, and the Apple-style website with 104 privacy-reviewed immersive demonstrations. Release versions and update endpoints now consistently target this Rust repository. All desktop bundles include the verified Rust pet runtime and ship with SHA-256 checksums.
