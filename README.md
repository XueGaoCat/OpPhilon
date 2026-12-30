# OpPhilon

Android APK 和 iOS IPA 可在 GitHub Actions 中分别构建。平台选择、签名和首次导入资源包见[移动端构建说明](docs/MOBILE.md)。

用 Rust（macroquad）复刻 **Phigros 4.1.0 (162)** 的场景、界面与可游玩流程的本地项目。  
素材来自 `素材/Phigros-4.1.0-162.apk` 与 `D:\Phigros` 的解包资源；项目只使用本地文件，不联网、不修改原 APK。

> 当前版本号仍显示 4.1.0。对照用的前台 MuMu 实机是 4.2.0（332 首 / 新版设置页），因此本轮借鉴了实机的**布局和交互**；歌曲、章节、曲绘仍保持 4.1.0 素材（330 首 / 1072 张可游玩谱面，含变体）。差异见“已知差距”。

## 本轮完成内容

- **章节选择**重做为原版式斜切卡片组：左端全部曲目卡、其他章节居中，左右章节卡以旋转标签露出；全部歌曲含「课题模式／全部歌曲」，普通章节含标题、`▷ PLAY` 与左下统计。
- **选曲页**重做：顶部排序／随机／设置条，右上头像与 RKS 牌，黑底选中曲目条 + 白色难度牌，阶梯式未选曲目列表，白色斜切难度条与 Mirror。
- 全部歌曲的「默认」排序改为 **Legacy 章优先**（从 Glaciaxion 开始），与原版实机默认排序的首屏一致。
- **加载页 / 谱面介绍页**补齐 `Tip:`、右下白色 `Loading...` 牌和自绘进度块；进入谱面前显示曲名、难度、谱师、曲绘作者与封面。
- 全局返回、收藏品、设置三个角标改为原版的**黑底白图标 + 白色斜条**样式。
- **游玩 HUD** 对齐：暂停键贴左上角、分数贴右上角、曲名/难度贴底角，背景改用模糊曲绘；暂停键沿用原版“双击”防误触，暂停菜单只保留三个操作图标。
- **设置页**顶部改为黑底斜切标签栏 + 白色当前标签；第二标签更名「账号与统计」，左侧暗板保留右键内容窗口；其他页仍保留本项目的本地头像/背景/昵称/存档功能。
- 章节选择 ↔ 选曲、Splash → 章节选择会经过原版式加载页，不再硬切。
- 细节动画按 `素材/` 四段实机录屏逐帧测量后补齐：选曲页 → 谱面介绍页的斜切擦除（约 0.47 s 扫过，边界为 `x = 1866*(1-e^{-(t-0.0685)/0.2068})`），随后背景亮度按指数回升、`Tip:` 线性淡入、右下 `Loading...` 牌每 1.167 s 一次「左侧展开 → 停顿 → 右侧收走」；
- 设置页 Tab 切换改为新旧页双向滑动（约 575 px，0.44 s ease-out，旧页 0.68 倍行程并在 0.17 s 内淡出，新页延迟 0.025 s 淡入），白 Tab 与深色面板宽度同步过渡；
- 难度徽章切换延迟 0.01 s 后以 10/s 指数滑向新位置并插值颜色与等级；加载页整体自动画黑淡入，`Loading...` 牌同步扫过。
- 难度数量变化（如 1 档 ↔ 4 档）时难度条不再跳变：宽度、步距、槽位按同一 11/s 指数随计数连续伸缩，新增档位在进入时淡入，徽章槽位始终夹在当前可见档位内。
- 界面音效按 APK 实际 `File/SE/Tap1..7` 与实机回环录音校对：`Tap1` 确认/进入/开关，`Tap2` 返回/关闭，`Tap3` 章节切换，`Tap4` 暂停重试等「确认进入」项，`Tap5` 切换选中曲目/文件，`Tap6` 暂停，`Tap7` + `Quit`（章节展开音）用于开始游玩过渡；Mirror 切换按原版保持静音，设置页返回与开关补上对应音效。
- F1 场景预览仍可用。`--gallery` 新增 `preview/page-loading.png`、`preview/page-ready.png` 与 `preview/page-wipe-1..3.png`（擦除过程 0.10 / 0.18 / 0.30 s），用于核对两个过渡页。
- **噪域（BlockArea）解析** 对照 PRP 的官方与 rpe-next 解析补齐并修复：RPE 内嵌 `blockAreaList`/`BlockAreaList`（之前只在 PEC 格式读取）、PEC 大小写别名、官方可选字段默认值、原生缓动取当前关键帧、锚点累计变换与首关键帧语义；新增 rpe-next v220 的画布/全谱 BPM 拍转秒、事件轨道、预警与反转解析；支持外置 `*.blockAreaList.json`（仅 RPE 无内嵌列表时使用，内嵌列表优先，ZIP 导入会保留）。rpe-next 的 61 个噪域 × 2,074 个上游导出采样已逐点核对。
- **噪域渲染层级** 改为最顶层屏幕后处理：在背景、判定线、音符、特效和 HUD 全部绘制完后抓取整屏作为折射源，再按噪域遮罩做位移、着色、发光与触控效果，因此能扭曲屏幕上的所有已绘制元素；暂停/倒计时控件在其后绘制，不会被扭曲。
- **任意分辨率/宽高比**：逻辑画布不再固定为 1600×900 后等比留黑边，而是随窗口比例扩展为 1600×900 设计区居中的安全画布（16:9、16:10、4:3、21:9、方形/竖屏均铺满窗口且不拉伸内容）。背景、视频、噪域、低分辨率缓冲、暂停冻结帧和噪域截取都跟随实际窗口尺寸；游戏 HUD、选曲/设置等贴边按钮锚定到画布边缘；`--size 1680x720`、`--resolution 1024x768`（或 `--size=WxH`）可指定初始窗口分辨率，窗口可继续拖动缩放，F11 全屏。
- **Public 发行与 AssetsPack**：新增 `public` Cargo feature 和独立的数据目录模式；公开版安装包不携带 `assets/`，首次启动（或资源无效时）进入新的 AssetsPack 导入页，支持文件对话框、拖放、解压进度、清单/引用校验、原子替换和「暂不导入」跳过；导入后游戏本体仍用原有相对路径运行。`assets/` 只来自用户导入的包，存档位于数据目录。`python tools/build_assets_pack.py` 可把完整素材连同外部音频打包并改写外部引用；`powershell -File tools/build_public.ps1` 生成不含资源的公开版目录与 ZIP。详见 [docs/PUBLIC.md](docs/PUBLIC.md)。

