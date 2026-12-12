# ReadMD V0.0.8 for macOS

2026-12-12

## 在阅读的位置用 AI

读到陌生的词，选中它，点「解释」。想知道它和上一段有什么关系，可以在浮窗里继续问。关掉浮窗，阅读位置不变。

- **翻译与提炼**　默认译成界面语言，可临时切换。提炼要点时，助手会按要求保留关键数字、条件和否定词。
- **划词批注**　把原句和自己的想法写成 Markdown 脚注，可回到标记处修改、删除。编辑预览中的批注随正文保存。
- **长文问答**　超过 12 万个 UTF-16 代码单元时，按问题选择相关段落，并保留开头、结尾和行号。助手会标明「节选」，应用回答只新建副本。连续问同一份文档时，减少重复发送的正文。
- **桌面界面**　统一侧栏、编辑栏和工具弹窗的布局、图标及焦点提示，改善窄窗口和从右向左的排版，修复桌宠预览。

选中文字不会自动发送。使用划词 AI 功能时，选文和本次追问会发送到你配置的服务。只写批注无需 AI。节选可能遗漏有关信息，引用前请核对原文。

## 下载与安装

- Apple Silicon：[DMG](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.8/ReadMD-macos-arm64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.8/ReadMD-macos-arm64.zip)
- Intel：[DMG](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.8/ReadMD-macos-x64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.8/ReadMD-macos-x64.zip)
- [SHA-256 清单](https://github.com/Natsummerance/rust-ReadMD/releases/download/V0.0.8/SHA256SUMS.txt)

面向 macOS 13+。退出旧版后，把 `ReadMD.app` 移入“应用程序”，个人文档无需移动。**本版使用免费 ad hoc 签名，未使用 Developer ID，未作 Apple 公证。** 首次打开可能被 Gatekeeper 拦截，请按[安装说明](https://github.com/Natsummerance/rust-ReadMD/blob/V0.0.8/release/macos-install.md)在“系统设置 → 隐私与安全性”中仅允许 ReadMD 打开。
