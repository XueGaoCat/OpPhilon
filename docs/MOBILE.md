# OpPhilon 移动端（Android / iOS）

OpPhilon 基于 macroquad，桌面端已验证。移动端已做到**交叉编译通过**，且核心可玩性能力（多点触控、数据目录、视频降级）已就位；仍需在真机/CI 上完成链接、签名和少量运行时打磨。

## 现状

| 项目 | 状态 |
| --- | --- |
| iOS `aarch64-apple-ios` 编译 | ✅ `cargo check` 通过，零警告 |
| Android `aarch64-linux-android` 编译 | ✅ `cargo check` 通过，零警告 |
| 多指触控判定 | ✅ `play/input.rs` 已用 `touches()` 处理多点 Tap/Hold/Drag/Flick，鼠标与键盘作为回退 |
| 数据目录 | ✅ Android 用 JNI `getExternalFilesDir`（回退 `getFilesDir`），iOS 用 `NSFileManager` 的 Documents 目录 |
| 剧情视频 | ⚠️ 移动端无 Media Foundation，`Video::open` 立即报告完成，章节过场自动跳过不卡死 |
| 在线谱面下载 | ❌ 第一版禁用（`reqwest` 为桌面专属），需导入本地 Phira 包 |
| 文件对话框 | ⚠️ 移动端无原生文件选择，用拖放/共享；`pick_pack()` 返回 `None` |
| Android APK | 需 SDK + NDK + JDK，见 CI/脚本 |
| iOS IPA | 需 macOS + Xcode + 签名，见 CI/脚本 |

## 已做的平台隔离

- `rfd`（文件对话框）仅桌面依赖，移动端 `pick_pack()` 返回 `None`。
- `reqwest`（Phira 在线下载）仅桌面依赖；移动端 `phira::Client` 为接口不变的 stub，运行时提示「移动端暂不支持在线谱面」。
- `windows` crate 的磁盘空间查询、Media Foundation 视频解码由 `#[cfg(windows)]` 隔离；`windows_subsystem` 已 `cfg_attr` 化。
- `default_data_root()`：`OPPHILON_DATA` 优先，Android 走 `ndk-context` + `jni`，iOS 走 `objc2-foundation`，桌面走 `LOCALAPPDATA` / XDG。
- 剧情视频在非 Windows 平台 `Video::open` 直接以「已结束」状态返回，使用方无需改动即可继续过场。

## Android 构建

要求：Linux/macOS、Android SDK Platform 34、Build Tools 35.0.0、NDK、JDK 和 Python 3。不再使用 `cargo-apk`：脚本先构建 Rust `cdylib`，再用 Cargo 锁定版本的 Miniquad Java Activity 打包，并用本地调试密钥签名。

```bash
export ANDROID_HOME=/path/to/sdk
export ANDROID_NDK_HOME=/path/to/ndk
bash tools/build_android.sh
# 产物：target/release/apk/OpPhilon.apk（调试签名；重要存档应先备份）
```

应用 ID 为 `cat.xuegao.opphilon`，最低 Android 8（API 26），默认编译 arm64。不同签名的 APK 不能直接覆盖安装；CI 的临时签名不适用于连续发布。

## iOS 构建（仅 macOS）

要求：macOS + Xcode + Command Line Tools。

```bash
./tools/build_ios.sh
# 产物：target/ios/OpPhilon.ipa（未签名，可侧载需自签）
```

可安装的 IPA 需要 Apple 开发者证书 + 描述文件。脚本默认产出未签名 IPA，用于自签或注入签名。

## CI

`.github/workflows/mobile.yml` 在每次 push 到 `main` 时：

- `ubuntu-latest` 编译 Android APK
- `macos-latest` 编译 iOS IPA
- 产物上传到 GitHub Actions Artifacts

推送到 GitHub 后即可在 Actions 页面下载 APK / IPA。

## 一键推送

```powershell
# 首次先登录：gh auth login
powershell -ExecutionPolicy Bypass -File tools\push_github.ps1
```

脚本会初始化仓库、提交改动、配置 `origin` 为 `XueGaoCat/OpPhilon` 并推送；仓库不存在时会尝试用 `gh repo create` 创建。

## 后续路线

1. **真机验证**：在 Android/iOS 真机上跑多点触控判定与 HUD，校准触摸半径和判定手感。
2. **视频**：接入平台解码（AVFoundation / MediaCodec）恢复剧情过场，当前为跳过。
3. **在线谱面**：为移动端选择平台网络栈后恢复 Phira 下载。
4. **竖屏 UI**：为手机竖屏重排菜单（当前安全区居中，可滚动）。
5. **签名发布**：配置 Android keystore 与 iOS 开发者证书，产出可分发安装包。
