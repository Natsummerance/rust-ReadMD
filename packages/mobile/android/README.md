# ReadMD Android 宿主

这是复用同一 Rust 内核和根目录 `assets/` 的原生 WebView 宿主，使用共享页面的侧栏，不增加底栏。当前仅支持 `arm64-v8a`，最低 Android 9 / API 28，编译及目标 API 35。

## 构建

`build-debug.sh` 只使用已安装的工具，不下载 SDK、Gradle 插件或 Rust 依赖：

- Android SDK `platforms;android-35`、`build-tools;35.0.0`。
- NDK `28.2.13676358`（r28c），Rust `aarch64-linux-android` 目标。
- JDK、Node、zip，以及已缓存的 Rust 锁定依赖。

```sh
export ANDROID_SDK_ROOT=/absolute/path/to/a/dedicated/android-sdk
export CARGO_TARGET_DIR=/absolute/path/to/the/shared/target
bash packages/mobile/android/build-debug.sh --check
bash packages/mobile/android/build-debug.sh
```

默认输出在本目录的 `build/`，包括 `ReadMD-android-arm64-debug.apk` 和本地开发签名密钥。可以通过 `READMD_ANDROID_BUILD_DIR` 指向专用的绝对路径，`CARGO_TARGET_DIR` 必须指向共享的绝对路径；`ANDROID_NDK_HOME` 可覆盖 NDK 路径。Cargo 始终使用 `--locked --offline`，复用既有缓存，不会安装缺失依赖。构建脚本不启动模拟器、不连接 ADB、不安装 APK。签名仅用于开发验证。

构建通过 NDK Clang、aapt2、javac、d8、zipalign 和 apksigner 完成，不需要 Gradle 或 AndroidX。`jni/readmd_bridge.c` 直接调用共享的 `readmd_kernel_start_private`，按 C ABI 释放返回字符串；不另建后端。原生库按 16 KiB 页面边界链接。

## 文件和权限边界

系统文件选择器使用 `ACTION_OPEN_DOCUMENT` 和只读授权。宿主只接收 `content://`，通过 ContentResolver 读取，不把 URI 转成伪造的本地原文件路径，也不申请全盘存储权限或长期写权限。文件管理器的“打开方式”与“分享”入口同样经过导入提示。

当前文件入口明确为**导入副本**：支持 Markdown/TXT，单文件最多 32 MiB。每次导入写入应用私有目录中的独立文件夹，同名文件不会覆盖；中断和超限会清理未完成文件。前端桥 `window.ReadMDNativePickDocument()` 返回 `{path, browserCopy:true}`，取消返回 `null`，失败拒绝 Promise。编辑和保存只影响副本，卸载应用会移除它。此流程不能作为已支持原文件保存、系统文件长期回写或跨设备交接的证据。

原生导入提示还提供“目录与图片”：使用真正的 `ACTION_OPEN_DOCUMENT_TREE`，用户先授权文档与图片的共同目录，再在原生列表中选择一份 Markdown/TXT。宿主不推断兄弟目录权限、不使用网页提供的 URI，不申请全盘或原件写权限，也不保留不必要的长期授权。相对引用由共享 Rust 解析器解析，再逐层向所选 tree 查询并核验 `isChildDocument`；只读所选文档及其实际引用的图片。所选子树以内的 `../` 可用，越界、歧义、缺图片或无法核验成员关系的 provider 明确拒绝。无关的不支持名称会被忽略，但全部子项仍计入预算，重复名字/身份不会被忽略。

目录导入保留原始文档字节与目录布局，包含 BOM、编码和换行。图片通过原生解码检查，再和正文一起写入独立私有快照，回读摘要，并再次读取提供方中的同一身份和字节；全部核验后才发布。合计最多 32 MiB、单图 8 MiB、最多 64 张图片；不下载网络图片，确认页会说明未下载的数量。支持范围以真实解析/图片校验器为准，不支持的语法、编码或图片会失败，不能静默当作零图片。

