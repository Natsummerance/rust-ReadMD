# 移动 EPUB 副本导出检查

iOS 和 Android 共用 `export.js` 的 frozen snapshot → `artifact` → `ReadMDNativeSaveDocument` 路径。`artifact` 只运行现有 EPUB writer，不提交导出事务或接受待审修改。源文件、dirty、恢复草稿与审阅均保留；打开系统选择器前必须成功落盘恢复草稿。

Rust 对本进程新生成的 EPUB 检查大小、OCF 首项及 ZIP32 基础标记，并返回冻结 ID、MIME、大小和 SHA-256。JS 验证这些字段与实际字节，原生对封存传输摘要和目标回读摘要进行比较。两端宿主不新增 ZIP 解压器。缺受管字体或资源、取消、摘要不符与无法回读均不能显示成功。`MobileSave` 的回读摘要绑定封存时传入的字节，不因临时文件之后被改变而更新。

运行前端回归：

```sh
node --test ui-tests/export-review-snapshot.test.cjs
bash packages/mobile/android/verify-host.sh
```

真实 writer 测试须由共享 Cargo target 的当前所有者串行运行；设置 `READMD_EPUB_ARTIFACT_QA_DIR` 为本次独立检查目录，可保留 `frozen-mobile.epub`。不要并行运行 Cargo，不以 host 通过代替设备验收。生成后用 Python 标准库独立解包，验证 CRC、container、OPF、spine、章节和图片：

```sh
python3 packages/mobile/ios/test/check-epub-artifact.py /absolute/qa/frozen-mobile.epub
READMD_EPUB_ARTIFACT_QA_FILE=/absolute/qa/frozen-mobile.epub node --test ui-tests/export-review-snapshot.test.cjs
```

Android `ExportStoreCheck` 和 Swift `MobileSaveTest` 都接受额外的真实 EPUB 路径参数，验证该产物经过原生分块、封存、目标回读，以及同长度污染、截断和取消/清理保护。Swift host 测试须使用 macOS 的 Foundation/CryptoKit；受执行沙箱限制时 `NSFileCoordinator` 可能在未修改基线中也失败，须保留首败并在获准的执行环境运行，不删除协调读取或放宽校验。

手机端尚未接入系统另存的 DOCX、LaTeX、PPTX 和图片格式仍保留在格式列表中。执行时会在冻结、待审确认或调用桌面对话框之前说明当前设备暂不支持，并保留草稿；中英文使用明确文案，其他语言遵循现有英文回退，桌面行为不变。

这些检查不启动模拟器。实际系统选择器取消、提供方无法回读和 iOS/Android 设备上的保存仍需单独验收；本轮不重建 `boot`，不新增移动发布支持声明。
