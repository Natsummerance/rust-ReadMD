# 系统 Files 外部原件原生验收

准备完成不等于通过。等待主任务提供最终完整 `ReadMD.app` 后才执行；本工程不编译或注入 ReadMD/Rust，不依赖 fixture 版 Reader。

`OriginalProviderFixtureApp.swift` 是一个不同 bundle/container 的独立 UIKit App（`org.readmd.mobile.originalqa`），只在它自己的 Documents 内提供两个合成文件。系统本地 Files provider 将其显示为 **ReadMD Original QA**。ReadMD 必须从真实 `UIDocumentPicker(asCopy:false)` 选择该外部原件；禁止把文件拷入 ReadMD 私有目录、直接调用 API 赋予授权或伪造 picker delegate。

`OriginalProviderUITests.swift` 首批三个用例：

| 用例 | 实际操作与通过条件 |
| --- | --- |
| `testExternalOriginalBOMCRLFSaveAndReopen` | Files 选外部 UTF-8 BOM/CRLF/中文/emoji 原件，在真实编辑器输入；从保存前的可见编辑器独立生成预期字节。必须先收到真实保存提示，再由另一个 App 协调回读**同一外部原件**并精确匹配。关闭完整 App、重开并再进入编辑器，正文必须匹配。 |
| `testExternalChangeConflictsAndKeepsLocalDraft` | ReadMD 保留本地修改期间，切换到 fixture App，以真实 `NSFileCoordinator` 原子改写同一文件；保存须显示明确冲突文字（可为 toast，不强求弹窗且不得露出插值占位符）。原本地稿完整，还能真实继续输入，并进入系统另存 picker 后取消；最终外部新版本和继续编辑的草稿均保留。 |
| `testCancelOpenPickerKeepsUnsavedDraftAndOriginal` | 真实输入未保存草稿，打开 Files picker 后用系统 sheet 取消手势；本地稿和外部原件均不变。它不代表“正在发布时取消”已验证。 |

每例都必须使用新的专用模拟器与新的 ReadMD 容器。不要在同一 App 状态运行整个 suite，也不要为继续测试清空失败草稿。setUp 在重置外部 fixture **之前**检查完整 App 是新容器的欢迎页；不满足就失败，不自动丢弃旧文档。fixture 不会在启动时重置原件，tearDown 也只读取和截图。

侧栏的 Files 标签是切换按钮：已选中时再点击会关闭面板。脚本先等标签可触达，仅未选中才点击，再等 Open 按钮可触达；每一步保留控件树。取消必须等真实系统 picker 导航栏消失，不能因为被 sheet 遮挡的编辑器仍存在就判通过。

WebKit 的原生 AX 编辑器值可能比真实源文多一个末尾换行；脚本仅在第一次打开时确认这个差值，读取后移除该一个 AX 换行。磁盘 BOM/CRLF 的严格字节断言不做此处理。fixture 重新启动只等待前台可触达，不重置原件。

## 编译准备

只生成并编译测试 App/runner；不需要最终 App，不运行 Cargo，也不启动设备：

```sh
python3 packages/mobile/ios/test/build-original-provider-project.py /absolute/owned-preparation
xcodebuild -project /absolute/owned-preparation/OriginalProviderQA.xcodeproj \
  -scheme OriginalProviderQA -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath /absolute/owned-preparation/derived CODE_SIGNING_ALLOWED=NO build-for-testing
```

## 最终候选到位后

所有目录位于工作区 `.readmd-local`，设备必须自建于独立 `device-set`。每例新建 iPhone 13 mini（375pt），先安装最终完整 App，再运行**一个**指定用例。使用 `-DVTSimulatorSetLocation=/absolute/owned-run/device-set`，绝不传默认设备集或个人 UDID。示例：