## 运行

要求：Windows 10/11、Rust stable（edition 2024）。在项目根目录执行：

```powershell
cargo run --release
cargo run --release -- --mute          # 静音
cargo run --release -- --size 1680x720 # 指定窗口分辨率（--resolution 同义）
cargo run --release -- --gallery       # 逐场景导出 preview/*.png 后退出
cargo run -- --scene 6                 # 直接跳到指定场景，键盘 F1 打开场景索引
cargo run -- --online-preview --mute   # 离线导出联机界面 preview/online-*.png
```

## 多人联机

章节页展开「全部歌曲」，点「课题模式」左边的「多人联机」或按 M。2–4 人可用自定义房间码加入同一服务器，支持房主选曲、轮流选曲和成员提议。全员准备后房主直接开局。点「房间消息」或按 T 查看发言、状态、成绩和排名。

桌面版可以临时启动局域网服务，也可以用独立的 `OpPhilon-Server.exe` 挂载章节包、配置 UAPIS。需要 QQ 登录时使用 `qq` 特性的 AuthBot：一个进程同时提供房间服务和 QQ 验证（官方 QQ 机器人开放平台，支持群聊和私聊）。[玩家指南](docs/MULTIPLAYER.md) · [开服与审核配置](room/README.md) · [QQ 登录](docs/ACCOUNT.md)

