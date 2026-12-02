# 手机内置出版字体的构建输入

移动 App 使用随包的 ReadMD Sans SC / Serif SC 常规与粗体，及其两份原始 OFL 和 NOTICE。七文件共 50,899,313 字节。它们来自现有 `fonts-2026.10.10-universal.lock.json`；Git 不保存压缩包或重复字体，构建也不读取宿主字体。

首次联网准备和后续离线构建分开。CI 应先执行下列显式准备步骤；它只接受 catalog 中的固定公开发布 URL、确切长度和 SHA-256，再验证全部展开文件及 manifest。已有缓存会重新验证，损坏缓存不会被静默替换。

```sh
node tools/stage-mobile-publication-fonts.mjs --fetch
node tools/stage-mobile-publication-fonts.mjs --check
```

默认单包缓存位于工作区 `.readmd-local/offline-inputs/`。已有经过核验的同一输入也可通过 `READMD_MOBILE_FONT_PACK` 指定；该变量只影响开发构建，不是 App 的字体来源授权接口。

Android 构建脚本在打包 assets 前生成字体目录。iOS Xcode 的只读资源阶段在复制公共 assets 后，将字体写入构建 App 的 assets；可以通过 `READMD_NODE` 指定构建时 Node 路径。两个构建均默认离线，缺少输入就明确失败，不能生成依赖测试机字体的“成功”App。源码 assets 不被写入。

生成目录为构建 assets 中的 `publication-fonts/2026.10.10/`，另有不含机器路径的 `publication-fonts.receipt.json`。重复 staging 只接受完整同字节目录；损坏或多余文件要求使用新的专有构建目录，工具不擅自覆盖或删除。

iOS 安装包未压缩资源增加约 48.54 MiB。Android APK 增量的保守上限相同，现有 Web assets 私有展开另需约 48.54 MiB，升级时旧目录和新暂存目录可能共存。最终压缩包大小以实际构建为准。

字体随软件分发仍保留 OFL、版权和改名说明；不会注册到系统。字形覆盖在使用时检查，不能把简体中文出版字体等同于覆盖全部字符或语言。安装、卸载及其他重型包的移动写入门禁不因此开启。公开下载在维护机成功也不等于 CI、真实设备和中文 PDF 全流程已经验收；这些结果应分别留证。
