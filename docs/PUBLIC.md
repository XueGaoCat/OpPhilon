# OpPhilon Public

Public 版不携带游戏素材：安装包里只有程序本体、本说明和第三方字体许可。谱面、曲绘、音频、界面贴图、视频与音效由单独的 **AssetsPack** 提供，在打开软件后导入。

## 构建公开版

```powershell
cargo build --release --features public
# 或一步生成 dist/OpPhilon-Public/ 和 dist/OpPhilon-Public-4.1.0.zip
powershell -ExecutionPolicy Bypass -File tools/build_public.ps1
```

`--features public` 会忽略开发者工作目录里的 `assets/`，强制使用可写数据目录和用户导入的 AssetsPack。公开版不会把 `assets/` 打进安装包。

## 生成 AssetsPack

AssetsPack 是一个 ZIP 容器，里面有 `assets/` 目录和可选的 `assetspack.json` 清单；`assets/` 的布局与开发工作区一致。发行方在自己的机器上生成：

```powershell
# --charts 模式需要 Pillow（python -m pip install Pillow）
python tools/build_assets_pack.py --charts D:/Charts --phigros D:/Phigros --out dist/OpPhilon-AssetsPack-4.1.0.zip
```

- 优先使用 `D:/Charts` 的 ZIP / PEZ 中的谱面、曲绘和音频，同内容的曲绘和音频只存一份。`CG` 不参与扫描，项目自己的 UI、字体、音效与视频会一并打包。
- 保留已有曲目 ID 和存档关联，并纳入历史版本、废案和曲库新增曲目。教程、Random 变体等曲库没有提供的资源从现有项目补齐；`--phigros` 用于定位遗漏的本地音频引用。
- 生成后无需访问 `D:/Charts` 或 `D:/Phigros`。Windows 会在解压前检查目标磁盘的可用空间。
- 不加 `--charts` 时仍保留旧的完整 `assets/` 打包方式。只使用你有权打包的素材。

## Phira 材质包

在选曲页顶部点击「材质包」（也可按 `K`），或从「设置 → 其他 → 材质包」进入。选择或拖入含 `info.yml` 的 Phira ZIP（允许包一层目录）。导入后可以预览、试听、应用或删除；切换立即生效并保存，选择「OpPhilon 默认」可恢复原版。

支持普通/双押音符、长条头身尾与重复/紧凑/保留头部选项、打击动画帧表与着色，以及包内提供的打击音和结算音（OGG、WAV、MP3）。缺少可选音效时沿用默认音效。材质保存在 `save/skins/`，不随 AssetsPack 更新而被覆盖。

## 运行与首次导入

1. 运行 `OpPhilon.exe`。
2. 首次启动会进入 AssetsPack 导入页。
3. 点击「选择 AssetsPack」，或把 `.zip` / `.pack` / `.assetspack` 拖入窗口。
4. 等待解压与校验完成，程序自动进入游戏。

数据目录保存在：

- Windows：`%LOCALAPPDATA%\OpPhilon`
- 可用环境变量 `OPPHILON_DATA` 或 `--data-dir <目录>` 覆盖。

导入后的布局：

```
%LOCALAPPDATA%\OpPhilon\
  assets\                 # 导入后的完整资源树
  assets-pack.json        # 最近一次成功导入的包清单/版本
  save\                   # 存档、Phira 包等，不随资源包替换
```

## 更换或更新资源包

在游戏内「设置 → 其他 → 资源包」选择新的 AssetsPack；选择会被记住，**下次启动时**自动进入导入页。也可以在启动时指定：

```powershell
OpPhilon.exe --import "D:\packs\OpPhilon-AssetsPack-4.1.0.zip"
```

导入页在已有资源时会提供「暂不导入，继续使用现有资源」。导入新包只替换 `assets/`，不会删除 `save/` 里的存档和 Phira 包。

## 校验与安全

导入器会检查：

- 压缩包内必须有 `assets/`，且包含 `catalog.json`、`collection.json`、`tips.json`、`credits.json`、`avatars.json`、三套字体、`ui/` 与 `songs/`。
- 拒绝绝对路径、`..`、符号链接和重复文件。
- 检查目录里的 `audio` / `cover` / `blur` / `thumb` / `path` 引用：指向包外的路径或缺失文件会使导入失败，避免导入后出现静音或图片丢失。

`assets-pack.json`、`assetspack.json` 的版本格式目前为 1。

## 开发与测试

开发和测试仍可直接使用工作区的 `assets/`：

```powershell
cargo test --lib
cargo run --release -- --gallery --mute
```

在公开版下运行 `--gallery` / `--smoke` 前需要先导入过资源包。测试导入页可以用：

```powershell
cargo run --release -- --public --data-dir target\public-ui --mute
```

公开模式使用了内嵌的 Noto Sans SC（OFL 1.1）绘制导入页，因此没有资源包时也能显示中文界面；许可文件随发布包附带。