取消、失败与读取期间源变化都不写原件、不清当前草稿。完整快照的来源登记失败或发布后的晚取消也不会删除数据；“目录与图片 → 保留副本”按私有完成清单回读核验后提供显式打开和“更多”分页，不会重新登记来源。损坏的清单不会被认证为完整副本，已有字节仍保留。目录读取使用独立、无队列的单任务执行器，传递系统取消信号并尝试关闭活动读流；提供方忽略取消时，60 秒后退出等待并明确提示后台可能仍在读取。此时应用其他任务仍可运行，新的目录读取安全拒绝，可稍后重试或重启；不声称能强制终止第三方 provider。

导入成功还要求原生私有来源登记落盘并回读确认。登记位于 `getNoBackupFilesDir()`，绑定真实导入的 exact canonical 私有路径、文件对象 stat（设备、inode、ctime/mtime 纳秒、大小、链接数）及 SHA-256；仅按路径前缀、会话标记或最近记录不能确认来源。受信主 frame 消息桥只返回布尔来源，不登记文件、不授予或改变文件权限。重启、会话恢复和已关闭标签从最近记录重开时重新查询此登记，不依赖 loopback 端口、localStorage 或可清除的搜索索引。

缺失/损坏登记、旧版未登记文件、对象或内容改变、桥不可用一律显示“来源未确认”，不会静默称为原件。普通原子保存也可能使对象身份变化；本轮只重新核验并明确降为未确认，不扩张保存授权或自动续认。登记损坏拒绝新登记且保留原有字节；登记写入/回读失败不会删除已经完成的导入副本，也不会返回成功路径，提示导入数据仍保留。未完成的导入仍按原有规则清理。应用内保存及系统另存流程不因来源未知而清除用户数据。

共享页面的“另存为”通过 `window.ReadMDNativeSaveDocument(blob, suggestedName)` 打开 `ACTION_CREATE_DOCUMENT` 系统保存选择器。此桥导出内容副本或已生成的 HTML/PDF/EPUB/ZIP 产物，不重定向当前标签，不清除脏状态、恢复草稿或待审内容，也不会执行审阅同意。普通 Markdown/TXT 单文件仍不能携带相对图片：原生对已封存正文运行资源解析器，发现相对图片时在打开选择器前拒绝裸正文导出，可改选 Markdown 图片包 ZIP 或适用的 HTML/PDF。用户取消返回 `{canceled:true}`；只有输出流关闭并重新打开所选 URI，逐块核对字节数和 SHA-256 均一致后，才返回 `{saved:true, exportedCopy:true}`。无法回读的 provider 和验证失败会拒绝 Promise，提示用户检查所选位置；宿主不会删除所选 URI。

本轮 Markdown 图片包 ZIP 将冻结的正文与**已有授权范围内、磁盘上已存在的本地相对图片副本**一起打包，保持相对引用布局。文档必须已有路径，且打开授权和文件身份可核实；只有网页传入路径或路径前缀不能取得读取授权。正文与图片合计及最终 ZIP 均受 32 MiB 上限约束，单图最多 8 MiB、最多 64 张。暂存资源、远程图片引用、缺失或变化的资源、缺失或不明授权均明确拒绝，保留原件、草稿与资源；不会下载网络图片或自动处理待审内容。ZIP 以 `application/zip` 交给现有原生另存桥，仅转交封存字节，不打开或解压归档。

图片包副本不代表通用资源导出已经完成，也不扩大图片解码支持。目录导入中的 WebP 仍仅支持已验证的受限无损静态/动画子集；有损 VP8、独立 ALPH、复杂变换元图或 meta-Huffman 仍拒绝。图片包和另存桥已有宿主回归及目标编译检查，但真实 SAF 提供方、系统保存面板和实机流程尚未验收，不能由这些检查外推运行成功。

移动 EPUB 导出使用现有冻结快照和本进程 EPUB writer，返回副本产物，不调用桌面对话框。待审内容须先由用户在审阅中处理；缺少受管字体、图片或图表资源时明确失败，不生成缺资源的“成功”文件。前端验证冻结 ID、`application/epub+zip`、大小、SHA-256 和 OCF 基础标记，原生仍只负责受限分块及封存摘要回读，不在主线程解压 EPUB。产物验证与两端 host 回归步骤见 [移动 EPUB 检查说明](../ios/test/README-mobile-epub.md)。host 检查不代表系统 picker 或真实提供方验收已完成。