```powershell
cargo build --locked --release -p opphilon-room --bin opphilon-server
cargo build --locked --release -p opphilon-room --features qq --bin opphilon-authbot
cargo run --locked -- --multiplayer --mute
cargo run --locked -- --multiplayer-check --mute
```

首次运行前确认 `assets/catalog.json` 存在；没有音频设备时会自动回到静音模式。`target/debug/opphilon.exe --gallery --mute` 是开发时的快速出图命令。

公开版构建与导入流程：

```powershell
cargo run --release -- --public --data-dir target\public-ui --mute  # 空数据目录，查看导入页
powershell -File tools/build_public.ps1 -Offline                   # dist/OpPhilon-Public/ 与 ZIP（不含 assets）
python tools/build_assets_pack.py --charts D:/Charts --phigros D:/Phigros --out dist\OpPhilon-AssetsPack-4.1.0.zip
```

公开版默认数据目录为 `%LOCALAPPDATA%\OpPhilon`（可用 `OPPHILON_DATA` 或 `--data-dir` 覆盖）；在设置「其他 → 资源包」选择新包后，下次启动会自动进入导入页，也可用 `--import <pack>` 直接指定。

## 操作

| 位置 | 操作 |
| --- | --- |
| 通用 | `F1` 场景预览、`F11` 全屏、`F12` 截图、`Esc`/鼠标右键返回 |
| 启动/标题 | 点击或 `Enter` 开始 |
| 章节选择 | 滚轮、`↑/↓/←/→`、`Home/End` 切换章节；点击侧边卡或拖动卡组；`Enter/Space` 进入；`C` 收藏品；`S` 设置；`Tab` 课题模式 |
| 选曲 | `↑/↓`/滚轮/拖动选曲，`PageUp/PageDown` 跳 8 首；`←/→` 或 `1–6` 切难度；`M` 镜像；`A` 自动演奏；`R` 随机；`Tab` 切换排序；`I` 曲目详情；`Space/Enter` 开始 |
| 游玩 | 鼠标左键点击/按住 Tap、Hold，按住并滑动以接 Drag/Flick；`Esc`、`P`、`Space` 暂停；**双击左上暂停键**暂停 |
| 暂停 | 点击三个图标或 `Backspace` 返回选曲、`R` 重试、`Esc/Enter/Space` 继续 |
| 设置 | `1/2/3` 切换标签；拖动滑条；`Esc` 或左上角返回 |
| 结算/其他 | 按界面提示或 `Enter/Space/Esc`；`F1` 可从任意非游玩界面进入场景索引 |

## 场景索引

`src/events.rs` 中的 `SCENES` 是 F1 场景预览的完整列表，当前包含 43 个入口：

- 启动/标题：`00` 启动、`01` 音频初始化、`02/03/34` 标题 2.0/3.0/4.0、`04` 场景切换、`05` 加载、`06` 章节选择
- 选曲/游玩：`07` 歌曲选择、`08` 课题模式、`09` 课题结算、`12` 游玩、`13` 成绩结算、`40` 暂停、`41` 重演、`42` 教学、`43` 曲绘、`44` 课题选曲
- 设置/信息：`10` 设置、`11` 音频调试、`21` 制作组、`22` Saturn OS、`25` 黑场
- 第五至七章旧事件：`14` Spasmodic、`15` Igallta、`16` Chronostasis、`17` Glaciaxion、`18` 时间倒流、`19` 时钟之路、`20` Rrhar'il
- 第八/九章：`23` 第八章、`24` 321 解锁、`26` QD 事件、`27` Distorted Fate、`28` 第九章、`29` 伪课题、`30` 第九章二相、`31` 二相转场、`32` Desultory 解锁、`33` Desultory 前导、`35` 解谜、`36` 演绎、`37` 终演

## 对照原版时确认的控制通路

