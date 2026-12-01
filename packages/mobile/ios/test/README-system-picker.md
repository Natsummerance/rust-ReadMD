# 原生 Files 另存测试

`SystemPickerHarness.swift` 直接编译产品的 `Reader.swift`、`Documents.swift` 和 `MobileSave.swift`，通过主 frame 的真实 `ReadMDNativeSaveDocument` 桥打开 `UIDocumentPickerViewController`。测试项目继承产品 Info.plist 文档类型配置，使用独立 bundle ID 和测试根视图；不修改产品工程、不调用 delegate 伪造选择结果，也不使用 computer use。

`SystemPickerUITests.swift` 使用 XCTest 实际点击系统 Save、执行系统 sheet 取消手势，并独立读取测试 app 的 Documents 字节。覆盖：

- 新 Markdown：中文、UTF-8 BOM、CRLF 与 emoji 精确保存，返回 `saved` 和 `exportedCopy`。
- 取消：返回 `canceled`，没有生成新文件，既有夹具保持原字节。
- 同名文件：点击 Save 后不静默覆盖；取消后既有夹具完整，没有另造 Markdown 副本或误报保存。
- PDF：PDFKit 能解析的一页固定 PDF 夹具通过系统 Files 保存，目标字节精确一致，再收到成功回调。这仅验原生传输，不认证 ReadMD 的 PDF 排版渲染。
- HTML：含 UTF-8 BOM、CRLF、中文与内联图片的完整离线 HTML 夹具，实际点击 Files 保存后独立回读全部字节，再核对成功回调；取消时没有新增 HTML 文件或误报保存。这仅验原生传输，不认证后端 HTML 导出器或完整 App 前端流程。

每项还检查恰好一次回调和 `ReadMD-Export-*` 临时目录清空。测试内容全部放在独立测试 app 的私有容器内。

运行前准备一个已授权、工作区专用的 simulator device set；不要传默认设备目录或现有个人设备：

```sh
READMD_RUST_LIBRARY=/absolute/shared-target/aarch64-apple-ios-sim/debug/libreadmd_kernel.a \
sh packages/mobile/ios/test/run-system-picker.sh \
  /absolute/owned-device-set DEDICATED-UDID /absolute/test-output
```

脚本只生成独立 Xcode 工程并运行测试，不编译 Rust、不下载依赖、不创建或操作其他模拟器。可用 `PICKER_ONLY_TEST=SystemPickerUITests/SystemPickerUITests/testPDFBytesAndVerifiedExportCopyCallback` 限定单项。调用者应在归档结果后关闭并删除自己创建的模拟器，移除其 device set 和临时构建产物。

限制：测试宿主替代产品 App 根视图，因此不覆盖前端工具栏、编辑器或完整 PDF 生成流程；没有验收 iCloud、第三方 provider、真机、授权到期或原件安全写回。iOS 27 本地 provider 的同名确认由 SpringBoard 展示，宿主 app 的控件树看不到 Replace／Keep Both／Stop；最初按宿主树定位导致的失败结果应保留。只测试停止并取消，实际替换确认分支未验收，不能改记成覆盖成功。