另存数据只经 `WebMessagePort` 传输，端口通过精确 loopback origin 的 `postWebMessage` 交付给 Reader 主 frame，不使用 Java 对象接口，不把内容、口令或 URI 写入 URL 或日志。单文件最多 32 MiB，每块最多 32 KiB；宿主独立核对大小、严格字段、序号与完整性。快照只写入应用私有缓存，成功、失败、取消、导航或活动销毁后清理；进程异常退出留下的快照在下次内核启动前清理。系统选择器结果绑定对应快照，过期结果不能写出后来的草稿。未使用持久 URI 授权或全盘存储权限。

Rust 内核只监听其返回的 loopback origin。宿主仅在该 origin 的 Reader 根页面启用文件桥；不注入 Java 对象。消息使用每次页面加载生成的能力值，并检查主 frame、精确请求路径及参数。HTTP 认证口令留在 Java 宿主内，仅响应这个内核的认证域；不会注入网页。首次认证使用宿主预先验证的主文档 URL，不依赖尚未建立的 `WebView.getUrl()`。其他 origin 和端口的资源被拦截，文件 URI、内容 URI 的 WebView 直接访问关闭，WebView 调试关闭。

## 验证和未完成项

```sh
bash packages/mobile/android/verify-host.sh
```

这个检查在本机 JDK 上验证精确 origin、主文档路径、文件名、同名副本、32 MiB 上限、读取中断清理、导出分块及回读摘要；Node VM 检查桥的主 frame/能力值边界、UTF-8 分块、取消与失败传播，以及共享 Save As 保留草稿/待审状态和拒绝缺资源导出。另存桥已用现有 API 35 工具链编译通过；这些检查不替代 Android 选择器和 provider 的运行验收。

新增目录导入的 host 检查分别覆盖纯 Java 快照/恢复、Android provider 替身下的真实适配器和 picker generation：包括无关名称、越界、重复身份、源变化、取消、登记失败、101 份副本分页、阻塞读取与应用 worker 隔离。Resources 替身的存储检查不能证明 Rust/JNI 解析桥；真实桥回归必须另行使用实际 Rust 解析和图片解码器。当前目录导入没有系统 picker 或真实 provider 的运行验收声明，API 35 编译与 host 通过也不等于原文件写回通过。

来源核验直接用 `Os.read` 读取，并在 `finally` 中由唯一所有者调用一次 `Os.close`，不把外部描述符交给流包装器。host 检查用 Android system doubles 执行生产读取代码，覆盖成功、异常及反复查询的释放路径；它不代表已测得 Android 运行时描述符计数。

已使用 API 35 工具链离线构建 ARM64 调试包，并在独立 Android 模拟器验证启动、中文 Markdown 副本导入、编辑、撤销、重做、保存、最近文件重开和重启恢复。测试期间原始文件保持不变；该结果不代表真实设备或原文件写回已通过。

后续仍需原文件的 SAF 安全写回（含外部修改冲突）、更广资源范围的导出与系统分享集成、Markdown 图片包和另存桥的真实 SAF/系统保存面板运行验收、进程终止后文件交接和 Android 实机验收。现有本地相对图片 ZIP 副本不等于整个资源导出完成，当前没有向正式发布矩阵增加 Android 支持声明。

参考：[Android 文件访问](https://developer.android.com/training/data-storage/shared/documents-files)、[WebView 主 frame 消息](https://developer.android.com/reference/android/webkit/WebView#postWebMessage(android.webkit.WebMessage,%20android.net.Uri))、[WebViewClient](https://developer.android.com/reference/android/webkit/WebViewClient)、[AAPT2](https://developer.android.com/tools/aapt2)、[d8](https://developer.android.com/tools/d8)、[NDK 的其他构建系统](https://developer.android.com/ndk/guides/other_build_systems)。
