# OpPhilon 移动端（Android / iOS）

OpPhilon 基于 macroquad，桌面端已验证；移动端第一版已做到**交叉编译通过**，但仍有若干运行时能力需要在真机/CI 上继续补齐。此文档说明现状、构建方式和已知限制。

## 现状

| 项目 | 状态 |
| --- | --- |
| iOS `aarch64-apple-ios` 编译 | ✅ `cargo check` 通过 |
| Android `aarch64-linux-android` 编译 | ✅ `cargo check` 通过 |
| Android APK | 需 NDK + cargo-apk，见 CI/脚本 |
| iOS IPA | 需 macOS + Xcode，见 CI/脚本 |
| 视频 | ❌ 剧情视频使用 Windows Media Foundation，移动端降级为跳过（返回错误） |
| 在线谱面下载 | ❌ 第一版移动端禁用（`reqwest` 为桌面专属），需导入本地 Phira 包 |
| 文件对话框 | ❌ 移动端无原生文件选择，使用拖放/共享或 `OPPHILON_DATA` |
| 多指触控判定 | ❌ 桌面单指针逻辑尚未替换为 `touches()`，第一版仅单点 |
| 数据目录 | 移动端需 `OPPHILON_DATA` 或后续接入 `ndk-context` / `objc2` 的可写目录 |

## 已做的平台隔离

- `rfd`（文件对话框）改为仅桌面依赖，移动端 `pick_pack()` 返回 `None`。
- `reqwest`（Phira 在线下载）改为仅桌面依赖；移动端 `phira::Client` 为 stub，接口不变，运行时提示「移动端暂不支持在线谱面」。
- `windows` crate 的磁盘空间查询、Media Foundation 视频解码已由 `#[cfg(windows)]` 隔离；`windows_subsystem` 也已 `cfg_attr` 化。
- `data_root` 的非 Windows 分支可编译，支持 `OPPHILON_DATA` 覆盖。

## Android 构建

要求：Linux/macOS、Android SDK + NDK、`cargo-apk`。

```bash
export ANDROID_NDK_HOME=/path/to/ndk
./tools/build_android.sh
# 产物：target/release/apk/*.apk（debug 签名，可直接安装）
```

应用 ID 为 `cat.xuegao.opphilon`，最低 Android 8（API 26）。release 签名需自行提供 keystore。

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
- `macos-14` 编译 iOS IPA
- 产物上传到 GitHub Actions Artifacts

推送到 GitHub 后即可在 Actions 页面下载 APK / IPA。

## 后续路线

1. **触控**：用 `macroquad::touches()` 重写 `play/input.rs` 的判定，支持多点 Tap/Hold/Drag/Flick。
2. **视频**：接入平台解码（AVFoundation / MediaCodec），或先用章节静帧降级。
3. **数据目录**：Android 用 `ndk-context`，iOS 用 `objc2-foundation` 取 Documents 目录。
4. **在线谱面**：为移动端选择平台网络栈后恢复 Phira 下载。
5. **竖屏 UI**：为手机竖屏重排菜单（当前安全区居中，可滚动）。