- `wincu` 桌面插件可以截图 MuMu 窗口，但 MuMu 以管理员权限运行，模拟点击被 UIPI 拦截并转成交接；因此没有把它当作自动化控制。
- 改用 `D:\platform-tools\adb.exe` 连接 MuMu 暴露的 `127.0.0.1:16416`，通过 `input tap`、`screencap` 完成了原版实机导航与截图。
- 采集到的实机参考图在 `.workbuddy/ref/`（章节选择、单曲精选集、选曲、加载、谱面介绍、游玩、暂停、设置三页），对应开发期对比图在 `.workbuddy/cmp/`；这些是开发参考，不会被打包进游戏。
- 实机当前停在章节选择页（单曲精选集）。如果你继续手动核对，返回键在左上角；选曲页顶部是排序/随机/设置，右上角是玩家牌。
- 最终对照图（上：MuMu 实机，下：Rust）：`preview/compare-chapters.jpg`、`compare-chapter-focused.jpg`、`compare-songs.jpg`、`compare-ready.jpg`、`compare-loading.jpg`、`compare-settings.jpg`、`compare-pause.jpg`。

## 素材重画

请先看 [docs/ASSET_REDRAW.md](docs/ASSET_REDRAW.md)：按文件列表替换即可，代码通过文件名和 `assets/catalog.json` 引用素材，不需要改 Rust 代码。改完后用 `cargo run -- --gallery` 重新出图核对。

## 测试

```powershell
cargo test --lib                    # 40 项快速测试通过；6 项重测试标为 ignored
cargo test --release --lib catalog_full -- --ignored --nocapture   # 全量 1072 张谱面 autoplay（约 1 分钟，已通过）
```

`--gallery` 在 `--mute` 下应输出 85 张 `preview/*.png` 并退出。它不是完整交互测试，但覆盖了本项目的所有场景画面。

## 已知差距与边界

- 本项目的目标是“场景外观和操作接近原版”，不是逐帧重写 Unity 引擎；谱面事件支持 PE v1/v3 与 RPE 的常用字段，RPE 的少数视觉字段仍未实现（见 `.workbuddy/memory/2026-12-25.md`）。
- 噪域支持官方 BlockAreaList 与 rpe-next 两种格式；rpe-next 的 `ignoreTripleInversion` 触控判定已按“反转计数恰为 1”处理，但绘制遮罩沿用现有奇偶 XOR 合成，3 次以上反转重叠时显示可能与判定不一致。
- 竖屏/极窄比例的菜单内容以 1600×900 设计区为安全区居中显示（背景与贴边按钮仍铺满窗口），不会为竖屏重排主菜单的横向布局；游玩 HUD 会随窗口高度显示更多纵向范围。谱面渲染在高于 16:9 的窗口（如 iPad 4:3、方形或竖屏）中纵向铺满窗口高度，使判定线位置比例与 16:9 一致；宽于 16:9 的窗口保持居中的 16:9 游玩安全区，安全区外仍可显示谱面内容。
- Public 版把**全部**素材放进 AssetsPack（不仅是谱面 JSON，还包括曲绘、音频、UI、字体、视频和音效），安装包只含程序本体；因此首次启动必须先导入资源包，公开版下 `--gallery`/`--smoke` 也需要先导入过资源。AssetsPack 与其中的原版素材版权仍归原权利人，公开分发前请确认素材授权；本项目不提供在线下载或自动更新资源包。
- 设置「其他 → 资源包」选择的包会在**下次启动**时进入导入页，不热重载正在运行的会话（避免 Windows 文件占用）；导入新包只替换 `assets/`，不会清除 `save/` 里的存档与 Phira 包。
- 第九章地图节点、假课题隐藏曲、终演 STAFF、演绎分镜等仍使用本地素材占位/复用，未接剧情解锁逻辑。
- 设置页的内容结构保留本项目实现：游玩页有独立的音量/判定偏移项目，账号与统计页保留了头像/背景/昵称编辑；这与 4.2.0 实机的项目顺序不完全一致。
- 章节卡左侧/右侧的标签用英文短名（Single、Legacy、Chapter 5…）；`Phigros` 标签用于全部曲目卡。
- 原版事件截图/视频的版权归 Pigeon Games 及各曲师、画师所有；本项目仅供本地学习、对照和开发，公开分发前请替换或重画素材。
