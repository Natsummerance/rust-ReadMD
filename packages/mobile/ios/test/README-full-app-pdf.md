# 完整 iOS App PDF 原生验收

当前为准备工具，不能当成已运行证据。仅使用父任务明确冻结的新候选。被撤销候选不得安装或复用其通过记录。本文中的命令分阶段执行；准备命令不会启动设备或编译 App。

`FullAppPDFExportUITests.swift` 驱动外部提供的完整 `org.readmd.mobile` App。它不注入 JavaScript、不伪造 bridge/delegate、不更改产品工程。系统 Files 选中后仍有“打开”确认时执行真实确认。三例必须各用一个工作区新建的 375pt 专用模拟器；不得使用默认 device set、个人设备、用户文件或模型。

## 准备

在工作树根目录执行，参数使用本次工作区及已核验的旧证据字体目录：

```sh
python3 packages/mobile/ios/test/prepare-full-app-pdf-qa.py prepare \
  --workspace-root "$readmd_workspace" --font-source "$locked_font_source"
```

命令返回独占的 `.readmd-local/ios-full-pdf-qa-*` 目录，包含所有权标记、三份隔离空 device-set 目录、XCTest 工程、合成 Markdown/彩色 PNG 和锁定字体副本。原字体不修改。7 个材料文件每次按产品 `fonts-2026.10.10-universal.lock.json` 的精确长度及 SHA 核对；OFL 与 NOTICE 一起保留。不会制造 manifest/安装 receipt，不注册系统字体。此预置属于测试条件，**不能证明普通用户开箱已有中文 PDF**。

待新候选给出后执行 `verify-candidate RUN APP --binary-sha256 SHA --boot-sha256 SHA`，只读核对 bundle、二进制、包内 boot 及字体锁。不一致立即停止。

## 每例运行条件

获得最终运行授权后，在 `RUN/cases/{saved,cancel,pending}/device-set` 中创建各自全新 iPhone SE 375pt 设备；使用显式 `simctl --set`，所有命令指定本例 UDID。安装冻结 App 后，在 App **尚未运行** 时获得该 App 私有容器路径并执行：

```sh
python3 packages/mobile/ios/test/prepare-full-app-pdf-qa.py stage-case RUN CASE CONTAINER
```

助手只接受本例 device-set 内标准 App 容器，拒绝已有测试文档、已有字体安装、符号链接、越界及任何覆盖。仅把已核验字体材料写入 App `Library/Application Support/capabilities/managed-v2/fonts/2026.10.10/`，文档写入其 Documents。不要拷贝旧 profile、settings、令牌、书签、安装回执或个人数据。

XCTest 先打开完整 App 的插件中心，要求实际返回的“Chinese publication fonts · Installed”；该标签来自真实 `status` 目录校验及字体 probe，busy/未安装不会符合。之后中文导出仍须经过真实 `ensure('fonts')`、快照运行身份核验和资源 lease。仅文件存在不计 ready，选择器未出现也不自动改为 ASCII 或换引擎绕过。

待审例还需父任务提供本轮匹配源码的现成 macOS kernel 及其 SHA：

```sh
python3 packages/mobile/ios/test/prepare-full-app-pdf-qa.py seed-pending RUN CONTAINER \
  --kernel-bin MATCHING_HOST_KERNEL --kernel-sha256 SHA
```

该独立 fixture 步骤使用真实 MCP `readmd_review_document` open/propose 创建一条合成 AI 来源待审，保留其 ID 摘要和源文件字节；不调用 AI、不直接写 SQL。必须在完整 App 未运行、全新 review store 时执行。缺少匹配的 host kernel 时单列“待审种子阻断”，不得伪造 SQLite 数据或把 clean 用例冒充待审。此测试不证明真实 AI 提案生成界面。

仅构建专属 XCTest runner，使用准备目录下 `runner-project/FullAppQA.xcodeproj`、scheme `FullAppQA`、独占 derivedData；不构建产品 App、不调用 Cargo、不联网下载。构建生成的 `.xctestrun` 用以下命令绑定当前冻结候选、单项方法及合成源文本，再以本例显式 device-set/UDID `test-without-building`：

```sh
python3 packages/mobile/ios/test/prepare-full-app-pdf-qa.py configure-runner RUN CASE CONTAINER GENERATED_XCTESTRUN
```

各例只执行一遍，保留首次失败的原始 xcresult、日志、截图和 AX。XCTest 超时须区分实际界面失败与 wait-for-idle；不得重复盲试或放宽数据断言掩盖失败。

## 验收和证据

- `saved`：真实 Files 导入合成中文 Markdown → 原生编辑 → Rust PDF 导出 → Files Save → 真实成功与草稿保留提示 → 终止并冷启 → 恢复正文 → 继续编辑。成功回调必须已通过产品目标 SHA 回读。
- `cancel`：同样生成实际 PDF，取消真实系统选择器；不生成 PDF、不显示成功，冷启仍恢复本次未保存内容。
- `pending`：显示明确待审拒绝，只提供查看修改/取消，不出现 Save；取消后冷启仍有同一提案和正文。不得接受审阅或覆盖原始 Markdown。

每例完成或首败后、删除设备前执行 `archive RUN CASE CONTAINER`。仅复制合成 Markdown、唯一实际导出 PDF 和 review.sqlite3 的一致只读备份；不读取 auth/settings/bookmark。报告独立核对原件字节、正文中两次原生编辑标记、待审 ID/decision、无 save intent；`ui_passed` 故意留空，由 xcresult 决定。缺失/失败证据不得改记通过。若失败发生在 review store 创建前，可先按白名单手动保留已存在材料，不能读其他 App 数据补齐。

保存例对复制后的 `RUN/cases/saved/retained/actual-export.pdf` 使用 `PDFArtifactCheck.swift RUN PDF`：以 macOS PDFKit 独立加载 ≤32 MiB 的实际文件，计算精确 SHA/长度、页数、中文和英文文本，并导出每页 PNG、检查合成红蓝图可见。使用工作区私有 Swift module cache。公式的分数、根号和上下标还必须审查这些真实页图；自动检查不会把“有 PDF 头/有公式邻近文字”伪装成公式排版通过。

这证明的是实际产物被独立 PDFKit 重新读取；若没有真实打开 Files/Quick Look，不记录系统默认查看器验收。ReadMD iOS 内 PDF 阅读依赖不可用的 PDFium，亦不计通过。真机、iCloud、第三方 provider、超大文档和任意数学扩展不在这个最小切片中。

归档后关闭并删除本例专用 UDID，再确认其自有 device-set 为空，删除这些 device-set 和 runner 派生产物。保留必要证据、字体授权/摘要及首次失败。不得停止其他设备、默认服务、用户任务或 LLM。
