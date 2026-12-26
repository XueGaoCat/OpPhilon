# OpPhilon 移动端构建

## 在 GitHub Actions 上运行

分别在仓库的 **Actions** 页面选择 **Android APK** 或 **iOS IPA**，点击 **Run workflow**，选定分支后运行。工作流首次加入仓库时需要先合入默认分支。运行成功后，在对应运行页面的 **Artifacts** 下直接下载文件。

| 工作流 | 运行环境 | 产物 |
| --- | --- | --- |
| [Android APK](../.github/workflows/android.yml) | Ubuntu 24.04、JDK 17、Android SDK 34、Build Tools 35.0.0、NDK r28c | `OpPhilon.apk`，调试签名 |
| [iOS IPA](../.github/workflows/ios.yml) | macOS 26、Xcode、iPhoneOS SDK | `OpPhilon.ipa`，未签名 |

两端都监听 `master` 和 `main` 的推送。修改共享 Rust 源码、Cargo 清单、锁文件或 `public/` 会触发两端。只修改单端的工作流或打包脚本时，只运行对应平台。只改文档不触发构建。手动运行不受文件过滤限制。

Android 默认构建 `aarch64-linux-android`（arm64-v8a）。运行模拟器时可以在手动运行页面选择 `x86_64-linux-android`。两个架构分别出包，互不取消。iOS 只构建 arm64 真机版本。

## 在手机上导入资源包

两端均启用 Cargo 的 `public` 功能。安装包只包含程序、引导界面需要的字体及许可，游戏素材由用户单独导入。资源包制作见 [Public 版说明](PUBLIC.md)。

1. 启动应用一次，等待创建数据目录。
2. 将已有资源包复制到下表所示目录。推荐命名为 `AssetsPack.zip`。也支持 `AssetsPack.pack`、`AssetsPack.assetspack`，或目录中唯一一个形如 `OpPhilon-AssetsPack-4.1.0.zip` 的版本包。
3. 回到应用，点按 **读取资源包**。如存在多个版本包，请将需要的那个重命名为 `AssetsPack.zip`。进入游戏后也可在设置中点按 **资源包**，下次启动时导入。

| 平台 | 数据目录 |
| --- | --- |
| Android | 默认是 `/sdcard/Android/data/cat.xuegao.opphilon/files/OpPhilon/`，外部目录不可用时回退到应用私有目录。以导入页面显示的路径为准 |
| iOS | 在「文件」中打开「我的 iPhone」或「我的 iPad」下的 OpPhilon。可放在应用的 Documents 根目录或其中的 `OpPhilon/` 文件夹 |

已连接 Android 调试设备时，可以在项目根目录执行以下命令。

```bash
adb push dist/OpPhilon-AssetsPack-4.1.0.zip /sdcard/Android/data/cat.xuegao.opphilon/files/OpPhilon/AssetsPack.zip
```

移动端当前通过应用目录选包。桌面的文件选择器、Phira 在线下载和 Windows 视频解码器未启用，过场视频会跳过。

### 导入 Phira 材质包

材质包也使用同一个应用数据目录：把文件放到上表所示目录（iOS 也可放在 OpPhilon 的 Documents 根目录），推荐命名为 `SkinPack.zip`，也可以使用 `.respack` 或 `.phira` 后缀。回到游戏打开「材质包」页面，点按 **导入** 即可；文件名是 `SkinPack.*` 时优先于版本化的 `OpPhilon-Skin-*`。如果目录中有多个版本包，请把要导入的那个重命名为 `SkinPack.zip`。

### 移动端输入框

昵称、个人简介和 Phira 搜索框在移动端会弹出系统原生输入框（Android 文本弹窗 / iOS UIAlertController）。确认后结果会自动填回游戏，取消则保持原值。这样可以使用系统的中文输入法，不依赖 SurfaceView 上的键盘事件。

## 本地构建 Android

使用 Linux、macOS 或 Windows Git Bash。安装 Rust stable、JDK 17、Python 3 和上表列出的 SDK 组件。

```bash
export ANDROID_HOME=/path/to/android-sdk
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
bash tools/build_android.sh
# 可选的模拟器版本，会写入同一个输出路径
ARCH=x86_64-linux-android bash tools/build_android.sh
```

输出文件为 `target/release/apk/OpPhilon.apk`。应用 ID 为 `cat.xuegao.opphilon`，最低 Android 8.0（API 26）。脚本按 Cargo.lock 中的 Miniquad 版本生成 Java Activity，比较 JVM 与 Rust 的 JNI 方法签名，然后运行 D8、打包、签名、校验 16 KB 对齐、启动 Activity 和目标 ABI。

本地默认复用 `~/.android/debug.keystore`。GitHub 托管运行器使用临时调试密钥。不同签名的 APK 无法直接覆盖安装，卸载前请备份应用的数据目录。

## 本地构建 iOS

需要 macOS、Xcode、iPhoneOS SDK 和 Rust stable。脚本直接链接现有 Rust 入口，默认最低 iOS 15.0。可通过 `IPHONEOS_DEPLOYMENT_TARGET` 调整部署版本。

```bash
python3 -m unittest discover -s tests -p test_ios_package.py
bash tools/build_ios.sh
```

输出文件为 `target/ios/OpPhilon.app` 和 `target/ios/OpPhilon.ipa`。打包前会检查可执行文件的 CPU、Mach-O 类型和目标平台。打包后会校验 Info.plist 和 ZIP 完整性。工作流不读取 Apple 私钥，真机安装前须使用匹配的证书和描述文件签名。

## 推送与排错

`tools/push_github.ps1` 和 `tools/push_github.sh` 会暂存项目中所有未忽略的变更、提交并推送当前分支。运行前请用 `git status` 检查范围。已有的 `origin` 和当前分支名会保留。没有 `origin` 时默认使用 `https://github.com/XueGaoCat/OpPhilon.git`，也可通过 PowerShell 的 `-Repo` 或 Bash 的 `REMOTE` 指定现有仓库。支持已配置的 Git 凭据、GitHub CLI 或 `GITHUB_TOKEN`。

- 看不到手动运行按钮时，确认两个工作流文件已进入默认分支，旧的 `mobile.yml` 已删除。
- Android 报 `QuadNative JNI mismatch` 时，查看构建日志中缺失和多出的签名，对照锁定版本的 `QuadNative.java` 和 `src/android_entry.rs`。
- iOS 找不到 SDK 时，先运行 `xcodebuild -version` 和 `xcrun --sdk iphoneos --show-sdk-path`。单独的 Command Line Tools 不含 iPhoneOS SDK。
- 不要删除 `vendor/miniquad`：`Cargo.toml` 用 `[patch.crates-io]` 固定了本地 Miniquad，修正 iOS 触摸回调把阶段广播给所有活动手指的问题（详见 `vendor/miniquad/PATCH.md`）。升级 Miniquad 前先确认上游已改用 UIKit 的 `touches` 参数和正确的 `touchesCancelled:withEvent:` 选择器。
- 两个工作流遇到构建失败、验证失败或产物缺失都会失败，互不阻塞。
