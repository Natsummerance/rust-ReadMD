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

Rust 内核只监听其返回的 loopback origin。宿主仅在该 origin 的 Reader 根页面启用文件桥；不注入 Java 对象。消息使用每次页面加载生成的能力值，并检查主 frame、精确请求路径及参数。HTTP 认证口令留在 Java 宿主内，仅响应这个内核的认证域；不会注入网页。首次认证使用宿主预先验证的主文档 URL，不依赖尚未建立的 `WebView.getUrl()`。其他 origin 和端口的资源被拦截，文件 URI、内容 URI 的 WebView 直接访问关闭，WebView 调试关闭。

## 验证和未完成项

```sh
bash packages/mobile/android/verify-host.sh
```

这个检查在本机 JDK 上验证精确 origin、主文档路径、文件名、同名副本、32 MiB 上限和读取中断清理；不替代真实 Android 测试。

已使用 API 35 工具链离线构建 ARM64 调试包，并在独立 Android 模拟器验证启动、中文 Markdown 副本导入、编辑、撤销、重做、保存、最近文件重开和重启恢复。测试期间原始文件保持不变；该结果不代表真实设备或原文件写回已通过。

后续仍需原文件的 SAF 安全写回（含外部修改冲突）、完整导出/系统分享集成、进程终止后文件交接和 Android 实机验收。当前没有向正式发布矩阵增加 Android 支持声明。

参考：[Android 文件访问](https://developer.android.com/training/data-storage/shared/documents-files)、[WebViewClient](https://developer.android.com/reference/android/webkit/WebViewClient)、[AAPT2](https://developer.android.com/tools/aapt2)、[d8](https://developer.android.com/tools/d8)、[NDK 的其他构建系统](https://developer.android.com/ndk/guides/other_build_systems)。
