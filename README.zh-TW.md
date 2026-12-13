<p align="center">
 <b>Languages</b>:
 <a href="README.md">简体中文</a> |
 <b>繁體中文</b> |
 <a href="README.en.md">English</a> |
 <a href="README.ja.md">日本語</a>
</p>

<div align="center">
 <img src="assets/icon-256.png" width="88" alt="ReadMD logo">

 # ReadMD (Pure Rust Edition)

 **以 Rust 原生核心打造的跨平台 Markdown 閱讀器與編輯器**

 長文件語意分頁 · 非破壞顯示修復 · Office/PDF 原版閱讀與擷取 · 表格編輯與出版 · AI 審閱 · VS Code / MCP

 [官網](https://rust.readmd.asia) ｜ [V0.0.8 發行說明](release/release_notes.md) ｜ [贊助支持](https://ifdian.net/a/natsummerance)

 [![platform](https://img.shields.io/badge/Windows%2010%2F11%20%7C%20macOS%2013%2B%20%7C%20Linux-blue)](#下載與安裝)
 [![i18n](https://img.shields.io/badge/languages-46-orange)](docs/i18n-language-reference.md)
 [![license](https://img.shields.io/badge/license-MIT-green)](LICENSE)
 [![release](https://img.shields.io/github/v/release/Natsummerance/rust-ReadMD)](https://github.com/Natsummerance/rust-ReadMD/releases/latest)
</div>

ReadMD 將閱讀、編輯、格式轉換與出版放在同一個本機工作流程中。Rust 核心管理正文與儲存，桌面介面使用系統 WebView，執行應用程式無需安裝 Python 或 Microsoft Office。較大的排版、OCR、字型與媒體功能依平台透過受管理的功能套件提供，支援離線匯入。

## 30 秒判斷適不適合你

| 你的情況 | ReadMD 的做法 |
| --- | --- |
| 文件超過約 8,000 行或 500 KB | 自動啟用語意分頁，目錄與全文搜尋跨頁連動 |
| 表格缺分隔線或公式未閉合 | 在記憶體中修復顯示；明確編輯並儲存才改寫原始檔 |
| 需要先看 PDF、DOCX 或 PPTX | 先閱讀頁面，再依需求擷取 Markdown；Office 原排版檢視為唯讀 |
| 需要整理複雜表格 | 合併／分割儲存格、調整列高與欄寬、複製貼上合併區域，並復原修改 |
| 撰寫論文、書籍或技術資料 | 使用引用、公式、定理區塊和出版預設，匯出 PDF、DOCX、EPUB、HTML、TeX、PPTX |
| 希望 AI 協助修改 | 明確選擇連線與模型，逐區塊審閱修改，保留草稿與復原記錄 |
| 在編輯器或 AI 用戶端中工作 | 使用配套 VS Code 擴充套件和 Rust stdio MCP 入口 |

## V0.0.8 更新

可在外掛工坊的文字辨識分類安裝 [PaddleOCR-VL-1.8](https://github.com/Natsummerance/tool-ReadMD/releases/tag/paddleocr-vl-1.8-r1)，支援中文、表格和公式，模型在本機執行，無需 Python。

選取陌生的詞句，按一下 **解釋**，就能在原處繼續提問。翻譯預設使用介面語言，也能臨時切換。單純選取文字不會傳送內容。

- **閱讀工具**　在選取處翻譯、解釋、整理重點或追問，關閉浮窗即可繼續閱讀。
- **隨文註記**　將原句和想法存為 Markdown 註腳。閱讀時確認才寫入，編輯預覽中先保留為草稿。
- **長文問答**　超過長度上限時，依問題找出相關段落，標示行號與節選範圍。套用這類回答會另開副本。
- **桌面介面**　統一閱讀、編輯、側欄及工具對話框的圖示、間距與鍵盤焦點，改善小視窗配置。

## 下載與安裝

[全部檔案與 SHA-256](https://github.com/Natsummerance/rust-ReadMD/releases/latest)

| 平台 | 下載 | 安裝說明 |
| --- | --- | --- |
| Windows 10/11 x64 | [安裝版](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMDSetup-windows-x64.exe) · [可攜 ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-windows-x64.zip) | 完整解壓縮並保留 assets 與執行階段程式庫，再執行 `ReadMD.exe`；需要 WebView2 |
| macOS 13+ · Apple Silicon | [DMG](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-arm64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-arm64.zip) | 將 `ReadMD.app` 移至「應用程式」；見 [Mac 安裝說明](release/macos-install.md) |
| macOS 13+ · Intel | [DMG](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-x64.dmg) · [ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-macos-x64.zip) | 選擇 x64 套件，使用系統 WebKit |
| Linux x86_64 | [DEB](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-linux-x86_64.deb) · [tar.gz](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/ReadMD-linux-x86_64.tar.gz) | 需要 GTK3、WebKitGTK 4.1 等系統程式庫；DEB 列出所需相依套件 |
| VS Code／相容編輯器 | [VSIX](https://github.com/Natsummerance/rust-ReadMD/releases/latest) | 安裝桌面端後，選擇「從 VSIX 安裝」；見[擴充套件說明](packages/vscode-extension/README.md) |
| MCP 用戶端 | [MCP ZIP](https://github.com/Natsummerance/rust-ReadMD/releases/latest) | 文件與連線範本；核心使用已安裝桌面程式的 `--mcp` 入口 |

下載後可用 [SHA256SUMS.txt](https://github.com/Natsummerance/rust-ReadMD/releases/latest/download/SHA256SUMS.txt) 核對檔案。替換舊版前先結束應用程式，個人文件無需移動。

Mac 套件採用**免費 ad hoc 簽署，未使用 Developer ID，未經 Apple 公證**。首次開啟可能遭 Gatekeeper 阻擋；依[安裝說明](release/macos-install.md)在「系統設定 → 隱私權與安全性」中允許 ReadMD 開啟。

本版發行目標為 Windows x64、Linux x64、macOS ARM64／Intel，另提供 VSIX 及 MCP 設定套件。UOS、銀河麒麟、Deepin 等系統的相容性取決於系統程式庫與對應實機記錄。Windows／Linux ARM64、AppImage、HarmonyOS／OpenHarmony 不在本版下載檔案內。

## 原版閱讀與選用功能

桌面套件包含對應平台的 Office 閱讀執行階段與離線 PDFium 套件。應用程式依需求準備資源，功能狀態會區分安裝、探測和實際操作。Office 原排版檢視使用隨附排版引擎，複雜文件的顯示可能與 Word／PowerPoint 有差異；擷取 Markdown 時會明確回報無法保留的內容。

OCR、Typst、出版字型、程式碼執行階段與音訊／影片轉寫依實際平台目錄提供。掃描 PDF 需要 OCR 與 PDFium；轉寫需要對應平台的 FFmpeg、Whisper 引擎及模型。**FFmpeg／Whisper 獨立離線套件未包含在上表的桌面與整合下載檔案中**。本輪媒體套件實測範圍為 macOS ARM64，其他平台依實際可取得的套件與功能狀態為準。

PDF 預設以閱讀模式開啟；選擇「編輯原 PDF」後可進行支援的編輯操作，儲存前保留復原與來源衝突保護。PDF 表單、簽章、權限及複雜 Office 往返依各格式支援範圍處理。PPTX 公式以圖片保留，原始碼存於備註。

## 本機工作流程與 AI

- 閱讀、編輯與本機轉換在電腦上執行；網頁擷取、AI、郵件等連網操作需主動呼叫並設定服務。
- AI 結果可逐區塊審閱；失敗、取消和隱私聊天不寫入未完成的聊天歷史。儲存或另存成功後，已寫入正文的 AI 修改會自動通過。取消或儲存失敗仍可審閱。
- 分享支援區域網路閱讀、編輯與建議審閱；共享內容在本機明確儲存後才寫入文件。
- 可使用 BibTeX 卡片、學術區塊、公式編輯、離線 HTML 簡報與桌面伴讀寵物。桌寵全域鍵鼠監聽依 Windows 支援範圍提供。
- 提供 46 種介面語言；鍵與預留位置有自動檢查，部分新增工作流程提示仍使用英文。

## VS Code 與 MCP

安裝 [VSIX](https://github.com/Natsummerance/rust-ReadMD/releases/latest) 後，使用命令選擇區中的 ReadMD 命令進行預覽、修復、轉換、匯出、工作區搜尋與 OpenAPI 文件更新。需要時將 `readmd.executablePath` 設為桌面執行檔的絕對路徑。行內 AI 補全預設關閉，可在信任的工作區啟用。詳見[擴充套件文件](packages/vscode-extension/README.md)。

MCP 與桌面共用 Rust 核心，不需要 Python。將以下 `command` 換成實際執行檔的絕對路徑：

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

macOS 通常為 `/Applications/ReadMD.app/Contents/MacOS/ReadMD`；Windows 使用 `ReadMD.exe` 的完整路徑，JSON 中反斜線寫作 `\\`。更多範本見 [MCP 說明](packages/mcp-server/README.md)。

## 驗證與原始碼

### V0.0.7 · 歷史紀錄

此前排版发布的正式 Apple Silicon ZIP 已在本機完成兩次原生冷啟動／重開，並更新安裝。Windows／Linux 由 CI 中實際發行執行檔的生命週期與圖像匯出回歸涵蓋；Intel 由 Mac CI 建置、簽章及封裝檢查涵蓋。

2026-11-19 首次發行的 Mac 本機候選版在 ARM64 上完成六組共 **244 項原生檢查**，涵蓋關閉與復原、六格式匯出、候選版 ZIP 冷啟動／重開及 V0.0.6 隔離工作階段升級；另使用封存套件中的正式執行檔完成 46 語言的儲存編碼流程，頁面例外為 0。[Mac 驗證記錄](docs/reviews/readmd-v007-macos-rc-2026-11-19.md)保留一次 WebKit 冷啟動首敗與同包複測結果。這些檢查範圍與跨應用相容性、各系統實機覆蓋分別記錄。

2026-11-19 首次發行時，Windows x64、Linux x64、macOS ARM64／Intel 的發行建置與共用品質檢查已通過。該次正式 ARM64 下載 ZIP 另完成正常系統冷啟動與重開，原測試文件位元組保持；本次正式套件與早期 244 項候選版檢查分別記錄。見[發行驗證記錄](docs/reviews/readmd-v007-published-2026-11-19.md)與[平台矩陣](release/platform-matrix.json)。

### Rust

```sh
cargo build --locked --release --manifest-path rust/Cargo.toml -p readmd-kernel
```

桌面執行檔位於 `rust/target/release/`。分發還需要前端資源與平台執行階段，相關指令碼位於 [tools](tools) 及 [scripts](scripts)。選用程式碼執行需要對應語言執行階段。

[產品索引](https://rust.readmd.asia/llms.txt) · [完整產品資料](https://rust.readmd.asia/llms-full.txt) · [問題回報](https://github.com/Natsummerance/rust-ReadMD/issues) · [MIT 授權](LICENSE)