```sh
xcodebuild -project /absolute/owned-run/OriginalProviderQA.xcodeproj \
  -scheme OriginalProviderQA -DVTSimulatorSetLocation=/absolute/owned-run/device-set \
  -destination 'platform=iOS Simulator,id=DEDICATED-UDID' \
  -derivedDataPath /absolute/owned-run/derived -resultBundlePath /absolute/owned-run/Results.xcresult \
  -parallel-testing-enabled NO -test-timeouts-enabled YES -maximum-test-execution-time-allowance 150 \
  -only-testing:OriginalProviderUITests/OriginalProviderUITests/testExternalOriginalBOMCRLFSaveAndReopen \
  CODE_SIGNING_ALLOWED=NO test
```

不依赖旧候选截图。每轮先记录最终 App 的 boot、可执行文件及相关源码 SHA；归档本轮 xcresult 原始截图/控件树。XCTest 的合成草稿全文和外部回读报告都设置为 `.keepAlways`。

## 首败和清理

本地 Files 的 security scope 可能不允许创建目标父目录临时文件，或不允许从 App 私有同卷暂存做跨目录 replace。真实失败必须报告为**受限/失败**，不能改写成“已保存内部副本所以通过”，也不能临时扩大目录权限绕过。保存提示成功但独立原件字节不匹配同样失败；原件已变化但最终收据未确认也不算成功。

先保留首败 screenshot/tree、可见本地稿和外部原件字节，再做任何清理。可用 `archive-original-provider-evidence.py OWNED-RUN READMD-DATA-CONTAINER FIXTURE-DATA-CONTAINER` 归档外部合成文件和一致的 `review.sqlite3`（含待审/恢复 intent/新 provider 表），不读取令牌、设置或系统 bookmark。默认仅接收脚本所在 checkout 的 `.readmd-local` 内的 run；linked worktree 若将证据放在主工作区，须加 `--workspace-root WORKSPACE` 显式指定该工作区根，不能传任意用户文档目录。调用前在自有 run 根写 `.owned-original-provider-qa` 标记，并核对两个容器都位于该根的 `device-set` 内。

只有归档完成后才 shutdown/delete 自有设备，核对专用设备集为空，再删除其目录、runner、derived 和编译临时物。保留必要证据，不操作其他模拟器、用户文档或本地 LLM。

## 证据边界

历史诊断日志仍可用 `archive-provider-diagnostics.py` 做只读白名单归档；该离线工具不参与正式 App 运行。

原件保存完成后的书签维护使用 `readmdDocumentAccess` 消息 `{action:"refresh_after_save",path,document_id,operation_id}`。
前端必须先验证真实完整保存收据，并在释放本次保存的 scope pin 前等待此独立维护操作。Swift 还必须得到
`readmd_kernel_verify_provider_save(document_id, operation_id, path) == 1` 的原生 journal 证明，且当前仍持有该路径的授权 URL；
它只用这条原 URL 创建书签，绝不根据裸路径启动新 scope。新书签须立即解析为同 URL 且非 stale，再写入 UserDefaults 并回读；
旧记录保留为 fallback，维护记录有 256 条／1 MiB 上限。失败回 `{refreshed:false,reselect_required:true}`，不得改变已完成保存结果。
`DocumentBookmarkRefreshTest.swift` 验证核心的证明绑定、拒绝、回滚和引用平衡，使用注入式系统操作；真正修复是否成立，仍以完整 App
保存成功、独立外部回读及终止后 Files 书签重开共同验收，不将该单测冒充系统授权或磁盘持久性证明。

- 真实：系统本地 Files picker、真实 scope、完整 App UI、外部容器原件、另一 App 的协调写入、独立原件字节和 BOM/EOL 回读。
- 外部变化用例验证“保存前已变化”的冲突；没有伪造 provider 错误，也不证明覆盖了发布瞬间的并发竞态。
- 取消用例只取消打开 picker。未伪造权限到期、写入完成后报错、丢回执或断电；这些须后续真实故障验收或明确标注的故障注入测试。
- fixture 不是 iCloud 或第三方 NSFileProvider extension，不代表它们的权限、上传、协调或替换语义。
- chmod 只读文件不能可靠模拟目录/跨目录 replace 授权，所以本轮不拿它冒充 provider 权限不足测试。
- 本轮未创建/运行设备前，不得把原生验收记为通过。
